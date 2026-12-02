use super::*;
use crate::test_support::{FakeRunner, pr_ref};

#[test]
fn gh_is_installed_when_its_version_runs() {
    let runner = FakeRunner::new(vec![Ok("gh version 2.0"), Err("gh: not found")]);
    assert!(gh_installed(&runner));
    assert!(!gh_installed(&runner));
    assert_eq!(runner.args(), [["--version"], ["--version"]]);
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
fn approve_reviews_the_pr_with_approve() {
    let runner = FakeRunner::new(vec![Ok("")]);
    assert_eq!(
        approve(&runner, &pr_ref()),
        Ok("Approved owner/repo #7".to_string())
    );
    assert_eq!(
        runner.args()[0],
        [
            "pr",
            "review",
            "https://github.com/owner/repo/pull/7",
            "--approve"
        ]
    );
}

#[test]
fn a_failed_approval_returns_gh_error() {
    let runner = FakeRunner::new(vec![Err("not allowed")]);
    assert_eq!(approve(&runner, &pr_ref()), Err("not allowed".to_string()));
}
