use std::collections::HashSet;

use crate::review::test_helpers::{
    BINARY, BLACKBOX, CODE, FORMATTING, FUNCTIONAL, UNIT, state, state_with,
};
use crate::review::{MarkKind, Row, Tab};
use crate::test_support::group;
use crate::verdict::Verdict;

#[test]
fn tabs_have_titles_and_mark_kinds() {
    let titles: Vec<&str> = Tab::ALL.iter().map(|tab| tab.title()).collect();
    assert_eq!(
        titles,
        ["Changes", "Unit", "Functional", "Blackbox", "No-ops"]
    );
    assert_eq!(MarkKind::for_tab(Tab::NoOps), MarkKind::NoOp);
    for tab in &Tab::ALL[..4] {
        assert_eq!(MarkKind::for_tab(*tab), MarkKind::Real);
    }
}

#[test]
fn new_state_starts_on_changes_at_the_top() {
    let state = state();
    assert_eq!(state.tab, Tab::Changes);
    assert_eq!(state.selected, 0);
    assert_eq!(state.groups, None);
    assert!(!state.grouping_running);
}

#[test]
fn files_go_to_their_category_tab_and_noop_hunks_to_noops() {
    let state = state();
    assert_eq!(state.files_in_tab(Tab::Changes), [CODE, BINARY]);
    assert_eq!(state.files_in_tab(Tab::Unit), [UNIT]);
    assert_eq!(state.files_in_tab(Tab::Functional), [FUNCTIONAL]);
    assert_eq!(state.files_in_tab(Tab::Blackbox), [BLACKBOX]);
    assert_eq!(state.files_in_tab(Tab::NoOps), [CODE, FORMATTING]);
}

#[test]
fn hunks_are_split_between_real_and_noop() {
    let state = state();
    assert_eq!(state.hunks_in_tab(CODE, Tab::Changes), [0]);
    assert_eq!(state.hunks_in_tab(CODE, Tab::NoOps), [1]);
    assert_eq!(
        state.hunks_in_tab(BINARY, Tab::Changes),
        Vec::<usize>::new()
    );
}

#[test]
fn hunks_without_a_verdict_count_as_real() {
    let mut state = state();
    state.verdicts.clear();
    assert_eq!(state.hunks_in_tab(CODE, Tab::Changes), [0, 1]);
    assert_eq!(state.hunks_in_tab(CODE, Tab::NoOps), Vec::<usize>::new());
}

#[test]
fn rows_without_groups_are_the_tab_files() {
    let mut state = state();
    assert_eq!(state.rows(), [Row::File(CODE), Row::File(BINARY)]);
    state.tab = Tab::NoOps;
    assert_eq!(state.rows(), [Row::File(CODE), Row::File(FORMATTING)]);
}

#[test]
fn rows_with_groups_show_headings_for_non_empty_groups() {
    let mut state = state();
    state.groups = Some(vec![
        group("Logo", &["logo.png"]),
        group("Tests", &["src/a_test.go"]),
        group("Code", &["src/a.rs", "src/fmt.rs", "ghost.rs"]),
    ]);
    assert_eq!(
        state.rows(),
        [
            Row::GroupHeading(0),
            Row::File(BINARY),
            Row::GroupHeading(2),
            Row::File(CODE),
        ]
    );
}

#[test]
fn noops_tab_ignores_groups() {
    let mut state = state();
    state.groups = Some(vec![group("All", &["src/a.rs"])]);
    state.tab = Tab::NoOps;
    assert_eq!(state.rows(), [Row::File(CODE), Row::File(FORMATTING)]);
}

#[test]
fn missing_group_has_no_files() {
    let mut state = state();
    state.groups = Some(Vec::new());
    assert_eq!(state.group_files_in_tab(0), Vec::<usize>::new());
    state.groups = None;
    assert_eq!(state.group_files_in_tab(0), Vec::<usize>::new());
}

#[test]
fn grouping_input_is_the_real_hunks_of_category_files() {
    let state = state();
    assert_eq!(
        state.real_hunks_for_grouping(),
        vec![
            ("src/a.rs".to_string(), "@@ -1 +1 @@\n-a\n+b".to_string()),
            ("src/a_test.go".to_string(), "@@ -1 +1 @@\n+t".to_string()),
            (
                "integration-test/x.go".to_string(),
                "@@ -1 +1 @@\n+f".to_string()
            ),
            (
                "blackbox_tests/y.sh".to_string(),
                "@@ -1 +1 @@\n+y".to_string()
            ),
            ("logo.png".to_string(), String::new()),
        ]
    );
}

#[test]
fn checking_progress_counts_finished_hunks() {
    let mut state = state();
    assert_eq!(state.checking_progress(), (5, 6));
    state.verdicts[FUNCTIONAL][0] = Verdict::Real;
    assert_eq!(state.checking_progress(), (6, 6));
}

#[test]
fn collapsing_a_group_hides_its_files() {
    let mut state = state();
    state.groups = Some(vec![
        group("Code", &["src/a.rs"]),
        group("Logo", &["logo.png"]),
    ]);
    state.toggle_collapsed();
    assert_eq!(
        state.rows(),
        [
            Row::GroupHeading(0),
            Row::GroupHeading(1),
            Row::File(BINARY)
        ]
    );
    assert_eq!(state.group_files_in_tab(0), [CODE], "still in the group");
    assert_eq!(state.selected_files(), [CODE]);
    state.toggle_collapsed();
    assert_eq!(state.rows().len(), 4);
}

#[test]
fn collapsing_does_nothing_on_a_file() {
    let mut state = state();
    state.toggle_collapsed();
    assert_eq!(state.collapsed, HashSet::new());
    state.selected = 99;
    state.toggle_collapsed();
    assert_eq!(state.collapsed, HashSet::new());
}

#[test]
fn verdict_is_none_out_of_range() {
    let state = state();
    assert_eq!(state.verdict(CODE, 1), Some(&Verdict::NoOp));
    assert_eq!(state.verdict(CODE, 9), None);
    assert_eq!(state.verdict(99, 0), None);
}

#[test]
fn next_unreviewed_file_wraps_around() {
    let mut state = state();
    assert_eq!(state.next_unreviewed_file(), Some(BINARY));
    state.selected = 1;
    state.toggle_selected();
    assert_eq!(state.next_unreviewed_file(), Some(CODE));
    state.selected = 0;
    state.toggle_selected();
    assert_eq!(state.next_unreviewed_file(), None);
    state.tab = Tab::Unit;
    assert_eq!(
        state.next_unreviewed_file(),
        Some(UNIT),
        "the selected file itself"
    );
    state.tab = Tab::Functional;
    state.selected = 9;
    assert_eq!(
        state.next_unreviewed_file(),
        Some(FUNCTIONAL),
        "even with no selection"
    );
    let empty = state_with(|pr| pr.files.clear());
    assert_eq!(empty.next_unreviewed_file(), None);
}

#[test]
fn next_unreviewed_file_skips_headings_and_sees_collapsed_groups() {
    let mut state = state();
    state.groups = Some(vec![
        group("Code", &["src/a.rs"]),
        group("Logo", &["logo.png"]),
    ]);
    assert_eq!(state.next_unreviewed_file(), Some(CODE));
    state.collapsed.insert(1);
    state.selected = 1;
    state.toggle_selected();
    assert_eq!(
        state.next_unreviewed_file(),
        Some(BINARY),
        "inside the collapsed group"
    );
    assert_eq!(state.reveal(BINARY), Some(3));
    assert_eq!(state.collapsed, HashSet::new());
}

#[test]
fn reveal_finds_visible_files_and_misses_hidden_ones() {
    let mut state = state();
    assert_eq!(state.reveal(BINARY), Some(1));
    assert_eq!(state.reveal(UNIT), None, "not in this tab");
}
