use crate::diff::FileContent;
use crate::review::test_helpers::{BINARY, CODE, FORMATTING, FUNCTIONAL, UNIT, state, state_with};
use crate::review::{DiffLine, Tab};
use crate::test_support::{group, hunk};
use crate::verdict::Verdict;

#[test]
fn diff_line_count_adds_the_note_headers_and_markers() {
    let mut state = state();
    state.selected = 1;
    assert_eq!(state.diff_line_count(), 4, "note + header + 2 lines");
    state.tab = Tab::Functional;
    assert_eq!(state.diff_line_count(), 3, "header + line + marker");
    state.tab = Tab::NoOps;
    state.selected = 2;
    assert_eq!(
        state.diff_line_count(),
        3,
        "header + 2 lines, no marker for a sure no-op"
    );
}

#[test]
fn diff_line_count_is_one_for_files_without_hunks_and_zero_without_a_file() {
    let mut state = state();
    state.selected = 2;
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
    let state = state();
    assert!(state.group_or_folder_selected());
    assert_eq!(state.selected_files(), [CODE]);
    assert_eq!(state.diff_line_count(), 1 + 4);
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
    state.selected = 1;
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
    assert_eq!(
        state.diff_line_text(DiffLine::Separator(CODE)),
        Some("src/a.rs")
    );
    assert_eq!(
        state.diff_line_text(DiffLine::Header(CODE, 0)),
        Some("@@ -1 +1 @@")
    );
    assert_eq!(state.diff_line_text(DiffLine::Body(CODE, 0, 1)), Some("+b"));
    assert_eq!(state.diff_line_text(DiffLine::HiddenNote(1)), None);
    assert_eq!(state.diff_line_text(DiffLine::Description(BINARY)), None);
    assert_eq!(state.diff_line_text(DiffLine::Marker(CODE, 0)), None);
}

#[test]
fn search_matches_ignore_case() {
    let mut state = state();
    state.selected = 1;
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
    state.selected = 1;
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
    state.selected = 1;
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
