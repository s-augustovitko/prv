use super::*;
use crate::grouping::test_helpers::files;
use crate::grouping::{GroupingProvider, PromptLimits, grouping_prompt, request_groups};
use crate::test_support::{FakeRunner, group, http_response, serve, serve_once};

fn api(url: &str, api_key: &str) -> GroupingProvider {
    GroupingProvider::OpenAi {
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
fn api_posts_the_prompt_and_schema_with_the_key() {
    let content = r#"{"groups":[{"name":"Auth","files":["a.rs"]}]}"#;
    let (url, request) = serve_once(http_response("200 OK", &chat_reply(content)));
    let files = files(&[("a.rs", "+a")]);
    let groups = request_groups(
        &api(&url, "secret"),
        &FakeRunner::new(Vec::new()),
        &files,
        PromptLimits::default(),
    );
    assert_eq!(groups, Ok(vec![group("Auth", &["a.rs"])]));
    let request = request.recv().unwrap();
    assert!(request.starts_with("POST /chat/completions "), "{request}");
    assert!(
        request.contains("authorization: Bearer secret"),
        "{request}"
    );
    let body = request_body(&request);
    assert_eq!(body["model"], "gpt-test");
    assert_eq!(
        body["messages"][0]["content"],
        grouping_prompt(&files, PromptLimits::default()).unwrap()
    );
    assert_eq!(
        body["response_format"]["json_schema"]["schema"]["required"][0],
        "groups"
    );
}

#[test]
fn api_without_a_key_sends_no_authorization() {
    let content = r#"{"groups":[]}"#;
    let (url, request) = serve_once(http_response("200 OK", &chat_reply(content)));
    let groups = request_groups(
        &api(&url, ""),
        &FakeRunner::new(Vec::new()),
        &[],
        PromptLimits::default(),
    );
    assert_eq!(groups, Ok(Vec::new()));
    assert!(
        !request
            .recv()
            .unwrap()
            .to_lowercase()
            .contains("authorization")
    );
}

#[test]
fn answers_wrapped_in_a_fence_or_text_are_read() {
    let fenced = "Here you go:\n```json\n{\"groups\":[{\"name\":\"A\",\"files\":[\"a.rs\"]}]}\n```";
    assert_eq!(groups_in_answer(fenced), Ok(vec![group("A", &["a.rs"])]));
}

#[test]
fn answers_without_groups_are_errors() {
    for content in [
        "",
        "no json here",
        "} backwards {",
        r#"{"groups": "x"}"#,
        r#"{"other": []}"#,
    ] {
        assert_eq!(
            groups_in_answer(content),
            Err(NO_GROUPS_FROM_API.to_string()),
            "{content}"
        );
    }
    for body in ["not json", "{}", r#"{"choices":[]}"#] {
        assert_eq!(
            groups_from_chat_reply(200, body),
            Err(NO_GROUPS_FROM_API.to_string())
        );
    }
}

#[test]
fn api_errors_have_readable_messages() {
    assert_eq!(
        groups_from_chat_reply(401, ""),
        Err("grouping API: invalid or missing GROUPING_API_KEY".to_string())
    );
    assert_eq!(
        groups_from_chat_reply(403, ""),
        Err("grouping API refused access (403)".to_string())
    );
    assert_eq!(
        groups_from_chat_reply(
            403,
            r#"{"error":{"message":"model not available in your region"}}"#
        ),
        Err("grouping API refused access: model not available in your region".to_string()),
        "the key may be fine"
    );
    assert_eq!(
        groups_from_chat_reply(404, r#"{"error":{"message":"model not found"}}"#),
        Err("grouping API error 404: model not found".to_string())
    );
    assert_eq!(
        groups_from_chat_reply(500, r#"{"error":"ollama is down"}"#),
        Err("grouping API error 500: ollama is down".to_string())
    );
    assert_eq!(
        groups_from_chat_reply(502, "<html>\nbad gateway"),
        Err("grouping API error 502: <html>".to_string())
    );
}

#[test]
fn api_reports_http_errors_end_to_end() {
    let (url, _request) = serve_once(http_response("401 Unauthorized", ""));
    let groups = request_groups(
        &api(&url, "bad"),
        &FakeRunner::new(Vec::new()),
        &[],
        PromptLimits::default(),
    );
    assert_eq!(
        groups,
        Err("grouping API: invalid or missing GROUPING_API_KEY".to_string())
    );
}

#[test]
fn api_reports_an_unreachable_server() {
    // Nothing can listen on port 0, so connecting fails at once.
    let url = "http://127.0.0.1:0";
    let error = request_groups(
        &api(url, ""),
        &FakeRunner::new(Vec::new()),
        &[],
        PromptLimits::default(),
    )
    .unwrap_err();
    assert!(
        error.starts_with(&format!("grouping API unreachable at {url}: ")),
        "{error}"
    );
}

#[test]
fn api_reports_a_cut_off_response() {
    let (url, _request) = serve_once(
        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n{".to_string(),
    );
    let error = request_groups(
        &api(&url, ""),
        &FakeRunner::new(Vec::new()),
        &[],
        PromptLimits::default(),
    )
    .unwrap_err();
    assert!(
        error.starts_with("grouping API sent an incomplete response"),
        "{error}"
    );
}

#[test]
fn a_rejected_schema_is_retried_without_it() {
    let content = r#"{"groups":[{"name":"A","files":["a.rs"]}]}"#;
    let (url, requests) = serve(vec![
        http_response(
            "400 Bad Request",
            r#"{"error":{"message":"json_schema unsupported"}}"#,
        ),
        http_response("200 OK", &chat_reply(content)),
    ]);
    let groups = request_groups(
        &api(&url, ""),
        &FakeRunner::new(Vec::new()),
        &[],
        PromptLimits::default(),
    );
    assert_eq!(groups, Ok(vec![group("A", &["a.rs"])]));
    assert!(request_body(&requests.recv().unwrap())["response_format"].is_object());
    assert!(request_body(&requests.recv().unwrap())["response_format"].is_null());
}

#[test]
fn a_second_rejection_is_reported() {
    let rejected = http_response("400 Bad Request", r#"{"error":"bad model"}"#);
    let (url, _requests) = serve(vec![rejected.clone(), rejected]);
    let groups = request_groups(
        &api(&url, ""),
        &FakeRunner::new(Vec::new()),
        &[],
        PromptLimits::default(),
    );
    assert_eq!(groups, Err("grouping API error 400: bad model".to_string()));
}

#[test]
fn thinking_and_drafts_before_the_answer_are_skipped() {
    let thinking = "<think>maybe {\"groups\": [{\"name\": \"draft\"}]}</think>\n\
        {\"groups\":[{\"name\":\"A\",\"files\":[\"a.rs\"]}]} and {braces} after";
    assert_eq!(groups_in_answer(thinking), Ok(vec![group("A", &["a.rs"])]));
    let draft_first = "{\"note\": 1} then {\"groups\":[{\"name\":\"B\",\"files\":[]}]}";
    assert_eq!(groups_in_answer(draft_first), Ok(vec![group("B", &[])]));
}

#[test]
fn answers_as_a_list_of_parts_are_joined() {
    let body = json!({"choices": [{"message": {"content": [
        {"type": "text", "text": "{\"groups\":[{\"name\":\"A\","},
        {"type": "text", "text": "\"files\":[\"a.rs\"]}]}"},
    ]}}]})
    .to_string();
    assert_eq!(
        groups_from_chat_reply(200, &body),
        Ok(vec![group("A", &["a.rs"])])
    );
}

#[test]
fn a_refusal_is_reported() {
    let body = json!({"choices": [{"message": {"content": null, "refusal": "I can't help"}}]});
    assert_eq!(
        groups_from_chat_reply(200, &body.to_string()),
        Err("the grouping AI refused: I can't help".to_string())
    );
    let empty = json!({"choices": [{"message": {"content": null}}]}).to_string();
    assert_eq!(
        groups_from_chat_reply(200, &empty),
        Err(NO_GROUPS_FROM_API.to_string())
    );
}
