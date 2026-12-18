use std::collections::HashMap;

use crate::diff::{FileContent, StagedSplit};
use crate::review::test_helpers::{BINARY, CODE, FORMATTING, FUNCTIONAL, UNIT, state, state_with};
use crate::review::{DiffLine, ReviewState, Stage, Tab};
use crate::test_support::{group, hunk};
use crate::verdict::Verdict;

#[test]
fn diff_line_count_adds_the_note_headers_and_markers() {
    let mut state = state();
    state.selected = 2;
    assert_eq!(state.diff_line_count(), 4, "note + header + 2 lines");
    state.tab = Tab::Functional;
    assert_eq!(state.diff_line_count(), 3, "header + line + marker");
    state.tab = Tab::NoOps;
    state.selected = 3;
    assert_eq!(
        state.diff_line_count(),
        3,
        "header + 2 lines, no marker for a sure no-op"
    );
}

#[test]
fn diff_line_count_is_one_for_files_without_hunks_and_zero_without_a_file() {
    let mut state = state();
    state.selected = 3;
    assert_eq!(state.diff_line_count(), 1);
    state.selected = 99;
    assert_eq!(state.diff_line_count(), 0);
}

#[test]
fn selected_group_counts_a_separator_per_file() {
    let mut state = state();
    state.groups = Some(vec![group("All", &["src/a.rs", "logo.png"])]);
    assert!(state.group_or_folder_selected());
    assert_eq!(state.selected_files(), [CODE, BINARY]);
    assert_eq!(state.diff_line_count(), 1 + 4 + 1 + 1);
    state.selected = 2;
    assert!(!state.group_or_folder_selected());
    assert_eq!(state.selected_files(), [CODE]);
    assert_eq!(state.diff_line_count(), 4);
}

#[test]
fn selected_folder_counts_a_separator_per_file() {
    let mut state = state();
    state.selected = 1;
    assert!(state.group_or_folder_selected());
    assert_eq!(state.selected_files(), [CODE]);
    assert_eq!(state.diff_line_count(), 1 + 4);
}

#[test]
fn selected_root_shows_every_file_of_the_tab_with_a_separator_each() {
    let state = state();
    assert!(state.group_or_folder_selected());
    assert_eq!(state.selected_files(), [CODE, BINARY]);
    assert_eq!(state.diff_line_count(), 1 + 4 + 1 + 1);
}

#[test]
fn nothing_selected_has_no_files() {
    let mut state = state();
    state.selected = 99;
    assert!(!state.group_or_folder_selected());
    assert_eq!(state.selected_files(), Vec::<usize>::new());
}

#[test]
fn hidden_noop_hunks_are_counted_outside_the_noops_tab() {
    let mut state = state();
    assert_eq!(state.hidden_noop_hunks(CODE), 1);
    assert_eq!(state.hidden_noop_hunks(UNIT), 0);
    assert_eq!(state.hidden_noop_hunks(BINARY), 0);
    state.tab = Tab::NoOps;
    assert_eq!(state.hidden_noop_hunks(CODE), 0);
}

#[test]
fn diff_layout_lists_every_line_in_order() {
    let mut state = state();
    state.selected = 2;
    assert_eq!(
        state.diff_layout(),
        [
            DiffLine::HiddenNote(1),
            DiffLine::Header(CODE, 0),
            DiffLine::Body(CODE, 0, 0),
            DiffLine::Body(CODE, 0, 1),
        ]
    );
    state.tab = Tab::Functional;
    assert_eq!(
        state.diff_layout(),
        [
            DiffLine::Header(FUNCTIONAL, 0),
            DiffLine::Body(FUNCTIONAL, 0, 0),
            DiffLine::Marker(FUNCTIONAL, 0),
        ]
    );
}

#[test]
fn diff_layout_of_a_group_has_separators_and_descriptions() {
    let mut state = state();
    state.groups = Some(vec![group("All", &["src/a.rs", "logo.png"])]);
    let layout = state.diff_layout();
    assert_eq!(layout[0], DiffLine::Separator(CODE));
    assert_eq!(
        layout[5..],
        [DiffLine::Separator(BINARY), DiffLine::Description(BINARY)]
    );
}

#[test]
fn only_paths_headers_and_hunk_lines_are_searchable() {
    let state = state();
    for (line, want) in [
        (DiffLine::Separator(CODE), Some("src/a.rs")),
        (DiffLine::Header(CODE, 0), Some("@@ -1 +1 @@")),
        (DiffLine::Body(CODE, 0, 1), Some("+b")),
        (DiffLine::HiddenNote(1), None),
        (DiffLine::Description(BINARY), None),
        (DiffLine::Marker(CODE, 0), None),
    ] {
        assert_eq!(state.diff_line_text(line), want, "{line:?}");
    }
}

#[test]
fn search_matches_ignore_case() {
    let mut state = state();
    state.selected = 2;
    assert_eq!(state.search_matches(), Vec::<usize>::new());
    state.search = "B".to_string();
    assert_eq!(state.search_matches(), [3]);
    state.search = "@@".to_string();
    assert_eq!(state.search_matches(), [1]);
    state.search = "nothing".to_string();
    assert_eq!(state.search_matches(), Vec::<usize>::new());
}

#[test]
fn diff_width_is_the_widest_drawn_line() {
    let mut state = state_with(|pr| {
        pr.files[CODE].content = FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+\tab"])]);
    });
    state.verdicts[CODE] = vec![Verdict::Real];
    assert_eq!(
        state.diff_width(),
        11,
        "the header is 11 wide, the line 1 + 4 + 2"
    );
    state.selected = 99;
    assert_eq!(state.diff_width(), 0);
}

#[test]
fn search_matches_tabs_as_drawn() {
    let mut state = state_with(|pr| {
        pr.files[CODE].content = FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+a\tb"])]);
    });
    state.verdicts[CODE] = vec![Verdict::Real];
    state.selected = 2;
    state.search = "a    b".to_string();
    assert_eq!(state.search_matches(), [1]);
}

#[test]
fn diff_width_counts_screen_columns() {
    let mut state = state_with(|pr| {
        pr.files[CODE].content = FileContent::Hunks(vec![hunk("@", &["+文件文件文件文件"])]);
    });
    state.verdicts[CODE] = vec![Verdict::Real];
    assert_eq!(state.diff_width(), 17);
}

#[test]
fn file_bars_do_not_count_toward_the_diff_width() {
    let mut state =
        state_with(|pr| pr.files[BINARY].path = "a/very/long/path/to/logo.png".to_string());
    state.groups = Some(vec![group(
        "All",
        &["src/a.rs", "a/very/long/path/to/logo.png"],
    )]);
    assert_eq!(
        state.diff_width(),
        11,
        "the widest hunk header, not the 28 column path"
    );
}

#[test]
fn warned_hunks_stay_with_the_real_changes() {
    let mut state = state();
    state.selected = 2;
    state.verdicts[CODE][1] = Verdict::NoOpWithWarning;
    assert_eq!(state.hunks_in_tab(CODE, Tab::Changes), [0, 1]);
    assert_eq!(state.hunks_in_tab(CODE, Tab::NoOps), Vec::<usize>::new());
    assert_eq!(state.files_in_tab(Tab::NoOps), [FORMATTING]);
    assert_eq!(
        state.diff_line_count(),
        1 + 2 + 1 + 2 + 1,
        "two hunks and the marker"
    );
}

/// The sample review with `src/a.rs` partly staged: one hunk staged, two unstaged.
fn partly_staged_state() -> ReviewState {
    let mut state = state_with(|pr| {
        let split = StagedSplit {
            staged: vec![hunk("@@ -1 +1 @@", &["-a", "+b"])],
            unstaged: vec![
                hunk("@@ -9 +9 @@", &["- x", "+x"]),
                hunk("@@ -20 +20 @@", &["+found"]),
            ],
        };
        pr.split_hunks = HashMap::from([("src/a.rs".to_string(), split)]);
    });
    state.selected = 2;
    state
}

#[test]
fn a_partly_staged_file_shows_its_unstaged_then_its_staged_changes() {
    let state = partly_staged_state();
    assert_eq!(
        state.diff_layout(),
        [
            DiffLine::HiddenNote(1),
            DiffLine::StageTitle(CODE, Stage::Unstaged),
            DiffLine::StageHeader(CODE, Stage::Unstaged, 1),
            DiffLine::StageBody(CODE, Stage::Unstaged, 1, 0),
            DiffLine::StageTitle(CODE, Stage::Staged),
            DiffLine::StageHeader(CODE, Stage::Staged, 0),
            DiffLine::StageBody(CODE, Stage::Staged, 0, 0),
            DiffLine::StageBody(CODE, Stage::Staged, 0, 1),
        ],
        "the unstaged no-op is hidden, the change no hunk explains is shown"
    );
}

#[test]
fn the_noops_tab_shows_only_the_staged_and_unstaged_no_ops() {
    let mut state = partly_staged_state();
    state.tab = Tab::NoOps;
    assert_eq!(state.selected_files(), [CODE]);
    assert_eq!(
        state.diff_layout(),
        [
            DiffLine::StageTitle(CODE, Stage::Unstaged),
            DiffLine::StageHeader(CODE, Stage::Unstaged, 0),
            DiffLine::StageBody(CODE, Stage::Unstaged, 0, 0),
            DiffLine::StageBody(CODE, Stage::Unstaged, 0, 1),
            DiffLine::StageTitle(CODE, Stage::Staged),
        ]
    );
}

#[test]
fn a_staged_or_unstaged_hunk_keeps_the_note_of_the_hunk_it_belongs_to() {
    let mut state = partly_staged_state();
    state.verdicts[CODE] = vec![
        Verdict::Unchecked("offline".to_string()),
        Verdict::NoOpWithWarning,
    ];
    assert_eq!(
        state.diff_layout(),
        [
            DiffLine::StageTitle(CODE, Stage::Unstaged),
            DiffLine::StageHeader(CODE, Stage::Unstaged, 0),
            DiffLine::StageBody(CODE, Stage::Unstaged, 0, 0),
            DiffLine::StageBody(CODE, Stage::Unstaged, 0, 1),
            DiffLine::StageMarker(CODE, Stage::Unstaged, 0, 1),
            DiffLine::StageHeader(CODE, Stage::Unstaged, 1),
            DiffLine::StageBody(CODE, Stage::Unstaged, 1, 0),
            DiffLine::StageTitle(CODE, Stage::Staged),
            DiffLine::StageHeader(CODE, Stage::Staged, 0),
            DiffLine::StageBody(CODE, Stage::Staged, 0, 0),
            DiffLine::StageBody(CODE, Stage::Staged, 0, 1),
            DiffLine::StageMarker(CODE, Stage::Staged, 0, 0),
        ]
    );
}

#[test]
fn staged_hunks_match_old_lines_and_unstaged_hunks_match_new_lines() {
    let state = state_with(|pr| {
        pr.files[CODE].content = FileContent::Hunks(vec![
            hunk("@@ -1,3 +1,4 @@", &["+new"]),
            hunk("@@ -40,2 +41,2 @@", &["-a", "+b"]),
        ]);
        let split = StagedSplit {
            // Old lines 40-41 only; its new lines 1-2 would match the first hunk.
            staged: vec![hunk("@@ -40,2 +1,2 @@", &["-a", "+b"])],
            // New lines 2-3 only; its old lines 40-41 would match the second hunk.
            unstaged: vec![hunk("@@ -40,1 +2,2 @@", &["+new"])],
        };
        pr.split_hunks = HashMap::from([("src/a.rs".to_string(), split)]);
    });
    let staged = &state.stage_hunks(CODE, Stage::Staged)[0];
    let unstaged = &state.stage_hunks(CODE, Stage::Unstaged)[0];
    assert_eq!(state.combined_hunks_of(CODE, Stage::Staged, staged), [1]);
    assert_eq!(
        state.combined_hunks_of(CODE, Stage::Unstaged, unstaged),
        [0]
    );
}

#[test]
fn hunks_without_line_ranges_match_no_hunk() {
    let state = partly_staged_state();
    let broken = hunk("@@ broken", &["+x"]);
    assert_eq!(
        state.combined_hunks_of(CODE, Stage::Staged, &broken),
        Vec::<usize>::new()
    );
}

#[test]
fn a_partly_staged_side_without_changes_shows_only_its_title() {
    let mut state = state_with(|pr| {
        let split = StagedSplit {
            staged: vec![hunk("@@ -1 +1 @@", &["+b"])],
            unstaged: Vec::new(),
        };
        pr.split_hunks = HashMap::from([("src/a.rs".to_string(), split)]);
    });
    state.selected = 2;
    assert_eq!(
        state.diff_layout(),
        [
            DiffLine::HiddenNote(1),
            DiffLine::StageTitle(CODE, Stage::Unstaged),
            DiffLine::StageTitle(CODE, Stage::Staged),
            DiffLine::StageHeader(CODE, Stage::Staged, 0),
            DiffLine::StageBody(CODE, Stage::Staged, 0, 0),
        ]
    );
}

#[test]
fn search_finds_lines_of_partly_staged_changes() {
    let mut state = partly_staged_state();
    state.search = "FOUND".to_string();
    assert_eq!(state.search_matches(), [3]);
    assert_eq!(state.diff_width(), "@@ -20 +20 @@".len());
}

#[test]
fn stage_hunks_are_empty_for_a_file_that_is_not_partly_staged() {
    let state = partly_staged_state();
    assert_eq!(state.stage_hunks(UNIT, Stage::Staged), []);
    assert_eq!(state.stage_hunks(CODE, Stage::Unstaged).len(), 2);
}
