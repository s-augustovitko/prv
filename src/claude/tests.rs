use serde_json::json;

use super::*;
use crate::test_support::FakeRunner;

const TIMEOUT: Duration = Duration::from_secs(7);
const SCHEMA: &str = r#"{"type":"object"}"#;

#[test]
fn claude_gets_the_prompt_schema_and_timeout_without_the_repos_settings() {
    let runner = FakeRunner::new(vec![Ok(
        r#"{"is_error":false,"structured_output":{"answer":1}}"#,
    )]);
    let output = ask_claude(&runner, "the prompt", SCHEMA, TIMEOUT);
    assert_eq!(output, Ok(json!({"answer": 1})));
    let calls = runner.calls.lock().unwrap();
    assert_eq!(calls[0].program, "claude");
    assert_eq!(calls[0].stdin.as_deref(), Some("the prompt"));
    assert_eq!(calls[0].timeout, Some(TIMEOUT));
    assert!(
        calls[0]
            .args
            .windows(2)
            .any(|pair| pair == ["--json-schema", SCHEMA]),
        "{:?}",
        calls[0].args
    );
    assert!(
        calls[0]
            .args
            .windows(2)
            .any(|pair| pair == ["--setting-sources", "user"]),
        "the repo's own Claude settings and hooks are not loaded: {:?}",
        calls[0].args
    );
    assert!(
        calls[0].args.contains(&"--strict-mcp-config".to_string()),
        "the repo's MCP servers are not started: {:?}",
        calls[0].args
    );
}

#[test]
fn claude_failing_to_run_is_an_error() {
    let runner = FakeRunner::new(vec![Err("`claude` not found")]);
    assert_eq!(
        ask_claude(&runner, "", SCHEMA, TIMEOUT),
        Err("`claude` not found".to_string())
    );
}

#[test]
fn claude_error_reply_shows_its_message() {
    for (reply, message) in [
        (r#"{"is_error":true,"result":"over quota"}"#, "over quota"),
        (r#"{"is_error":true,"result":""}"#, "claude failed"),
        (r#"{"is_error":true}"#, "claude failed"),
    ] {
        let runner = FakeRunner::new(vec![Ok(reply)]);
        assert_eq!(
            ask_claude(&runner, "", SCHEMA, TIMEOUT),
            Err(message.to_string()),
            "{reply}"
        );
    }
}

#[test]
fn a_reply_without_structured_output_is_null() {
    for reply in ["", "not json", "{}", r#"{"is_error":false}"#] {
        let runner = FakeRunner::new(vec![Ok(reply)]);
        assert_eq!(
            ask_claude(&runner, "", SCHEMA, TIMEOUT),
            Ok(Value::Null),
            "{reply}"
        );
    }
}
