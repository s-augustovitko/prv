use super::*;
use crate::review::Row;
use crate::review::test_helpers::state;
use crate::test_support::group;

#[test]
fn missing_group_has_no_files() {
    let mut state = state();
    state.show_groups(Tab::Changes, vec![]);
    assert_eq!(state.group_files_in_tab(0), Vec::<usize>::new());
    state.shown_groups.remove(&Tab::Changes);
    assert_eq!(state.group_files_in_tab(0), Vec::<usize>::new());
}

#[test]
fn groups_show_only_in_their_tab() {
    let mut state = state();
    let groups = vec![group("T", &["src/a_test.go"])];
    state.show_groups(Tab::Unit, groups.clone());
    for tab in Tab::ALL {
        state.tab = tab;
        let want = (tab == Tab::Unit).then_some(groups.as_slice());
        assert_eq!(state.groups(), want, "{tab:?}");
    }
}

#[test]
fn collapsing_a_group_leaves_other_tabs_expanded() {
    let mut state = state();
    state.show_groups(Tab::Changes, vec![group("Code", &["src/a.rs"])]);
    state.show_groups(Tab::Unit, vec![group("Tests", &["src/a_test.go"])]);
    state.toggle_collapsed();
    assert_eq!(state.rows(), [Row::GroupHeading(0)]);
    state.tab = Tab::Unit;
    assert!(state.rows().len() > 1, "{:?}", state.rows());
}

#[test]
fn category_paths_include_files_with_only_noops() {
    assert_eq!(
        state().category_paths(Tab::Changes),
        ["src/a.rs", "logo.png", "src/fmt.rs"]
    );
}

#[test]
fn grouping_input_is_the_real_hunks_of_the_files_of_a_tab() {
    let state = state();
    for (tab, want) in [
        (
            Tab::Changes,
            vec![("src/a.rs", "@@ -1 +1 @@\n-a\n+b"), ("logo.png", "")],
        ),
        (Tab::Unit, vec![("src/a_test.go", "@@ -1 +1 @@\n+t")]),
        (
            Tab::Functional,
            vec![("integration-test/x.go", "@@ -1 +1 @@\n+f")],
        ),
        (
            Tab::Blackbox,
            vec![("blackbox_tests/y.sh", "@@ -1 +1 @@\n+y")],
        ),
    ] {
        let sent = state.real_hunks_for_grouping(tab);
        let sent: Vec<(&str, &str)> = sent
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        assert_eq!(sent, want, "{tab:?}");
    }
}
