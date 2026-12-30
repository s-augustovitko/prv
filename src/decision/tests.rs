use super::*;
use crate::test_support::{http_response, serve_once};

const TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn request_body_asks_the_noop_question_about_the_hunk() {
    let body = request_body("clef", "src/a.rs", "@@ -1 +1 @@");
    assert_eq!(body["model"], "clef");
    assert_eq!(body["state"]["file"], "src/a.rs");
    assert_eq!(body["state"]["diff"], "@@ -1 +1 @@");
    let question = &body["questions"]["is_noop"];
    assert_eq!(question["type"], "noul");
    assert_eq!(question["instructions"], QUESTION_INSTRUCTIONS);
    assert_eq!(question["criteria"]["true"], NOOP_CRITERION);
    assert_eq!(question["criteria"]["false"], REAL_CRITERION);
}

#[test]
fn ok_response_gives_the_probability() {
    let body = r#"{"answers":{"is_noop":{"noul":0.25}}}"#;
    assert_eq!(parse_probability("clef", 200, body), Ok(0.25));
}

#[test]
fn ok_response_without_a_probability_is_unexpected() {
    for body in [
        "",
        "not json",
        "{}",
        r#"{"answers":{"is_noop":{"noul":"high"}}}"#,
    ] {
        assert_eq!(
            parse_probability("clef", 200, body),
            Err(UNEXPECTED_RESPONSE.to_string()),
            "{body}"
        );
    }
}

#[test]
fn known_error_statuses_have_friendly_messages() {
    for (status, message) in [
        (401, "Ollama: invalid or missing API key"),
        (402, "Ollama Cloud: a paid plan or credits are required"),
        (404, "Ollama: model not found (run `ollama pull clef`)"),
    ] {
        assert_eq!(
            parse_probability("clef", status, ""),
            Err(message.to_string()),
            "status {status}"
        );
    }
}

#[test]
fn other_statuses_show_the_error_field_or_the_body() {
    for (status, body, message) in [
        (500, r#"{"error":"boom"}"#, "Ollama error 500: boom"),
        (503, "overloaded", "Ollama error 503: overloaded"),
        (500, r#"{"error":42}"#, r#"Ollama error 500: {"error":42}"#),
    ] {
        assert_eq!(
            parse_probability("clef", status, body),
            Err(message.to_string()),
            "status {status}, body {body}"
        );
    }
}

#[test]
fn client_posts_the_hunk_with_the_api_key() {
    let (host, request) = serve_once(http_response(
        "200 OK",
        r#"{"answers":{"is_noop":{"noul":0.97}}}"#,
    ));
    let client = DecisionClient::new(&format!("{host}/"), "secret", "clef", TIMEOUT);
    assert_eq!(client.noop_probability("a.rs", "@@ -1 +1 @@"), Ok(0.97));
    let request = request.recv().unwrap();
    assert!(request.starts_with("POST /v1/systemone "), "{request}");
    assert!(
        request.contains("authorization: Bearer secret"),
        "{request}"
    );
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(body, request_body("clef", "a.rs", "@@ -1 +1 @@"));
}

#[test]
fn client_without_api_key_sends_no_authorization() {
    let (host, request) = serve_once(http_response(
        "200 OK",
        r#"{"answers":{"is_noop":{"noul":0.1}}}"#,
    ));
    let client = DecisionClient::new(&host, "", "clef", TIMEOUT);
    assert_eq!(client.noop_probability("a.rs", "hunk"), Ok(0.1));
    assert!(
        !request
            .recv()
            .unwrap()
            .to_lowercase()
            .contains("authorization")
    );
}

#[test]
fn client_reports_http_errors() {
    let (host, _request) = serve_once(http_response("401 Unauthorized", ""));
    let client = DecisionClient::new(&host, "bad", "clef", TIMEOUT);
    assert_eq!(
        client.noop_probability("a.rs", "hunk"),
        Err("Ollama: invalid or missing API key".to_string())
    );
}

#[test]
fn client_reports_an_unreachable_host() {
    // Nothing can listen on port 0, so connecting fails at once.
    let host = "http://127.0.0.1:0".to_string();
    let client = DecisionClient::new(&host, "", "clef", TIMEOUT);
    let error = client.noop_probability("a.rs", "hunk").unwrap_err();
    assert!(
        error.starts_with(&format!("Ollama unreachable at {host}: ")),
        "{error}"
    );
}

#[test]
fn client_reports_a_cut_off_response() {
    let (host, _request) = serve_once(
        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n{".to_string(),
    );
    let client = DecisionClient::new(&host, "", "clef", TIMEOUT);
    let error = client.noop_probability("a.rs", "hunk").unwrap_err();
    assert!(
        error.starts_with("Ollama sent an incomplete response"),
        "{error}"
    );
}

#[test]
fn long_error_bodies_are_cut_to_one_short_line() {
    let page = format!("<html>{}\n<body>more</body>", "x".repeat(300));
    let error = parse_probability("clef", 502, &page).unwrap_err();
    assert!(!error.contains('\n'), "{error}");
    assert!(error.ends_with('…'), "{error}");
    assert_eq!(
        error.chars().count(),
        "Ollama error 502: ".len() + MAX_DETAIL_CHARS + 1
    );
    assert_eq!(first_line("  short  "), "short");
    assert_eq!(first_line(""), "");
}

#[test]
fn a_missing_model_error_names_the_configured_model() {
    let (host, _request) = serve_once(http_response("404 Not Found", ""));
    let client = DecisionClient::new(&host, "", "my-model", TIMEOUT);
    assert_eq!(
        client.noop_probability("a.rs", "@@ -1 +1 @@"),
        Err("Ollama: model not found (run `ollama pull my-model`)".to_string())
    );
}
