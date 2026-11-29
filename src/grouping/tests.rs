use super::*;
use crate::grouping::test_helpers::files;
use crate::test_support::{FakeRunner, group};

fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|path| (*path).to_string()).collect()
}

#[test]
fn prompt_lists_every_file_with_its_text() {
    let prompt = grouping_prompt(&files(&[("a.rs", "+a"), ("b.rs", "+b")]));
    assert!(prompt.starts_with("Group these changed files"));
    assert!(prompt.contains("\n=== a.rs ===\n+a\n"));
    assert!(prompt.contains("\n=== b.rs ===\n+b\n"));
}

#[test]
fn prompt_cuts_long_files_by_chars() {
    let long = "é".repeat(MAX_CHARS_PER_FILE + 10);
    let prompt = grouping_prompt(&files(&[("a.rs", &long)]));
    assert_eq!(prompt.matches('é').count(), MAX_CHARS_PER_FILE);
}

#[test]
fn groups_come_from_the_structured_output() {
    let reply =
        r#"{"is_error":false,"structured_output":{"groups":[{"name":"Auth","files":["a.rs"]}]}}"#;
    let runner = FakeRunner::new(vec![Ok(reply)]);
    let groups = request_groups(
        &GroupingProvider::Claude,
        &runner,
        &files(&[("a.rs", "+a")]),
    )
    .unwrap();
    assert_eq!(groups, vec![group("Auth", &["a.rs"])]);
    let calls = runner.calls.lock().unwrap();
    assert_eq!(calls[0].program, "claude");
    assert!(calls[0].args.contains(&GROUPS_SCHEMA.to_string()));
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
    assert_eq!(
        calls[0].stdin.as_deref(),
        Some(grouping_prompt(&files(&[("a.rs", "+a")])).as_str())
    );
}

#[test]
fn claude_failing_to_run_is_an_error() {
    let runner = FakeRunner::new(vec![Err("`claude` not found")]);
    assert_eq!(
        request_groups(&GroupingProvider::Claude, &runner, &[]),
        Err("`claude` not found".to_string())
    );
}

#[test]
fn claude_error_reply_shows_its_message() {
    let runner = FakeRunner::new(vec![Ok(r#"{"is_error":true,"result":"over quota"}"#)]);
    assert_eq!(
        request_groups(&GroupingProvider::Claude, &runner, &[]),
        Err("over quota".to_string())
    );
    let runner = FakeRunner::new(vec![Ok(r#"{"is_error":true,"result":""}"#)]);
    assert_eq!(
        request_groups(&GroupingProvider::Claude, &runner, &[]),
        Err("claude failed".to_string())
    );
    let runner = FakeRunner::new(vec![Ok(r#"{"is_error":true}"#)]);
    assert_eq!(
        request_groups(&GroupingProvider::Claude, &runner, &[]),
        Err("claude failed".to_string())
    );
}

#[test]
fn reply_without_groups_is_an_error() {
    for reply in ["not json", "{}", r#"{"structured_output":{"groups":"x"}}"#] {
        let runner = FakeRunner::new(vec![Ok(reply)]);
        assert_eq!(
            request_groups(&GroupingProvider::Claude, &runner, &[]),
            Err("claude returned no groups".to_string()),
            "{reply}"
        );
    }
}

#[test]
fn normalize_keeps_valid_groups_in_order() {
    let groups = normalize_groups(
        vec![group("A", &["a.rs"]), group("B", &["b.rs"])],
        &paths(&["a.rs", "b.rs"]),
    );
    assert_eq!(groups, vec![group("A", &["a.rs"]), group("B", &["b.rs"])]);
}

#[test]
fn normalize_drops_unknown_and_repeated_files_and_empty_groups() {
    let groups = normalize_groups(
        vec![
            group("A", &["a.rs", "ghost.rs", "a.rs"]),
            group("B", &["a.rs"]),
            group("C", &[]),
        ],
        &paths(&["a.rs"]),
    );
    assert_eq!(groups, vec![group("A", &["a.rs"])]);
}

#[test]
fn normalize_names_unnamed_groups() {
    let groups = normalize_groups(vec![group("  ", &["a.rs"])], &paths(&["a.rs"]));
    assert_eq!(groups, vec![group(UNNAMED_GROUP, &["a.rs"])]);
}

#[test]
fn normalize_puts_missing_files_in_ungrouped() {
    let groups = normalize_groups(
        vec![group("A", &["a.rs"])],
        &paths(&["a.rs", "b.rs", "c.rs"]),
    );
    assert_eq!(
        groups,
        vec![group("A", &["a.rs"]), group(UNGROUPED, &["b.rs", "c.rs"])]
    );
    let groups = normalize_groups(Vec::new(), &paths(&["a.rs"]));
    assert_eq!(groups, vec![group(UNGROUPED, &["a.rs"])]);
    assert_eq!(normalize_groups(Vec::new(), &[]), Vec::new());
}

#[test]
fn groups_match_files_unless_everything_is_ungrouped() {
    assert!(groups_match_files(&[
        group("A", &["a.rs"]),
        group(UNGROUPED, &["b.rs"])
    ]));
    assert!(!groups_match_files(&[group(UNGROUPED, &["a.rs"])]));
    assert!(!groups_match_files(&[]));
}

#[test]
fn debug_output_hides_the_grouping_api_key() {
    let api = |api_key: &str| GroupingProvider::OpenAi {
        url: "http://x".to_string(),
        api_key: api_key.to_string(),
        model: "m".to_string(),
    };
    let shown = format!("{:?}", api("secret"));
    assert!(!shown.contains("secret"), "{shown}");
    assert!(shown.contains("api_key: \"set\""), "{shown}");
    assert!(format!("{:?}", api("")).contains("api_key: \"empty\""));
    assert_eq!(format!("{:?}", GroupingProvider::Claude), "Claude");
}

#[test]
fn prompt_repeats_its_instructions_after_the_files() {
    let prompt = grouping_prompt(&files(&[("a.rs", "+a")]));
    assert!(prompt.starts_with("Group these changed files"));
    assert!(prompt.contains("Reply with only a JSON object"));
    let files_end = prompt.find("=== a.rs ===").unwrap();
    assert!(
        prompt[files_end..].contains("Now reply with only the JSON object"),
        "the instructions come again after the files: {prompt}"
    );
}

#[test]
fn prompt_sends_at_most_so_many_files() {
    let many: Vec<(String, String)> = (0..=MAX_FILES_PER_PROMPT)
        .map(|index| (format!("f{index}.rs"), "+x".to_string()))
        .collect();
    let prompt = grouping_prompt(&many);
    assert!(prompt.contains(&format!("=== f{}.rs ===", MAX_FILES_PER_PROMPT - 1)));
    assert!(!prompt.contains(&format!("=== f{MAX_FILES_PER_PROMPT}.rs ===")));
}

#[test]
fn prompt_stops_before_going_over_its_character_budget() {
    let text = "x".repeat(MAX_CHARS_PER_FILE);
    let count = MAX_PROMPT_CHARS / MAX_CHARS_PER_FILE + 1;
    let many: Vec<(String, String)> = (0..count)
        .map(|index| (format!("f{index}.rs"), text.clone()))
        .collect();
    let prompt = grouping_prompt(&many);
    assert!(prompt.contains("=== f0.rs ==="));
    assert!(!prompt.contains(&format!("=== f{}.rs ===", count - 1)));
    assert!(
        prompt.chars().count() < MAX_PROMPT_CHARS + 1000,
        "{}",
        prompt.len()
    );
    assert!(prompt.ends_with("using its exact path.\n"));
}
