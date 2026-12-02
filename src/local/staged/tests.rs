use super::*;
use crate::test_support::{FakeRunner, file_with_hunks};

fn listing<'a>(paths: &[&'a str]) -> HashSet<&'a str> {
    paths.iter().copied().collect()
}

fn owned(paths: &[&str]) -> HashSet<String> {
    paths.iter().map(|path| (*path).to_string()).collect()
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
    assert_eq!(staged, owned(&["src/a.rs", "src/new.rs"]));
}

#[test]
fn a_rename_with_its_old_path_unstaged_is_not_fully_staged() {
    let staged = fully_staged(&sample_files(), &listing(&["src/old.rs"]));
    assert_eq!(staged, owned(&["src/a.rs", "src/b.rs"]));
}

#[test]
fn without_files_nothing_is_fully_staged() {
    assert_eq!(fully_staged(&[], &listing(&["src/a.rs"])), owned(&[]));
}

#[test]
fn only_files_both_staged_and_unstaged_are_partly_staged() {
    let partly = partly_staged(
        &sample_files(),
        &listing(&["src/a.rs", "src/b.rs"]),
        &listing(&["src/a.rs"]),
    );
    assert_eq!(partly, owned(&["src/a.rs"]));
}

#[test]
fn a_rename_is_partly_staged_under_its_old_or_new_path() {
    let partly = partly_staged(
        &sample_files(),
        &listing(&["src/new.rs"]),
        &listing(&["src/old.rs"]),
    );
    assert_eq!(partly, owned(&["src/new.rs"]));
}

#[test]
fn without_unstaged_changes_nothing_is_partly_staged() {
    let partly = partly_staged(&sample_files(), &listing(&["src/a.rs"]), &listing(&[]));
    assert_eq!(partly, owned(&[]));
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
        owned(&["src/a.rs", "src/b c.rs"])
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
fn a_failing_conflict_listing_means_no_unmerged_paths() {
    let runner = FakeRunner::new(vec![Err("not a git repository")]);
    assert_eq!(unmerged_paths(&runner, "/repo"), owned(&[]));
}
