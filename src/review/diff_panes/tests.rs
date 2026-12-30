use super::*;

use crate::github::PullRequest;
use crate::review::Tab;
use crate::review::test_helpers::{
    BINARY, CODE, boxes, local_state_with, partly_staged_state, state,
};
use crate::test_support::string_set;

#[test]
fn a_pr_has_one_box_without_a_stage() {
    let mut state = state();
    state.selected = 2;
    assert_eq!(boxes(&state), [(None, vec![CODE])]);
}

#[test]
fn a_partly_staged_file_has_an_unstaged_box_above_a_staged_one() {
    assert_eq!(
        partly_staged_state().diff_panes(),
        [
            DiffPane {
                stage: Some(Stage::Unstaged),
                files: vec![CODE],
                lines: vec![
                    DiffLine::HiddenNote(1),
                    DiffLine::StageHeader(CODE, Stage::Unstaged, 1),
                    DiffLine::StageBody(CODE, Stage::Unstaged, 1, 0),
                ],
            },
            DiffPane {
                stage: Some(Stage::Staged),
                files: vec![CODE],
                lines: vec![
                    DiffLine::StageHeader(CODE, Stage::Staged, 0),
                    DiffLine::StageBody(CODE, Stage::Staged, 0, 0),
                    DiffLine::StageBody(CODE, Stage::Staged, 0, 1),
                ],
            },
        ],
        "the unstaged no-op is hidden, the change no hunk explains is shown"
    );
}

#[test]
fn a_file_with_changes_on_one_side_has_one_box_for_that_side() {
    let staged = |pr: &mut PullRequest| pr.staged = Some(string_set(&["src/a.rs"]));
    let conflicted = |pr: &mut PullRequest| pr.conflicted = string_set(&["src/a.rs"]);
    let cases = [
        ("staged", local_state_with(staged), Stage::Staged),
        ("unstaged", local_state_with(|_| {}), Stage::Unstaged),
        ("in conflict", local_state_with(conflicted), Stage::Unstaged),
    ];
    for (name, mut state, stage) in cases {
        state.selected = 2;
        assert_eq!(boxes(&state), [(Some(stage), vec![CODE])], "{name}");
        assert_eq!(
            state.diff_panes()[0].lines,
            [
                DiffLine::HiddenNote(1),
                DiffLine::Header(CODE, 0),
                DiffLine::Body(CODE, 0, 0),
                DiffLine::Body(CODE, 0, 1),
            ],
            "{name}"
        );
    }
}

#[test]
fn a_folder_puts_each_file_in_the_boxes_of_its_changes() {
    let mut state = partly_staged_state();
    state.pr.staged = Some(string_set(&["logo.png"]));
    state.selected = 0;
    assert_eq!(
        boxes(&state),
        [
            (Some(Stage::Unstaged), vec![CODE]),
            (Some(Stage::Staged), vec![CODE, BINARY]),
        ]
    );
    let panes = state.diff_panes();
    assert_eq!(panes[0].lines[0], DiffLine::Separator(CODE));
    assert_eq!(
        panes[1].lines[4..],
        [DiffLine::Separator(BINARY), DiffLine::Description(BINARY)]
    );
}

#[test]
fn a_partly_staged_file_without_a_split_diff_is_still_shown() {
    let state = |path: &str, selected: usize| {
        let mut state = local_state_with(|pr| pr.partly_staged = string_set(&[path]));
        state.selected = selected;
        state
    };
    assert_eq!(
        boxes(&state("logo.png", 3)),
        [
            (Some(Stage::Unstaged), vec![BINARY]),
            (Some(Stage::Staged), vec![BINARY]),
        ],
        "a binary file has nothing to split"
    );
    assert_eq!(
        boxes(&state("src/a.rs", 2)),
        [(Some(Stage::Unstaged), vec![CODE])],
        "removed from the index, but still on disk"
    );
}

#[test]
fn local_changes_without_a_selection_have_one_empty_box() {
    let mut state = local_state_with(|_| {});
    state.selected = 99;
    assert_eq!(boxes(&state), [(None, Vec::new())]);
}

#[test]
fn the_noops_tab_has_a_box_only_for_the_side_with_no_ops() {
    let mut state = partly_staged_state();
    state.tab = Tab::NoOps;
    assert_eq!(state.selected_files(), [CODE]);
    assert_eq!(boxes(&state), [(Some(Stage::Unstaged), vec![CODE])]);
    assert_eq!(
        state.diff_panes()[0].lines,
        [
            DiffLine::StageHeader(CODE, Stage::Unstaged, 0),
            DiffLine::StageBody(CODE, Stage::Unstaged, 0, 0),
            DiffLine::StageBody(CODE, Stage::Unstaged, 0, 1),
        ]
    );
}
