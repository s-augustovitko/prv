use super::*;
use crate::test_support::{FakeRunner, file, file_with_hunks, hunk, string_set};

fn listing<'a>(paths: &[&'a str]) -> HashSet<&'a str> {
    paths.iter().copied().collect()
}

/// `src/new.rs`, renamed from `src/old.rs`.
fn renamed() -> FileDiff {
    let mut file = file_with_hunks("src/new.rs", Vec::new());
    file.old_path = Some("src/old.rs".to_string());
    file
}

fn sample_files() -> Vec<FileDiff> {
    vec![
        file_with_hunks("src/a.rs", Vec::new()),
        file_with_hunks("src/b.rs", Vec::new()),
        renamed(),
    ]
}

#[test]
fn files_with_nothing_unstaged_are_fully_staged() {
    let staged = fully_staged(&sample_files(), &listing(&["src/b.rs"]));
    assert_eq!(staged, string_set(&["src/a.rs", "src/new.rs"]));
}

#[test]
fn a_rename_with_its_old_path_unstaged_is_not_fully_staged() {
    let staged = fully_staged(&sample_files(), &listing(&["src/old.rs"]));
    assert_eq!(staged, string_set(&["src/a.rs", "src/b.rs"]));
}

#[test]
fn without_files_nothing_is_fully_staged() {
    assert_eq!(fully_staged(&[], &listing(&["src/a.rs"])), string_set(&[]));
}

#[test]
fn only_files_both_staged_and_unstaged_are_partly_staged() {
    let partly = partly_staged(
        &sample_files(),
        &listing(&["src/a.rs", "src/b.rs"]),
        &listing(&["src/a.rs"]),
    );
    assert_eq!(partly, string_set(&["src/a.rs"]));
}

#[test]
fn a_rename_is_partly_staged_under_its_old_or_new_path() {
    let partly = partly_staged(
        &sample_files(),
        &listing(&["src/new.rs"]),
        &listing(&["src/old.rs"]),
    );
    assert_eq!(partly, string_set(&["src/new.rs"]));
}

#[test]
fn without_unstaged_changes_nothing_is_partly_staged() {
    let partly = partly_staged(&sample_files(), &listing(&["src/a.rs"]), &listing(&[]));
    assert_eq!(partly, string_set(&[]));
}

#[test]
fn unstaged_paths_missing_from_the_diff_are_index_only_changes_in_order() {
    let hidden = index_only_changes(
        &sample_files(),
        &listing(&["src/z.rs", "src/a.rs", "src/old.rs", "src/c.rs"]),
    );
    let paths: Vec<&str> = hidden.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["src/c.rs", "src/z.rs"]);
    assert_eq!(hidden[0].content, FileContent::NoTextChanges);
    assert_eq!(hidden[0].old_path, None);
}

#[test]
fn unstaged_paths_shown_in_the_diff_are_no_index_only_changes() {
    let hidden = index_only_changes(&sample_files(), &listing(&["src/a.rs", "src/new.rs"]));
    assert_eq!(hidden, Vec::new());
}

#[test]
fn unmerged_paths_come_from_gits_conflict_listing() {
    let runner = FakeRunner::new(vec![Ok("src/a.rs\0src/b c.rs\0")]);
    assert_eq!(
        unmerged_paths(&runner, "/repo"),
        Ok(string_set(&["src/a.rs", "src/b c.rs"]))
    );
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

#[test]
fn a_failing_conflict_listing_is_an_error() {
    let runner = FakeRunner::new(vec![Err("not a git repository")]);
    assert_eq!(
        unmerged_paths(&runner, "/repo"),
        Err("not a git repository".to_string())
    );
}

const STAGED_DIFF: &str =
    "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-a\n+b";
const UNSTAGED_DIFF: &str =
    "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -9 +9 @@\n-x\n+y";

#[test]
fn a_partly_staged_file_gets_its_staged_and_unstaged_hunks() {
    let runner = FakeRunner::new(vec![Ok(STAGED_DIFF), Ok(UNSTAGED_DIFF)]);
    let splits = split_hunks(
        &runner,
        "/repo",
        &sample_files(),
        &string_set(&["src/a.rs"]),
    )
    .unwrap();
    let expected = StagedSplit {
        staged: vec![hunk("@@ -1 +1 @@", &["-a", "+b"])],
        unstaged: vec![hunk("@@ -9 +9 @@", &["-x", "+y"])],
    };
    assert_eq!(splits, HashMap::from([("src/a.rs".to_string(), expected)]));
    let flags = [
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ];
    let staged_args: Vec<&str> = ["-C", "/repo", "--literal-pathspecs", "diff", "--cached"]
        .into_iter()
        .chain(flags)
        .chain(["--", "src/a.rs"])
        .collect();
    let unstaged_args: Vec<&str> = ["-C", "/repo", "--literal-pathspecs", "diff"]
        .into_iter()
        .chain(flags)
        .chain(["--", "src/a.rs"])
        .collect();
    assert_eq!(runner.args(), [staged_args, unstaged_args]);
}

#[test]
fn a_renamed_file_is_split_under_its_new_and_old_paths() {
    let staged = "diff --git a/src/old.rs b/src/new.rs\nsimilarity index 90%\nrename from src/old.rs\nrename to src/new.rs\n--- a/src/old.rs\n+++ b/src/new.rs\n@@ -1 +1 @@\n-a\n+b";
    let unstaged = "diff --git a/src/new.rs b/src/new.rs\n--- a/src/new.rs\n+++ b/src/new.rs\n@@ -2 +2 @@\n-c\n+d";
    let runner = FakeRunner::new(vec![Ok(staged), Ok(unstaged)]);
    let splits = split_hunks(
        &runner,
        "/repo",
        &sample_files(),
        &string_set(&["src/new.rs"]),
    )
    .unwrap();
    let split = &splits["src/new.rs"];
    assert_eq!(split.staged, [hunk("@@ -1 +1 @@", &["-a", "+b"])]);
    assert_eq!(split.unstaged, [hunk("@@ -2 +2 @@", &["-c", "+d"])]);
    assert_eq!(runner.args()[0][10..], ["--", "src/new.rs", "src/old.rs"]);
}

#[test]
fn only_partly_staged_files_with_text_changes_are_split() {
    let files = vec![
        file_with_hunks("src/a.rs", Vec::new()),
        file("logo.png", FileContent::Binary),
    ];
    let runner = FakeRunner::new(Vec::new());
    let splits = split_hunks(&runner, "/repo", &files, &string_set(&["logo.png"])).unwrap();
    assert_eq!(splits, HashMap::new());
    assert_eq!(runner.args(), Vec::<Vec<String>>::new(), "git is not asked");
}

#[test]
fn a_failing_split_diff_is_an_error() {
    let runner = FakeRunner::new(vec![Err("fatal: bad index")]);
    let result = split_hunks(
        &runner,
        "/repo",
        &sample_files(),
        &string_set(&["src/a.rs"]),
    );
    assert_eq!(result, Err("fatal: bad index".to_string()));
}
