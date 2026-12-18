use crate::category::TestFolders;
use crate::review::test_helpers::{BINARY, BLACKBOX, CODE, FORMATTING, FUNCTIONAL, UNIT, state};
use crate::review::{MarkKind, ReviewState, Tab};
use crate::store::Marks;
use crate::test_support::{file_with_hunks, hunk, pull_request};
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
        assert_eq!(MarkKind::for_tab(*tab), MarkKind::Real, "{tab:?}");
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
    for (tab, want) in [
        (Tab::Changes, vec![CODE, BINARY]),
        (Tab::Unit, vec![UNIT]),
        (Tab::Functional, vec![FUNCTIONAL]),
        (Tab::Blackbox, vec![BLACKBOX]),
        (Tab::NoOps, vec![CODE, FORMATTING]),
    ] {
        assert_eq!(state.files_in_tab(tab), want, "{tab:?}");
    }
}

#[test]
fn hunks_are_split_between_real_and_noop() {
    let state = state();
    for (file, tab, want) in [
        (CODE, Tab::Changes, vec![0]),
        (CODE, Tab::NoOps, vec![1]),
        (BINARY, Tab::Changes, Vec::new()),
    ] {
        assert_eq!(state.hunks_in_tab(file, tab), want, "file {file}, {tab:?}");
    }
}

#[test]
fn hunks_without_a_verdict_count_as_real() {
    let mut state = state();
    state.verdicts.clear();
    assert_eq!(state.hunks_in_tab(CODE, Tab::Changes), [0, 1]);
    assert_eq!(state.hunks_in_tab(CODE, Tab::NoOps), Vec::<usize>::new());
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
fn verdict_is_none_out_of_range() {
    let state = state();
    for (file, hunk, want) in [
        (CODE, 1, Some(Verdict::NoOp)),
        (CODE, 9, None),
        (99, 0, None),
    ] {
        assert_eq!(
            state.verdict(file, hunk).cloned(),
            want,
            "file {file}, hunk {hunk}"
        );
    }
}

#[test]
fn files_go_to_the_tab_of_the_configured_test_folders() {
    let pr = pull_request(vec![
        file_with_hunks("web/e2e/login.ts", vec![hunk("@@ -1 +1 @@", &["+a"])]),
        file_with_hunks("integration-test/x.go", vec![hunk("@@ -1 +1 @@", &["+b"])]),
    ]);
    let test_folders = TestFolders {
        functional: vec!["e2e".to_string()],
        functional_top_level_guess: false,
        ..TestFolders::default()
    };
    let verdicts = vec![vec![Verdict::Real], vec![Verdict::Real]];
    let state = ReviewState::new(pr, verdicts, Marks::new(), &test_folders);
    assert_eq!(state.files_in_tab(Tab::Functional), [0]);
    assert_eq!(state.files_in_tab(Tab::Changes), [1]);
}
