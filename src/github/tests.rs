use super::*;
use crate::test_support::{FakeRunner, hunk, pr_ref};

const SEARCH_ONE: &str = r#"[{"number":1,"title":"One","url":"https://github.com/o/r/pull/1","author":{"login":"ann"}}]"#;
const SEARCH_ONE_AND_TWO: &str = r#"[
    {"number":2,"title":"Two","url":"https://github.com/o/r/pull/2","author":{"login":"bob"}},
    {"number":1,"title":"One","url":"https://github.com/o/r/pull/1","author":{"login":"ann"}}
]"#;
const VIEW: &str =
    r#"{"number":7,"title":"Add feature","url":"https://github.com/owner/repo/pull/7"}"#;
const DIFF: &str = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n+x";

/// A PR as the `gh search prs` fixtures above describe it.
fn found(number: u64, title: &str, author: &str) -> PrSummary {
    PrSummary {
        pr: PrRef {
            repo: "o/r".to_string(),
            number,
        },
        title: title.to_string(),
        author: author.to_string(),
    }
}

#[test]
fn pr_ref_has_a_key_and_url() {
    assert_eq!(pr_ref().key(), "owner/repo#7");
    assert_eq!(pr_ref().url(), "https://github.com/owner/repo/pull/7");
}

#[test]
fn positive_number_is_a_pr_number() {
    assert_eq!(parse_pr_arg("42"), Ok(PrArg::Number(42)));
    assert_eq!(parse_pr_arg(" 42 "), Ok(PrArg::Number(42)));
}

#[test]
fn zero_negative_or_text_is_not_a_pr() {
    for arg in ["0", "-1", "abc", "", "1.5"] {
        assert_eq!(
            parse_pr_arg(arg),
            Err(format!("`{arg}` is not a PR number or GitHub PR URL"))
        );
    }
}

#[test]
fn pr_url_is_parsed() {
    assert_eq!(
        parse_pr_arg("https://github.com/owner/repo/pull/7"),
        Ok(PrArg::Url(pr_ref()))
    );
}

#[test]
fn pr_url_may_have_extra_path_query_or_fragment() {
    for url in [
        "https://github.com/owner/repo/pull/7/files",
        "https://github.com/owner/repo/pull/7?w=1",
        "https://github.com/owner/repo/pull/7#discussion",
    ] {
        assert_eq!(parse_pr_arg(url), Ok(PrArg::Url(pr_ref())), "{url}");
    }
}

#[test]
fn non_pr_github_urls_are_rejected() {
    for url in [
        "https://github.com/owner/repo/issues/7",
        "https://github.com/owner/repo/pull/0",
        "https://github.com/owner/repo/pull/x",
        "https://github.com/owner/repo/pull",
        "https://github.com//repo/pull/7",
        "https://github.com/owner//pull/7",
    ] {
        assert_eq!(
            parse_pr_arg(url),
            Err(format!("`{url}` is not a GitHub PR URL")),
            "{url}"
        );
    }
}

#[test]
fn url_without_the_github_prefix_is_rejected() {
    assert!(parse_pr_url("https://example.com/o/r/pull/1").is_err());
}

#[test]
fn my_prs_are_review_requests_then_authored_without_duplicates() {
    let runner = FakeRunner::new(vec![Ok(SEARCH_ONE), Ok(SEARCH_ONE_AND_TWO)]);
    let listing = list_my_prs(&runner).unwrap();
    assert_eq!(
        listing.prs,
        vec![found(1, "One", "ann"), found(2, "Two", "bob")]
    );
    assert_eq!(listing.failed_search, None);
    let calls = runner.args();
    assert_eq!(calls[0][2], "--review-requested=@me");
    assert_eq!(calls[1][2], "--author=@me");
    assert_eq!(&calls[0][..2], ["search", "prs"]);
}

#[test]
fn one_failed_search_still_lists_the_other_and_says_why() {
    let runner = FakeRunner::new(vec![Err("rate limited"), Ok(SEARCH_ONE)]);
    assert_eq!(
        list_my_prs(&runner).unwrap(),
        PrListing {
            prs: vec![found(1, "One", "ann")],
            failed_search: Some("rate limited".to_string()),
            limit_reached: false,
        }
    );
    let runner = FakeRunner::new(vec![Ok(SEARCH_ONE), Ok("not json")]);
    let listing = list_my_prs(&runner).unwrap();
    assert_eq!(listing.prs, vec![found(1, "One", "ann")]);
    assert!(
        listing
            .failed_search
            .is_some_and(|e| e.starts_with("unexpected `gh search prs` output")),
    );
}

#[test]
fn pr_label_shows_repo_number_title_and_author() {
    assert_eq!(found(3, "Fix", "ann").label(), "o/r #3  Fix  (ann)");
}

#[test]
fn both_searches_failing_returns_the_first_error() {
    let runner = FakeRunner::new(vec![Err("first"), Err("second")]);
    assert_eq!(list_my_prs(&runner), Err("first".to_string()));
}

#[test]
fn bad_search_output_is_an_error() {
    let runner = FakeRunner::new(vec![Ok("[{}]"), Err("x")]);
    let error = list_my_prs(&runner).unwrap_err();
    assert!(
        error.starts_with("unexpected `gh search prs` output"),
        "{error}"
    );
}

#[test]
fn search_result_with_a_bad_url_is_an_error() {
    let bad = r#"[{"number":1,"title":"t","url":"https://elsewhere/1","author":{"login":"a"}}]"#;
    let runner = FakeRunner::new(vec![Ok(bad), Err("x")]);
    assert_eq!(
        list_my_prs(&runner),
        Err("`https://elsewhere/1` is not a GitHub PR URL".to_string())
    );
}

#[test]
fn fetch_by_number_views_then_diffs_the_pr() {
    let runner = FakeRunner::new(vec![Ok(VIEW), Ok(DIFF)]);
    let pr = fetch_pull_request(&runner, &PrArg::Number(7)).unwrap();
    assert_eq!(pr.source, Source::Pr(pr_ref()));
    assert_eq!(pr.title, "Add feature");
    assert_eq!(pr.files.len(), 1);
    assert_eq!(pr.files[0].path, "a.rs");
    let calls = runner.args();
    assert_eq!(calls[0], ["pr", "view", "7", "--json", "number,title,url"]);
    assert_eq!(
        calls[1],
        [
            "pr",
            "diff",
            "https://github.com/owner/repo/pull/7",
            "--color",
            "never"
        ]
    );
}

#[test]
fn fetch_by_url_views_the_url() {
    let runner = FakeRunner::new(vec![Ok(VIEW), Ok(DIFF)]);
    fetch_pull_request(&runner, &PrArg::Url(pr_ref())).unwrap();
    assert_eq!(runner.args()[0][2], "https://github.com/owner/repo/pull/7");
}

#[test]
fn failed_view_is_an_error() {
    let runner = FakeRunner::new(vec![Err("not found")]);
    assert_eq!(
        fetch_pull_request(&runner, &PrArg::Number(7)).unwrap_err(),
        "not found"
    );
}

#[test]
fn bad_view_output_is_an_error() {
    let runner = FakeRunner::new(vec![Ok("{}")]);
    let error = fetch_pull_request(&runner, &PrArg::Number(7)).unwrap_err();
    assert!(
        error.starts_with("unexpected `gh pr view` output"),
        "{error}"
    );
    let bad_url = r#"{"title":"t","url":"nope"}"#;
    let runner = FakeRunner::new(vec![Ok(bad_url)]);
    assert_eq!(
        fetch_pull_request(&runner, &PrArg::Number(7)).unwrap_err(),
        "`nope` is not a GitHub PR URL"
    );
}

#[test]
fn failed_diff_falls_back_to_the_files_api() {
    let pages = r#"[
        [{"filename":"a.rs","patch":"@@ -1 +1 @@\n+x","sha":"ignored"},
         {"filename":"big.json","sha":"b1g"}],
        [{"filename":"new.rs","previous_filename":"old.rs","status":"renamed","changes":0}]
    ]"#;
    let runner = FakeRunner::new(vec![Ok(VIEW), Err("diff too large"), Ok(pages)]);
    let pr = fetch_pull_request(&runner, &PrArg::Number(7)).unwrap();
    assert_eq!(
        pr.files,
        vec![
            FileDiff {
                path: "a.rs".to_string(),
                old_path: None,
                content: FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+x"])]),
                content_id: None,
            },
            FileDiff {
                path: "big.json".to_string(),
                old_path: None,
                content: FileContent::TooLarge,
                content_id: Some("b1g".to_string()),
            },
            FileDiff {
                path: "new.rs".to_string(),
                old_path: Some("old.rs".to_string()),
                content: FileContent::NoTextChanges,
                content_id: None,
            },
        ]
    );
    assert_eq!(
        runner.args()[2],
        [
            "api",
            "--paginate",
            "--slurp",
            "repos/owner/repo/pulls/7/files"
        ]
    );
}

#[test]
fn failed_fallback_reports_the_diff_error() {
    let runner = FakeRunner::new(vec![Ok(VIEW), Err("diff error"), Err("api error")]);
    assert_eq!(
        fetch_pull_request(&runner, &PrArg::Number(7)).unwrap_err(),
        "diff error"
    );
    let runner = FakeRunner::new(vec![Ok(VIEW), Err("diff error"), Ok("not json")]);
    assert_eq!(
        fetch_pull_request(&runner, &PrArg::Number(7)).unwrap_err(),
        "diff error"
    );
}

#[test]
fn open_in_browser_runs_gh_pr_view_web() {
    let runner = FakeRunner::new(vec![Ok("")]);
    assert_eq!(open_in_browser(&runner, &pr_ref()), Ok(()));
    assert_eq!(
        runner.args()[0],
        [
            "pr",
            "view",
            "https://github.com/owner/repo/pull/7",
            "--web"
        ]
    );
    let runner = FakeRunner::new(vec![Err("no browser")]);
    assert_eq!(
        open_in_browser(&runner, &pr_ref()),
        Err("no browser".to_string())
    );
}

#[test]
fn a_search_returning_the_limit_may_have_more() {
    let item = |number: usize| {
        format!(
            r#"{{"title":"t","url":"https://github.com/o/r/pull/{number}","author":{{"login":"a"}}}}"#
        )
    };
    let full = format!(
        "[{}]",
        (1..=SEARCH_LIMIT).map(item).collect::<Vec<_>>().join(",")
    );
    let runner = FakeRunner::new(vec![Ok(&full), Ok("[]")]);
    let listing = list_my_prs(&runner).unwrap();
    assert!(listing.limit_reached);
    assert_eq!(listing.prs.len(), SEARCH_LIMIT);
    assert_eq!(runner.args()[0][7], SEARCH_LIMIT.to_string());
    let runner = FakeRunner::new(vec![Ok(SEARCH_ONE), Err("x")]);
    assert!(!list_my_prs(&runner).unwrap().limit_reached);
}

#[test]
fn a_binary_file_keeps_the_same_id_from_either_source() {
    let diff = "diff --git a/logo.png b/logo.png\nindex 1111111..2222222 100644\nBinary files a/logo.png and b/logo.png differ";
    let pages = r#"[[{"filename":"logo.png","sha":"2222222abcdef0123456789abcdef0123456789"}]]"#;
    let from_diff = fetch_pull_request(
        &FakeRunner::new(vec![Ok(VIEW), Ok(diff)]),
        &PrArg::Number(7),
    );
    let runner = FakeRunner::new(vec![Ok(VIEW), Err("too large"), Ok(pages)]);
    let from_api = fetch_pull_request(&runner, &PrArg::Number(7));
    let id = |pr: Result<PullRequest, String>| pr.unwrap().files[0].content_id.clone();
    assert_eq!(id(from_diff), Some("2222222".to_string()));
    assert_eq!(id(from_api), Some("2222222".to_string()));
}

#[test]
fn files_api_tells_pure_renames_from_binary_files() {
    let pages = r#"[[
        {"filename":"new.rs","previous_filename":"old.rs","status":"renamed","changes":0},
        {"filename":"moved.png","previous_filename":"old.png","status":"renamed","changes":0,"sha":"abc"},
        {"filename":"logo.png","status":"modified","changes":0,"sha":"1234567890"},
        {"filename":"edited.rs","previous_filename":"was.rs","status":"renamed","changes":3,"sha":"def"}
    ]]"#;
    let runner = FakeRunner::new(vec![Ok(VIEW), Err("too large"), Ok(pages)]);
    let files = fetch_pull_request(&runner, &PrArg::Number(7))
        .unwrap()
        .files;
    let kinds: Vec<(&FileContent, Option<&str>)> = files
        .iter()
        .map(|file| (&file.content, file.content_id.as_deref()))
        .collect();
    assert_eq!(
        kinds,
        [
            (&FileContent::NoTextChanges, None),
            (&FileContent::NoTextChanges, None),
            (&FileContent::TooLarge, Some("1234567")),
            (&FileContent::TooLarge, Some("def")),
        ]
    );
}

#[test]
fn a_dot_means_local_changes() {
    assert_eq!(parse_pr_arg("."), Ok(PrArg::Local));
    assert_eq!(parse_pr_arg(" . "), Ok(PrArg::Local));
}

#[test]
fn local_changes_are_not_fetched_from_github() {
    let runner = FakeRunner::new(Vec::new());
    assert_eq!(
        fetch_pull_request(&runner, &PrArg::Local).unwrap_err(),
        "`.` means local changes, not a GitHub PR"
    );
}

#[test]
fn sources_have_a_key_a_label_and_a_way_back() {
    let pr = Source::Pr(pr_ref());
    assert_eq!(pr.key(), "owner/repo#7");
    assert_eq!(pr.label(), "owner/repo #7");
    assert_eq!(pr.arg(), PrArg::Url(pr_ref()));
    let local = Source::Local("/home/me/prv".to_string());
    assert_eq!(local.key(), "local:/home/me/prv");
    assert_eq!(local.label(), "/home/me/prv");
    assert_eq!(local.arg(), PrArg::Local);
}
