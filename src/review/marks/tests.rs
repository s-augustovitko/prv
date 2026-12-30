use std::collections::HashSet;

use crate::diff::FileContent;
use crate::review::marks::ReviewProgress;
use crate::review::test_helpers::{BINARY, CODE, UNIT, state, state_with};
use crate::review::{MarkKind, Row, Tab};
use crate::store::FileMarks;
use crate::test_support::{group, hunk};
use crate::verdict::Verdict;

#[test]
fn marks_survive_verdict_changes() {
    let mut state = state();
    state.selected = 2;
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
    state.selected = 2;
    state.tab = Tab::Unit;
    state.toggle_selected();
    let moved = state_with(|pr| {
        pr.files[UNIT].content = FileContent::Hunks(vec![hunk("@@ -50 +50 @@", &["+t"])]);
    });
    let changed = state_with(|pr| {
        pr.files[UNIT].content = FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+u"])]);
    });
    for (name, other, reviewed) in [("moved", moved, true), ("changed", changed, false)] {
        let mut other = other;
        other.marks.clone_from(&state.marks);
        assert_eq!(other.is_reviewed(UNIT, MarkKind::Real), reviewed, "{name}");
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
    state.selected = 2;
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
    state.selected = 2;
    state.toggle_selected();
    assert!(state.is_reviewed(CODE, MarkKind::NoOp));
    assert!(!state.is_reviewed(CODE, MarkKind::Real));
}

#[test]
fn a_mark_goes_stale_when_the_file_changes() {
    let mut state = state();
    state.selected = 2;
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
    state.show_groups(Tab::Changes, vec![group("All", &["src/a.rs", "logo.png"])]);
    state.selected = 3;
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
fn toggling_the_root_marks_every_file_of_the_tab() {
    let mut state = state();
    state.toggle_selected();
    assert!(state.is_reviewed(CODE, MarkKind::Real));
    assert!(state.is_reviewed(BINARY, MarkKind::Real));
    assert_eq!(state.review_progress(&Row::Root), ReviewProgress::Reviewed);
    state.toggle_selected();
    assert!(!state.is_reviewed(CODE, MarkKind::Real));
    assert_eq!(
        state.review_progress(&Row::Root),
        ReviewProgress::Unreviewed
    );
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
    state.selected = 2;
    state.toggle_selected();
    assert_eq!(state.tab_counts(Tab::Changes), (1, 2));
    assert_eq!(state.tab_counts(Tab::NoOps), (0, 2));
}

#[test]
fn a_mark_goes_stale_when_a_binary_or_renamed_file_changes() {
    let mut state = state();
    state.selected = 3;
    state.toggle_selected();
    assert!(state.is_reviewed(BINARY, MarkKind::Real));
    let changed = [
        (
            "content ID",
            state_with(|pr| pr.files[BINARY].content_id = Some("new blob".to_string())),
        ),
        (
            "old path",
            state_with(|pr| pr.files[BINARY].old_path = Some("old.png".to_string())),
        ),
    ];
    for (name, mut other) in changed {
        other.marks.clone_from(&state.marks);
        assert!(!other.is_reviewed(BINARY, MarkKind::Real), "{name}");
    }
}

#[test]
fn an_unread_file_has_its_own_mark() {
    let hash = |content: FileContent| {
        state_with(|pr| pr.files[BINARY].content = content).file_hashes[BINARY].clone()
    };
    assert_ne!(hash(FileContent::NotRead), hash(FileContent::TooLarge));
}

#[test]
fn local_changes_are_reviewed_when_fully_staged() {
    let mut state = state_with(|pr| pr.staged = Some(HashSet::from(["src/a.rs".to_string()])));
    state.selected = 2;
    state.toggle_selected();
    state.selected = UNIT;
    state.toggle_selected();
    for kind in [MarkKind::Real, MarkKind::NoOp] {
        assert!(state.is_reviewed(CODE, kind), "CODE, {kind:?}");
        assert!(
            !state.is_reviewed(UNIT, kind),
            "UNIT, {kind:?}: marks do not count"
        );
    }
}

#[test]
fn toggle_target_marks_when_one_file_is_unreviewed() {
    let mut state = state();
    state.show_groups(Tab::Changes, vec![group("All", &["src/a.rs", "logo.png"])]);
    state.selected = 0;
    state.set_reviewed(CODE, MarkKind::Real, true);
    assert_eq!(state.toggle_target(), (vec![CODE, BINARY], true));
}

#[test]
fn toggle_target_unmarks_when_every_file_is_reviewed() {
    let mut state = state();
    state.show_groups(Tab::Changes, vec![group("All", &["src/a.rs", "logo.png"])]);
    state.selected = 0;
    state.set_reviewed(CODE, MarkKind::Real, true);
    state.set_reviewed(BINARY, MarkKind::Real, true);
    assert_eq!(state.toggle_target(), (vec![CODE, BINARY], false));
}

#[test]
fn file_paths_include_the_old_path_of_a_rename() {
    let state = state_with(|pr| pr.files[CODE].old_path = Some("src/old.rs".to_string()));
    assert_eq!(
        state.file_paths(&[CODE, BINARY]),
        ["src/a.rs", "src/old.rs", "logo.png"]
    );
    assert_eq!(state.file_paths(&[]), Vec::<String>::new());
}

#[test]
fn a_partly_staged_file_is_not_reviewed_so_space_stages_the_rest() {
    let mut state = state_with(|pr| {
        pr.staged = Some(HashSet::new());
        pr.partly_staged = HashSet::from(["src/a.rs".to_string()]);
    });
    state.selected = 2;
    assert!(state.is_partly_staged(CODE));
    assert!(!state.is_partly_staged(UNIT));
    assert!(!state.is_reviewed(CODE, MarkKind::Real));
    assert_eq!(state.toggle_target(), (vec![CODE], true));
}

#[test]
fn only_conflicted_paths_are_conflicted() {
    let state = state_with(|pr| pr.conflicted = HashSet::from(["src/a.rs".to_string()]));
    assert!(state.is_conflicted(CODE));
    assert!(!state.is_conflicted(UNIT));
}

#[test]
fn the_staged_file_count_adds_fully_and_partly_staged_files() {
    let state = state_with(|pr| {
        pr.staged = Some(HashSet::from([
            "src/a.rs".to_string(),
            "logo.png".to_string(),
        ]));
        pr.partly_staged = HashSet::from(["src/fmt.rs".to_string()]);
    });
    assert_eq!(state.staged_file_count(), 3);
    assert_eq!(
        state_with(|_| {}).staged_file_count(),
        0,
        "a PR stages nothing"
    );
}

fn src_folder() -> Row {
    Row::Folder {
        group: None,
        path: "src".to_string(),
    }
}

#[test]
fn review_progress_tells_none_some_or_all_files_of_a_row_reviewed() {
    let mut state = state_with(|pr| pr.files[BINARY].path = "src/logo.png".to_string());
    assert_eq!(
        state.review_progress(&src_folder()),
        ReviewProgress::Unreviewed
    );
    assert_eq!(
        state.review_progress(&Row::File(CODE)),
        ReviewProgress::Unreviewed
    );
    state.set_reviewed(CODE, MarkKind::Real, true);
    assert_eq!(state.review_progress(&src_folder()), ReviewProgress::Partly);
    assert_eq!(
        state.review_progress(&Row::File(CODE)),
        ReviewProgress::Reviewed
    );
    state.set_reviewed(BINARY, MarkKind::Real, true);
    assert_eq!(
        state.review_progress(&src_folder()),
        ReviewProgress::Reviewed
    );
}

#[test]
fn a_partly_staged_file_makes_its_row_and_folders_partly_reviewed() {
    let state = state_with(|pr| {
        pr.staged = Some(HashSet::new());
        pr.partly_staged = HashSet::from(["src/a.rs".to_string()]);
    });
    assert_eq!(
        state.review_progress(&Row::File(CODE)),
        ReviewProgress::Partly
    );
    assert_eq!(state.review_progress(&src_folder()), ReviewProgress::Partly);
    assert_eq!(
        state.review_progress(&Row::File(BINARY)),
        ReviewProgress::Unreviewed
    );
}

#[test]
fn a_group_with_some_files_staged_is_partly_reviewed() {
    let mut state = state_with(|pr| pr.staged = Some(HashSet::from(["src/a.rs".to_string()])));
    state.show_groups(Tab::Changes, vec![group("Core", &["src/a.rs", "logo.png"])]);
    assert_eq!(
        state.review_progress(&Row::GroupHeading(0)),
        ReviewProgress::Partly
    );
}
