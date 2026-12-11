use super::*;
use crate::local::actions::GitAction;
use crate::test_support::{git_effect, strings};

#[test]
fn no_args_lists_prs() {
    assert_eq!(parse_args(&[]), Ok(None));
}

#[test]
fn one_arg_is_a_pr() {
    assert_eq!(parse_args(&strings(&["12"])), Ok(Some(PrArg::Number(12))));
    assert!(parse_args(&strings(&["nope"])).is_err());
}

#[test]
fn more_args_show_the_usage() {
    assert_eq!(parse_args(&strings(&["1", "2"])), Err(USAGE.to_string()));
}

#[test]
fn fail_exits_with_code_2() {
    assert_eq!(fail("message"), ExitCode::from(2));
}

#[test]
fn commit_pull_and_push_run_in_the_terminal() {
    for action in [
        GitAction::Commit("Fix".to_string()),
        GitAction::Pull,
        GitAction::Push,
    ] {
        let effect = git_effect(action.clone());
        assert_eq!(git_for_the_terminal(&effect), Some(("/repo", &action)));
    }
}

#[test]
fn staging_and_other_effects_run_in_the_background() {
    let paths = vec!["a.rs".to_string()];
    assert_eq!(
        git_for_the_terminal(&git_effect(GitAction::Stage(paths.clone()))),
        None
    );
    assert_eq!(
        git_for_the_terminal(&git_effect(GitAction::Unstage(paths))),
        None
    );
    assert_eq!(git_for_the_terminal(&Effect::Quit), None);
}
