use crate::diff::FileContent;
use crate::review::test_helpers::{BINARY, CODE, UNIT, state, state_with};
use crate::review::{MarkKind, Tab};
use crate::store::FileMarks;
use crate::test_support::{group, hunk};
use crate::verdict::Verdict;

#[test]
fn marks_survive_verdict_changes() {
    let mut state = state();
    state.toggle_selected();
    state.verdicts[CODE] = vec![Verdict::Checking, Verdict::Checking];
    assert!(state.is_reviewed(CODE, MarkKind::Real), "still checking");
    state.verdicts[CODE] = vec![Verdict::NoOp, Verdict::Real];
    assert!(state.is_reviewed(CODE, MarkKind::Real), "verdicts changed");
    assert!(
        !state.is_reviewed(CODE, MarkKind::NoOp),
        "each side is marked on its own"
    );
}

#[test]
fn marks_ignore_line_numbers_but_not_content() {
    let mut state = state();
    state.selected = 0;
    state.tab = Tab::Unit;
    state.toggle_selected();
    let moved = state_with(|pr| {
        pr.files[UNIT].content = FileContent::Hunks(vec![hunk("@@ -50 +50 @@", &["+t"])]);
    });
    let changed = state_with(|pr| {
        pr.files[UNIT].content = FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+u"])]);
    });
    for (other, reviewed) in [(moved, true), (changed, false)] {
        let mut other = other;
        other.marks.clone_from(&state.marks);
        assert_eq!(other.is_reviewed(UNIT, MarkKind::Real), reviewed);
    }
}

#[test]
fn marks_tell_files_with_and_without_a_text_diff_apart() {
    let hash = |content: FileContent| {
        state_with(|pr| pr.files[BINARY].content = content).file_hashes[BINARY].clone()
    };
    assert_eq!(
        hash(FileContent::Binary),
        hash(FileContent::TooLarge),
        "the files API reports both without a patch"
    );
    assert_ne!(hash(FileContent::Binary), hash(FileContent::NoTextChanges));
}

#[test]
fn toggling_a_file_marks_and_unmarks_it() {
    let mut state = state();
    assert!(!state.is_reviewed(CODE, MarkKind::Real));
    state.toggle_selected();
    assert!(state.is_reviewed(CODE, MarkKind::Real));
    assert!(!state.is_reviewed(CODE, MarkKind::NoOp));
    state.toggle_selected();
    assert!(!state.is_reviewed(CODE, MarkKind::Real));
    assert_eq!(state.marks["src/a.rs"], FileMarks::default());
}

#[test]
fn toggling_in_noops_marks_the_noop_side() {
    let mut state = state();
    state.tab = Tab::NoOps;
    state.toggle_selected();
    assert!(state.is_reviewed(CODE, MarkKind::NoOp));
    assert!(!state.is_reviewed(CODE, MarkKind::Real));
}

#[test]
fn a_mark_goes_stale_when_the_file_changes() {
    let mut state = state();
    state.toggle_selected();
    let mut changed = state_with(|pr| {
        pr.files[CODE].content = FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+c"])]);
    });
    changed.marks = state.marks;
    assert!(!changed.is_reviewed(CODE, MarkKind::Real));
}

#[test]
fn toggling_a_group_marks_every_file_then_unmarks_them() {
    let mut state = state();
    state.groups = Some(vec![group("All", &["src/a.rs", "logo.png"])]);
    state.selected = 2;
    state.toggle_selected();
    assert!(state.is_reviewed(BINARY, MarkKind::Real));
    state.selected = 0;
    state.toggle_selected();
    assert!(state.is_reviewed(CODE, MarkKind::Real));
    assert!(state.is_reviewed(BINARY, MarkKind::Real));
    state.toggle_selected();
    assert!(!state.is_reviewed(CODE, MarkKind::Real));
    assert!(!state.is_reviewed(BINARY, MarkKind::Real));
}

#[test]
fn toggling_with_nothing_selected_does_nothing() {
    let mut state = state();
    state.selected = 99;
    state.toggle_selected();
    assert!(state.marks.is_empty());
}

#[test]
fn tab_counts_reviewed_and_total_files() {
    let mut state = state();
    assert_eq!(state.tab_counts(Tab::Changes), (0, 2));
    state.toggle_selected();
    assert_eq!(state.tab_counts(Tab::Changes), (1, 2));
    assert_eq!(state.tab_counts(Tab::NoOps), (0, 2));
}

#[test]
fn content_hash_changes_with_any_file_or_hunk() {
    let mut state = state();
    let before = state.content_hash().to_string();
    state.verdicts[CODE][0] = Verdict::NoOp;
    assert_eq!(state.content_hash(), before, "verdicts are not content");
    let changed = [
        state_with(|pr| {
            pr.files[UNIT].content = FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+u"])]);
        }),
        state_with(|pr| pr.files[UNIT].path = "src/b_test.go".to_string()),
        state_with(|pr| pr.files[BINARY].content = FileContent::NoTextChanges),
        state_with(|pr| {
            pr.files[UNIT].content = FileContent::Hunks(vec![hunk("@@ -2 +2 @@", &["+t"])]);
        }),
    ];
    for other in changed {
        assert_ne!(other.content_hash(), before);
    }
}

#[test]
fn a_mark_goes_stale_when_a_binary_or_renamed_file_changes() {
    let mut state = state();
    state.selected = 1;
    state.toggle_selected();
    let changed = [
        state_with(|pr| pr.files[BINARY].content_id = Some("new blob".to_string())),
        state_with(|pr| pr.files[BINARY].old_path = Some("old.png".to_string())),
    ];
    for mut other in changed {
        other.marks.clone_from(&state.marks);
        assert!(!other.is_reviewed(BINARY, MarkKind::Real));
        assert_ne!(other.content_hash(), state.content_hash());
    }
}

#[test]
fn an_unread_file_has_its_own_mark() {
    let hash = |content: FileContent| {
        state_with(|pr| pr.files[BINARY].content = content).file_hashes[BINARY].clone()
    };
    assert_ne!(hash(FileContent::NotRead), hash(FileContent::TooLarge));
}
