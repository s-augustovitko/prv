use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::grouping::test_helpers::files;
use crate::grouping::{GroupingProvider, PromptLimits, grouping_prompt, request_groups};
use crate::test_support::{FakeRunner, group, http_response, serve_once};

fn api(url: &str) -> GroupingProvider {
    GroupingProvider::OpenAi(OpenAiConfig {
        url: url.to_string(),
        api_key: "secret".to_string(),
        model: "gpt-test".to_string(),
        timeout: Duration::from_secs(5),
    })
}

fn chat_reply(content: &str) -> String {
    json!({"choices": [{"message": {"role": "assistant", "content": content}}]}).to_string()
}

fn request_body(request: &str) -> Value {
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

#[test]
fn api_is_asked_with_the_grouping_prompt_and_schema() {
    let content = r#"{"groups":[{"name":"Auth","files":["a.rs"]}]}"#;
    let (url, request) = serve_once(http_response("200 OK", &chat_reply(content)));
    let files = files(&[("a.rs", "+a")]);
    let groups = request_groups(
        &api(&url),
        &FakeRunner::new(Vec::new()),
        &files,
        PromptLimits::default(),
    );
    assert_eq!(groups, Ok(vec![group("Auth", &["a.rs"])]));
    let body = request_body(&request.recv().unwrap());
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
fn api_errors_name_grouping_and_its_key() {
    let (url, _request) = serve_once(http_response("401 Unauthorized", ""));
    let groups = request_groups(
        &api(&url),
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
fn an_answer_without_text_has_no_groups() {
    let empty = json!({"choices": [{"message": {"content": null}}]}).to_string();
    let (url, _request) = serve_once(http_response("200 OK", &empty));
    let groups = request_groups(
        &api(&url),
        &FakeRunner::new(Vec::new()),
        &[],
        PromptLimits::default(),
    );
    assert_eq!(groups, Err(NO_GROUPS_FROM_API.to_string()));
}

#[test]
fn groups_are_read_from_text_around_them() {
    for (answer, want) in [
        (
            "Here you go:\n```json\n{\"groups\":[{\"name\":\"A\",\"files\":[\"a.rs\"]}]}\n```",
            vec![group("A", &["a.rs"])],
        ),
        (
            "<think>maybe {\"groups\": [{\"name\": \"draft\"}]}</think>\n\
             {\"groups\":[{\"name\":\"B\",\"files\":[]}]}",
            vec![group("B", &[])],
        ),
    ] {
        assert_eq!(groups_in_answer(answer), Ok(want), "{answer}");
    }
}

#[test]
fn answers_without_groups_are_errors() {
    for answer in [
        "",
        "no json here",
        "} backwards {",
        r#"{"groups": "x"}"#,
        r#"{"other": []}"#,
    ] {
        assert_eq!(
            groups_in_answer(answer),
            Err(NO_GROUPS_FROM_API.to_string()),
            "{answer}"
        );
    }
}
