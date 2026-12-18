use serde::Deserialize;

use super::*;
use crate::test_support::{http_response, serve, serve_once};

const SCHEMA: &str = r#"{"type":"object","required":["answer"]}"#;
const ASKER: Asker = Asker {
    name: "test",
    api_key_setting: "TEST_API_KEY",
};

fn config(url: &str, api_key: &str) -> OpenAiConfig {
    OpenAiConfig {
        url: url.to_string(),
        api_key: api_key.to_string(),
        model: "gpt-test".to_string(),
        timeout: Duration::from_secs(5),
    }
}

fn chat_reply(content: &str) -> String {
    json!({"choices": [{"message": {"role": "assistant", "content": content}}]}).to_string()
}

fn request_body(request: &str) -> Value {
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

#[test]
fn the_prompt_and_schema_are_posted_with_the_key() {
    let (url, request) = serve_once(http_response("200 OK", &chat_reply("the answer")));
    let answer = ask_for_json(&config(&url, "secret"), &ASKER, "the prompt", SCHEMA);
    assert_eq!(answer, Ok("the answer".to_string()));
    let request = request.recv().unwrap();
    assert!(request.starts_with("POST /chat/completions "), "{request}");
    assert!(
        request.contains("authorization: Bearer secret"),
        "{request}"
    );
    let body = request_body(&request);
    assert_eq!(body["model"], "gpt-test");
    assert_eq!(body["messages"][0]["content"], "the prompt");
    assert_eq!(body["response_format"]["json_schema"]["name"], "test");
    assert_eq!(
        body["response_format"]["json_schema"]["schema"]["required"][0],
        "answer"
    );
}

#[test]
fn without_a_key_no_authorization_is_sent() {
    let (url, request) = serve_once(http_response("200 OK", &chat_reply("")));
    assert_eq!(
        ask_for_json(&config(&url, ""), &ASKER, "", SCHEMA),
        Ok(String::new())
    );
    let request = request.recv().unwrap().to_lowercase();
    assert!(!request.contains("authorization"), "{request}");
}

#[test]
fn an_invalid_schema_is_an_error_before_asking() {
    // Nothing can listen on port 0, so asking would fail with another error.
    let error = ask_for_json(&config("http://127.0.0.1:0", ""), &ASKER, "", "{");
    assert!(
        error
            .as_ref()
            .is_err_and(|e| e.starts_with("invalid built-in test schema")),
        "{error:?}"
    );
}

#[test]
fn errors_name_the_asker_and_have_readable_messages() {
    for (status, body, message) in [
        (401, "", "test API: invalid or missing TEST_API_KEY"),
        (403, "", "test API refused access (403)"),
        (
            403,
            r#"{"error":{"message":"model not available in your region"}}"#,
            "test API refused access: model not available in your region",
        ),
        (
            404,
            r#"{"error":{"message":"model not found"}}"#,
            "test API error 404: model not found",
        ),
        (
            500,
            r#"{"error":"ollama is down"}"#,
            "test API error 500: ollama is down",
        ),
        (502, "<html>\nbad gateway", "test API error 502: <html>"),
    ] {
        assert_eq!(
            answer_from_reply(&ASKER, status, body),
            Err(message.to_string()),
            "status {status}, body {body}"
        );
    }
}

#[test]
fn replies_without_an_answer_give_empty_text() {
    for body in [
        "not json",
        "{}",
        r#"{"choices":[]}"#,
        r#"{"choices":[{"message":{"content":null}}]}"#,
    ] {
        assert_eq!(
            answer_from_reply(&ASKER, 200, body),
            Ok(String::new()),
            "{body}"
        );
    }
}

#[test]
fn an_unreachable_server_is_reported() {
    // Nothing can listen on port 0, so connecting fails at once.
    let url = "http://127.0.0.1:0";
    let error = ask_for_json(&config(url, ""), &ASKER, "", SCHEMA).unwrap_err();
    assert!(
        error.starts_with(&format!("test API unreachable at {url}: ")),
        "{error}"
    );
}

#[test]
fn a_cut_off_response_is_reported() {
    let (url, _request) = serve_once(
        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n{".to_string(),
    );
    let error = ask_for_json(&config(&url, ""), &ASKER, "", SCHEMA).unwrap_err();
    assert!(
        error.starts_with("test API sent an incomplete response"),
        "{error}"
    );
}

#[test]
fn a_rejected_schema_is_retried_without_it() {
    let (url, requests) = serve(vec![
        http_response(
            "400 Bad Request",
            r#"{"error":{"message":"json_schema unsupported"}}"#,
        ),
        http_response("200 OK", &chat_reply("fine")),
    ]);
    let answer = ask_for_json(&config(&url, ""), &ASKER, "", SCHEMA);
    assert_eq!(answer, Ok("fine".to_string()));
    assert!(request_body(&requests.recv().unwrap())["response_format"].is_object());
    assert!(request_body(&requests.recv().unwrap())["response_format"].is_null());
}

#[test]
fn a_second_rejection_is_reported() {
    let rejected = http_response("400 Bad Request", r#"{"error":"bad model"}"#);
    let (url, _requests) = serve(vec![rejected.clone(), rejected]);
    assert_eq!(
        ask_for_json(&config(&url, ""), &ASKER, "", SCHEMA),
        Err("test API error 400: bad model".to_string())
    );
}

#[test]
fn answers_as_a_list_of_parts_are_joined() {
    let body = json!({"choices": [{"message": {"content": [
        {"type": "text", "text": "first "},
        {"type": "image"},
        {"type": "text", "text": "second"},
    ]}}]})
    .to_string();
    assert_eq!(
        answer_from_reply(&ASKER, 200, &body),
        Ok("first second".to_string())
    );
}

#[test]
fn a_refusal_is_reported() {
    let body = json!({"choices": [{"message": {"content": null, "refusal": "I can't help"}}]});
    assert_eq!(
        answer_from_reply(&ASKER, 200, &body.to_string()),
        Err("the test AI refused: I can't help".to_string())
    );
}

#[derive(Debug, Deserialize, PartialEq)]
struct Answer {
    answer: u32,
}

#[test]
fn the_last_matching_object_after_thinking_is_found_so_drafts_and_echoed_examples_lose() {
    for (text, want) in [
        (r#"{"answer": 1}"#, Some(Answer { answer: 1 })),
        (
            "Here you go:\n```json\n{\"answer\": 2}\n```",
            Some(Answer { answer: 2 }),
        ),
        (
            "<think>maybe {\"answer\": 9}</think>\n{\"answer\": 3} and {braces} after",
            Some(Answer { answer: 3 }),
        ),
        (
            "{\"note\": 1} then {\"answer\": 4}",
            Some(Answer { answer: 4 }),
        ),
        (
            "Draft: {\"answer\": 97} on reflection: {\"answer\": 5}",
            Some(Answer { answer: 5 }),
        ),
        (
            "Like {\"answer\": 0}, mine is {\"answer\": 6} {\"note\": 1}",
            Some(Answer { answer: 6 }),
        ),
        (
            "{\"answer\": 7, \"why\": {\"answer\": 8}}",
            Some(Answer { answer: 7 }),
        ),
        ("{\"answer\": 1}{\"answer\": 2}", Some(Answer { answer: 2 })),
        ("«ünïcode» {\"answer\": 10} ✓", Some(Answer { answer: 10 })),
        ("", None),
        ("no json here", None),
        ("} backwards {", None),
        (r#"{"answer": "x"}"#, None),
        ("{\"answer\": 3", None),
    ] {
        assert_eq!(last_json_object::<Answer>(text), want, "{text}");
    }
}

#[test]
fn debug_output_hides_the_api_key() {
    let shown = format!("{:?}", config("http://x", "secret"));
    assert!(!shown.contains("secret"), "{shown}");
    assert!(shown.contains("api_key: \"set\""), "{shown}");
    let empty = format!("{:?}", config("http://x", ""));
    assert!(empty.contains("api_key: \"empty\""), "{empty}");
}
