use std::fs;

use super::*;
use crate::test_support::{Call, FakeRunner, TempDir};

fn call(program: &str, args: &[&str], stdin: Option<&str>) -> Call {
    Call {
        program: program.to_string(),
        args: args.iter().map(|arg| (*arg).to_string()).collect(),
        stdin: stdin.map(str::to_string),
        timeout: None,
    }
}

fn paths() -> Vec<String> {
    vec!["new.rs".to_string(), "old.rs".to_string()]
}

#[test]
fn staging_sends_paths_to_update_index_on_stdin() {
    let runner = FakeRunner::new(vec![Ok(""), Ok("")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Stage(paths()));
    assert_eq!(result, Ok(String::new()));
    assert_eq!(
        runner.calls.lock().unwrap()[1],
        call(
            "git",
            &[
                "-C",
                "/repo",
                "update-index",
                "--add",
                "--remove",
                "-z",
                "--stdin"
            ],
            Some("new.rs\0old.rs\0"),
        )
    );
}

#[test]
fn staging_looks_for_files_in_conflict_first() {
    let runner = FakeRunner::new(vec![Ok(""), Ok("")]);
    run_git_action(&runner, "/repo", &GitAction::Stage(paths())).unwrap();
    assert_eq!(
        runner.args()[0],
        [
            "-C",
            "/repo",
            "diff",
            "--name-only",
            "-z",
            "--diff-filter=U"
        ]
    );
}

const CONFLICTED: &str = "<<<<<<< HEAD\nmine\n=======\ntheirs\n>>>>>>> main\n";

/// A repository folder holding `new.rs` with `content`.
fn repo_with_new_rs(content: &[u8]) -> TempDir {
    let dir = TempDir::new();
    fs::write(dir.path().join("new.rs"), content).unwrap();
    dir
}

fn stage_in(dir: &TempDir, runner: &FakeRunner) -> Result<String, String> {
    let root = dir.path().to_str().unwrap();
    run_git_action(runner, root, &GitAction::Stage(paths()))
}

#[test]
fn a_file_in_conflict_with_markers_is_not_staged() {
    let dir = repo_with_new_rs(CONFLICTED.as_bytes());
    let runner = FakeRunner::new(vec![Ok("new.rs\0")]);
    assert_eq!(
        stage_in(&dir, &runner),
        Err("Resolve the conflict in new.rs first".to_string())
    );
    assert_eq!(runner.args().len(), 1);
}

#[test]
fn conflict_markers_are_found_in_crlf_and_binary_files() {
    let crlf = CONFLICTED.replace('\n', "\r\n");
    let binary = format!("\0\n{CONFLICTED}");
    for content in [crlf, binary] {
        let dir = repo_with_new_rs(content.as_bytes());
        let runner = FakeRunner::new(vec![Ok("new.rs\0")]);
        assert_eq!(
            stage_in(&dir, &runner),
            Err("Resolve the conflict in new.rs first".to_string()),
            "{content:?}"
        );
    }
}

#[test]
fn a_resolved_file_in_conflict_is_staged() {
    let dir = repo_with_new_rs(b"mine\ntheirs\n");
    let runner = FakeRunner::new(vec![Ok("new.rs\0"), Ok("")]);
    assert_eq!(stage_in(&dir, &runner), Ok(String::new()));
    assert_eq!(runner.args()[1][2], "update-index");
}

#[test]
fn a_file_in_conflict_needs_both_markers_at_a_line_start() {
    let contents = [
        "<<<<<<< HEAD\nmine\n",
        "theirs\n>>>>>>> main\n",
        "  <<<<<<< HEAD\n  >>>>>>> main\n",
    ];
    for content in contents {
        let dir = repo_with_new_rs(content.as_bytes());
        let runner = FakeRunner::new(vec![Ok("new.rs\0"), Ok("")]);
        assert_eq!(stage_in(&dir, &runner), Ok(String::new()), "{content:?}");
    }
}

#[test]
fn a_file_in_conflict_that_cannot_be_read_is_staged() {
    // Like a file deleted on one side of the conflict.
    let dir = TempDir::new();
    let runner = FakeRunner::new(vec![Ok("new.rs\0"), Ok("")]);
    assert_eq!(stage_in(&dir, &runner), Ok(String::new()));
}

#[test]
fn files_not_in_conflict_are_staged_without_a_marker_check() {
    // A heading underlined with `=======` looks like a marker to git.
    let runner = FakeRunner::new(vec![Ok("other.rs\0"), Ok("")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Stage(paths()));
    assert_eq!(result, Ok(String::new()));
    assert_eq!(runner.args()[1][2], "update-index");
}

#[test]
fn a_pull_stopped_on_conflicts_says_so() {
    let runner = FakeRunner::new(vec![
        Ok(""),
        Err("From /remote\n * branch main"),
        Ok("a.rs\0"),
        Err(""),
    ]);
    let result = run_git_action(&runner, "/repo", &GitAction::Pull);
    assert_eq!(result, Err(PULL_CONFLICTS.to_string()));
}

#[test]
fn a_rebasing_pull_stopped_on_conflicts_says_to_continue_the_rebase() {
    let runner = FakeRunner::new(vec![Ok(""), Err("From /remote"), Ok("a.rs\0"), Ok("abc\n")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Pull);
    assert_eq!(result, Err(REBASE_CONFLICTS.to_string()));
    assert_eq!(
        runner.args()[3],
        [
            "-C",
            "/repo",
            "rev-parse",
            "--verify",
            "--quiet",
            "REBASE_HEAD"
        ]
    );
}

#[test]
fn a_pull_failing_without_conflicts_shows_gits_error() {
    let runner = FakeRunner::new(vec![Ok(""), Err("fatal: no upstream"), Ok("")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Pull);
    assert_eq!(result, Err("fatal: no upstream".to_string()));
}

#[test]
fn a_pull_failing_on_conflicts_from_before_shows_gits_error() {
    let error = "error: Pulling is not possible because you have unmerged files.";
    let runner = FakeRunner::new(vec![Ok("a.rs\0"), Err(error)]);
    let result = run_git_action(&runner, "/repo", &GitAction::Pull);
    assert_eq!(result, Err(error.to_string()));
    assert_eq!(
        runner.args()[0],
        [
            "-C",
            "/repo",
            "diff",
            "--name-only",
            "-z",
            "--diff-filter=U"
        ]
    );
    assert_eq!(runner.args()[1], ["-C", "/repo", "pull", "--no-edit"]);
}

#[test]
fn unstaging_restores_the_index_from_head() {
    let runner = FakeRunner::new(vec![Ok("abc\n"), Ok("")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Unstage(paths()));
    assert_eq!(result, Ok(String::new()));
    let calls = runner.calls.lock().unwrap();
    assert_eq!(
        calls[0].args,
        ["-C", "/repo", "rev-parse", "--verify", "--quiet", "HEAD"]
    );
    assert_eq!(
        calls[1],
        call(
            "git",
            &[
                "-C",
                "/repo",
                "--literal-pathspecs",
                "restore",
                "--staged",
                "--pathspec-from-file=-",
                "--pathspec-file-nul"
            ],
            Some("new.rs\0old.rs\0"),
        )
    );
}

#[test]
fn unstaging_without_commits_removes_paths_from_the_index() {
    let runner = FakeRunner::new(vec![Err("fatal: no HEAD"), Ok("")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Unstage(paths()));
    assert_eq!(result, Ok(String::new()));
    assert_eq!(
        runner.calls.lock().unwrap()[1],
        call(
            "git",
            &[
                "-C",
                "/repo",
                "--literal-pathspecs",
                "rm",
                "--cached",
                "-r",
                "--quiet",
                "--ignore-unmatch",
                "--pathspec-from-file=-",
                "--pathspec-file-nul"
            ],
            Some("new.rs\0old.rs\0"),
        )
    );
}

#[test]
fn commit_with_nothing_staged_is_an_error() {
    let runner = FakeRunner::new(vec![Err(""), Ok("")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Commit("Fix it".to_string()));
    assert_eq!(result, Err(NOTHING_STAGED.to_string()));
    assert_eq!(
        runner.args(),
        vec![
            vec![
                "-C",
                "/repo",
                "rev-parse",
                "--verify",
                "--quiet",
                "MERGE_HEAD"
            ],
            vec!["-C", "/repo", "diff", "--cached", "--quiet"]
        ]
    );
}

#[test]
fn a_merge_that_stages_nothing_can_still_be_committed() {
    let runner = FakeRunner::new(vec![Ok("abc\n"), Ok("[main abc] Merge")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Commit("Merge".to_string()));
    assert_eq!(result, Ok("Committed".to_string()));
    assert_eq!(runner.args()[1], ["-C", "/repo", "commit", "-m", "Merge"]);
}

#[test]
fn commit_runs_git_commit_with_the_message() {
    let runner = FakeRunner::new(vec![Err(""), Err(""), Ok("[main abc] Fix it")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Commit("Fix it".to_string()));
    assert_eq!(result, Ok("Committed".to_string()));
    assert_eq!(runner.args()[2], ["-C", "/repo", "commit", "-m", "Fix it"]);
}

#[test]
fn a_failed_commit_shows_its_error_in_one_line() {
    let runner = FakeRunner::new(vec![
        Err(""),
        Err(""),
        Err("hint: x\nerror: gpg failed\nmore"),
    ]);
    let result = run_git_action(&runner, "/repo", &GitAction::Commit("Fix it".to_string()));
    assert_eq!(result, Err("error: gpg failed".to_string()));
}

#[test]
fn pull_and_push_run_git_in_the_repository() {
    let runner = FakeRunner::new(vec![Ok(""), Ok(""), Ok("")]);
    assert_eq!(
        run_git_action(&runner, "/repo", &GitAction::Pull),
        Ok("Pulled".to_string())
    );
    assert_eq!(
        run_git_action(&runner, "/repo", &GitAction::Push),
        Ok("Pushed".to_string())
    );
    assert_eq!(
        *runner.calls.lock().unwrap(),
        vec![
            call(
                "git",
                &[
                    "-C",
                    "/repo",
                    "diff",
                    "--name-only",
                    "-z",
                    "--diff-filter=U"
                ],
                None
            ),
            call("git", &["-C", "/repo", "pull", "--no-edit"], None),
            call("git", &["-C", "/repo", "push"], None),
        ]
    );
}

#[test]
fn only_commit_pull_and_push_may_prompt_on_the_terminal() {
    let paths = vec!["a.rs".to_string()];
    assert!(GitAction::Commit("Fix".to_string()).may_prompt());
    assert!(GitAction::Pull.may_prompt());
    assert!(GitAction::Push.may_prompt());
    assert!(!GitAction::Stage(paths.clone()).may_prompt());
    assert!(!GitAction::Unstage(paths).may_prompt());
}

#[test]
fn a_multi_line_git_error_shows_its_fatal_line() {
    let error = "hint: x\nfatal: The current branch main has no upstream branch.\nTo push...";
    let runner = FakeRunner::new(vec![Err(error)]);
    let result = run_git_action(&runner, "/repo", &GitAction::Push);
    assert_eq!(
        result,
        Err("fatal: The current branch main has no upstream branch.".to_string())
    );
}

#[test]
fn an_error_without_fatal_shows_its_first_line() {
    assert_eq!(
        one_line_error("\n  could not lock  \nsecond"),
        "could not lock"
    );
}

#[test]
fn nothing_is_staged_when_conflicts_cannot_be_listed() {
    let runner = FakeRunner::new(vec![Err("fatal: index file corrupt"), Ok("")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Stage(paths()));
    assert_eq!(result, Err("fatal: index file corrupt".to_string()));
    assert_eq!(runner.args().len(), 1);
}

#[test]
fn a_pull_does_not_start_when_conflicts_cannot_be_listed() {
    let runner = FakeRunner::new(vec![Err("fatal: index file corrupt"), Ok("")]);
    let result = run_git_action(&runner, "/repo", &GitAction::Pull);
    assert_eq!(result, Err("fatal: index file corrupt".to_string()));
    assert_eq!(runner.args().len(), 1);
}

#[test]
fn a_failed_pull_shows_its_own_error_when_conflicts_cannot_be_listed_after_it() {
    let runner = FakeRunner::new(vec![
        Ok(""),
        Err("fatal: no upstream"),
        Err("fatal: index file corrupt"),
    ]);
    let result = run_git_action(&runner, "/repo", &GitAction::Pull);
    assert_eq!(result, Err("fatal: no upstream".to_string()));
}
