use std::fs;

use super::*;
use crate::local::test_helpers::root_of;
use crate::test_support::{FakeRunner, TempDir, hunk};

#[test]
fn a_file_without_a_final_newline_says_so_like_git() {
    assert_eq!(
        added_lines("a\nb"),
        FileContent::Hunks(vec![hunk("@@ -0,0 +1,2 @@", &["+a", "+b", NO_NEWLINE])])
    );
    assert_eq!(
        added_lines("a\n"),
        FileContent::Hunks(vec![hunk("@@ -0,0 +1 @@", &["+a"])])
    );
    assert_eq!(added_lines(""), FileContent::NoTextChanges);
}

#[test]
fn a_lone_carriage_return_at_the_end_is_dropped_like_git() {
    assert_eq!(
        added_lines("a\r\nb\r"),
        FileContent::Hunks(vec![hunk("@@ -0,0 +1,2 @@", &["+a", "+b", NO_NEWLINE])])
    );
    assert_eq!(
        added_lines("a\r"),
        FileContent::Hunks(vec![hunk("@@ -0,0 +1 @@", &["+a", NO_NEWLINE])])
    );
}

#[test]
fn a_file_that_grew_past_the_limit_is_too_large() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    let path = dir.path().join("grows.log");
    let big = vec![b'x'; usize::try_from(MAX_UNTRACKED_FILE_BYTES).unwrap() + 1];
    fs::write(&path, big).unwrap();
    let runner = FakeRunner::new(vec![Ok("2222222bbbb\n")]);
    let grown = regular_file(&runner, &root, "grows.log", &path, 1);
    assert_eq!(
        (grown.content, grown.content_id.as_deref()),
        (FileContent::TooLarge, Some("2222222"))
    );
}

#[test]
fn an_unreadable_file_is_not_read() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    let runner = FakeRunner::new(Vec::new());
    let path = dir.path().join("gone.txt");
    let unreadable = regular_file(&runner, &root, "gone.txt", &path, 5);
    assert_eq!(
        (unreadable.content, unreadable.content_id),
        (FileContent::NotRead, None)
    );
}
