use std::collections::HashSet;

use super::*;
use crate::review::test_helpers::{BINARY, CODE, FORMATTING, FUNCTIONAL, UNIT, state, state_with};
use crate::test_support::{file_with_hunks, group, hunk};
use crate::verdict::Verdict;

fn folder(group: Option<usize>, path: &str) -> Row {
    Row::Folder {
        group,
        path: path.to_string(),
    }
}

/// `(depth, name)` of each row of a tree of `paths`, file `i` being `paths[i]`.
fn drawn(paths: &[&str], collapsed: Option<&HashSet<Row>>) -> Vec<(usize, String)> {
    let files: Vec<(usize, &str)> = paths.iter().copied().enumerate().collect();
    file_tree(&files, None, 0, collapsed)
        .into_iter()
        .map(|tree_row| (tree_row.depth, tree_row.name))
        .collect()
}

fn names(rows: &[(usize, &str)]) -> Vec<(usize, String)> {
    rows.iter()
        .map(|&(depth, name)| (depth, name.to_string()))
        .collect()
}

#[test]
fn tree_puts_folders_first_and_sorts_by_name() {
    let paths = ["src/b.rs", "z.md", "src/a.rs", "a.md", "src/app/x.rs"];
    assert_eq!(
        drawn(&paths, None),
        names(&[
            (0, "src"),
            (1, "app"),
            (2, "x.rs"),
            (1, "a.rs"),
            (1, "b.rs"),
            (0, "a.md"),
            (0, "z.md"),
        ])
    );
}

#[test]
fn folders_with_only_one_folder_inside_share_a_row() {
    let paths = ["a/b/c/x.rs", "a/b/c/y.rs", "a/d.rs"];
    assert_eq!(
        drawn(&paths, None),
        names(&[(0, "a"), (1, "b/c"), (2, "x.rs"), (2, "y.rs"), (1, "d.rs")])
    );
    assert_eq!(
        drawn(&["deep/down/here/x.rs"], None),
        names(&[(0, "deep/down/here"), (1, "x.rs")])
    );
}

#[test]
fn folder_rows_know_their_full_path_and_group() {
    let files = [(0, "a/b/c/x.rs"), (1, "a/d.rs")];
    let rows: Vec<Row> = file_tree(&files, Some(3), 1, None)
        .into_iter()
        .map(|tree_row| tree_row.row)
        .collect();
    assert_eq!(
        rows,
        [
            folder(Some(3), "a"),
            folder(Some(3), "a/b/c"),
            Row::File(0),
            Row::File(1)
        ]
    );
}

#[test]
fn collapsed_folders_hide_what_is_inside() {
    let paths = ["a/b/x.rs", "a/y.rs", "z.rs"];
    let collapsed = HashSet::from([folder(None, "a/b")]);
    assert_eq!(
        drawn(&paths, Some(&collapsed)),
        names(&[(0, "a"), (1, "b"), (1, "y.rs"), (0, "z.rs")])
    );
    let collapsed = HashSet::from([folder(None, "a")]);
    assert_eq!(
        drawn(&paths, Some(&collapsed)),
        names(&[(0, "a"), (0, "z.rs")])
    );
}

#[test]
fn empty_tree_has_no_rows() {
    assert_eq!(drawn(&[], None), Vec::new());
}

#[test]
fn only_subfolder_needs_every_entry_in_the_same_folder() {
    for (entries, want) in [
        (vec![(0, "a/x"), (1, "a/y")], Some("a")),
        (vec![(0, "a/x"), (1, "b/y")], None),
        (vec![(0, "a/x"), (1, "y")], None),
        (Vec::new(), None),
    ] {
        assert_eq!(only_subfolder(&entries), want, "{entries:?}");
    }
}

#[test]
fn is_inside_matches_whole_folder_names() {
    for (path, folder, want) in [
        ("src/a.rs", "src", true),
        ("src/app/a.rs", "src", true),
        ("srcs/a.rs", "src", false),
        ("src", "src", false),
    ] {
        assert_eq!(is_inside(path, folder), want, "{path:?} in {folder:?}");
    }
}

#[test]
fn rows_without_groups_are_a_tree_of_the_tab_files() {
    let mut state = state();
    assert_eq!(
        state.rows(),
        [
            Row::Root,
            folder(None, "src"),
            Row::File(CODE),
            Row::File(BINARY)
        ]
    );
    state.tab = Tab::NoOps;
    assert_eq!(
        state.rows(),
        [
            Row::Root,
            folder(None, "src"),
            Row::File(CODE),
            Row::File(FORMATTING)
        ]
    );
}

#[test]
fn the_root_row_holds_the_whole_tree_of_the_tab() {
    let state = state();
    let tree_rows = state.tree_rows();
    let shown: Vec<(usize, &str)> = tree_rows
        .iter()
        .map(|tree_row| (tree_row.depth, tree_row.name.as_str()))
        .collect();
    assert_eq!(shown, [(0, "/"), (1, "src"), (2, "a.rs"), (1, "logo.png")]);
    assert_eq!(state.row_files(&Row::Root), [CODE, BINARY]);
}

#[test]
fn collapsing_the_root_row_hides_every_file_and_reveal_expands_it() {
    let mut state = state();
    state.toggle_collapsed();
    assert_eq!(state.collapsed, HashSet::from([Row::Root]));
    assert_eq!(state.rows(), [Row::Root]);
    assert_eq!(
        state.selected_files(),
        [CODE, BINARY],
        "still shown in the diff"
    );
    assert_eq!(state.reveal(BINARY), Some(3));
    assert_eq!(state.collapsed, HashSet::new());
}

#[test]
fn a_tab_without_files_has_no_root_row() {
    let mut state = state_with(|pr| pr.files.clear());
    assert_eq!(state.rows(), Vec::new());
    state.tab = Tab::NoOps;
    assert_eq!(state.rows(), Vec::new());
}

#[test]
fn rows_with_groups_show_headings_and_a_tree_for_non_empty_groups() {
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
            folder(Some(2), "src"),
            Row::File(CODE),
        ]
    );
    let tree_rows = state.tree_rows();
    let shown: Vec<(usize, &str)> = tree_rows
        .iter()
        .map(|tree_row| (tree_row.depth, tree_row.name.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (0, "Logo"),
            (1, "logo.png"),
            (0, "Code"),
            (1, "src"),
            (2, "a.rs")
        ]
    );
}

#[test]
fn noops_tab_ignores_groups() {
    let mut state = state();
    state.groups = Some(vec![group("All", &["src/a.rs"])]);
    state.tab = Tab::NoOps;
    assert_eq!(
        state.rows(),
        [
            Row::Root,
            folder(None, "src"),
            Row::File(CODE),
            Row::File(FORMATTING)
        ]
    );
}

#[test]
fn row_files_are_the_files_under_a_row() {
    let mut state = state_with(|pr| {
        pr.files.push(file_with_hunks(
            "src/app/z.rs",
            vec![hunk("@@ -1 +1 @@", &["+z"])],
        ));
    });
    let nested = 6;
    assert_eq!(state.row_files(&Row::File(BINARY)), [BINARY]);
    assert_eq!(state.row_files(&folder(None, "src")), [CODE, nested]);
    assert_eq!(state.row_files(&folder(None, "src/app")), [nested]);
    assert_eq!(
        state.row_files(&folder(None, "nowhere")),
        Vec::<usize>::new()
    );
    state.groups = Some(vec![
        group("Code", &["logo.png", "src/a.rs"]),
        group("Rest", &["src/app/z.rs"]),
    ]);
    assert_eq!(state.row_files(&Row::GroupHeading(0)), [BINARY, CODE]);
    assert_eq!(state.row_files(&folder(Some(0), "src")), [CODE]);
    assert_eq!(state.row_files(&folder(Some(1), "src")), [nested]);
}

#[test]
fn in_list_order_puts_files_in_folders_first_then_by_name() {
    let state = state_with(|pr| {
        pr.files.push(file_with_hunks(
            "src/app/z.rs",
            vec![hunk("@@ -1 +1 @@", &["+z"])],
        ));
    });
    let nested = 6;
    assert_eq!(
        state.in_list_order(&[BINARY, CODE, nested]),
        [nested, CODE, BINARY]
    );
    assert_eq!(state.in_list_order(&[]), Vec::<usize>::new());
}

#[test]
fn selected_files_are_in_list_order() {
    let mut state = state();
    state.groups = Some(vec![group("Code", &["logo.png", "src/a.rs"])]);
    assert_eq!(state.selected_files(), [CODE, BINARY]);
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
    assert_eq!(state.rows().len(), 5);
}

#[test]
fn collapsing_a_folder_hides_its_files_and_expanding_shows_them() {
    let mut state = state();
    state.selected = 1;
    state.toggle_collapsed();
    assert_eq!(state.collapsed, HashSet::from([folder(None, "src")]));
    assert_eq!(
        state.rows(),
        [Row::Root, folder(None, "src"), Row::File(BINARY)]
    );
    assert_eq!(state.selected_files(), [CODE], "still shown in the diff");
    state.toggle_collapsed();
    assert_eq!(state.rows().len(), 4);
}

#[test]
fn collapsing_does_nothing_on_a_file() {
    let mut state = state();
    state.selected = 2;
    state.toggle_collapsed();
    assert_eq!(state.collapsed, HashSet::new());
    state.selected = 99;
    state.toggle_collapsed();
    assert_eq!(state.collapsed, HashSet::new());
}

#[test]
fn next_unreviewed_file_wraps_around() {
    let mut state = state();
    assert_eq!(state.next_unreviewed_file(), Some(CODE));
    state.selected = 2;
    assert_eq!(state.next_unreviewed_file(), Some(BINARY));
    state.selected = 3;
    state.toggle_selected();
    assert_eq!(state.next_unreviewed_file(), Some(CODE));
    state.selected = 2;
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
    state.collapsed.insert(Row::GroupHeading(1));
    state.selected = 2;
    state.toggle_selected();
    assert_eq!(
        state.next_unreviewed_file(),
        Some(BINARY),
        "inside the collapsed group"
    );
    assert_eq!(state.reveal(BINARY), Some(4));
    assert_eq!(state.collapsed, HashSet::new());
}

#[test]
fn reveal_expands_the_folders_hiding_a_file_and_no_others() {
    let mut state = state_with(|pr| {
        pr.files.push(file_with_hunks(
            "lib/z.rs",
            vec![hunk("@@ -1 +1 @@", &["+z"])],
        ));
    });
    state.collapsed = HashSet::from([folder(None, "src"), folder(None, "lib")]);
    assert_eq!(state.reveal(CODE), Some(3));
    assert_eq!(state.collapsed, HashSet::from([folder(None, "lib")]));
}

#[test]
fn reveal_finds_visible_files_and_misses_hidden_ones() {
    let mut state = state();
    assert_eq!(state.reveal(BINARY), Some(3));
    assert_eq!(state.reveal(UNIT), None, "not in this tab");
}

#[test]
fn a_collapsed_folder_stays_collapsed_when_it_merges_with_its_only_folder() {
    let mut state = state_with(|pr| {
        pr.files.push(file_with_hunks(
            "src/app/z.rs",
            vec![hunk("@@ -1 +1 @@", &["+z"])],
        ));
    });
    state.selected = 1;
    state.toggle_collapsed();
    assert_eq!(
        state.rows(),
        [Row::Root, folder(None, "src"), Row::File(BINARY)]
    );
    state.verdicts[CODE] = vec![Verdict::NoOp, Verdict::NoOp];
    let rows = state.tree_rows();
    assert_eq!(
        rows[1].row,
        folder(None, "src/app"),
        "src only holds app now"
    );
    assert!(rows[1].collapsed);
    assert_eq!(rows.len(), 3);
    state.toggle_collapsed();
    assert_eq!(state.collapsed, HashSet::new(), "expanding clears both");
    assert_eq!(state.rows().len(), 4);
}

#[test]
fn collapse_keys_are_every_folder_a_merged_row_stands_for() {
    let tree_row = |row: Row, name: &str| TreeRow {
        row,
        depth: 0,
        name: name.to_string(),
        collapsed: false,
    };
    assert_eq!(
        collapse_keys(&tree_row(folder(Some(1), "a/b/c"), "b/c")),
        [folder(Some(1), "a/b"), folder(Some(1), "a/b/c")]
    );
    assert_eq!(
        collapse_keys(&tree_row(folder(None, "src"), "src")),
        [folder(None, "src")]
    );
    assert_eq!(
        collapse_keys(&tree_row(Row::GroupHeading(2), "Code")),
        [Row::GroupHeading(2)]
    );
    assert_eq!(collapse_keys(&tree_row(Row::Root, "/")), [Row::Root]);
}

#[test]
fn only_the_root_and_folders_outside_groups_are_ungrouped_folders() {
    assert!(Row::Root.is_ungrouped_folder());
    assert!(folder(None, "src").is_ungrouped_folder());
    assert!(!folder(Some(0), "src").is_ungrouped_folder());
    assert!(!Row::GroupHeading(0).is_ungrouped_folder());
    assert!(!Row::File(0).is_ungrouped_folder());
}
