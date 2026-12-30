use std::collections::HashSet;

use super::*;

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::app::Focus;
use crate::app::REFRESHING;
use crate::app::screen::Effect;
use crate::app::test_helpers::{
    app, check, loaded, open, press, press_with, review, review_mut, sample_pr,
};
use crate::diff::FileContent;
use crate::github::source::PrArg;
use crate::review::{Row, Tab};
use crate::test_support::{TempDir, file, file_with_hunks, group, hunk, pr_ref, pull_request};

#[test]
fn selection_follows_the_file_when_rows_change() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(review(&app).rows()[review(&app).selected], Row::File(1));
    check(&mut app, &jobs[0], Ok(1.0));
    check(&mut app, &jobs[1], Ok(1.0));
    assert_eq!(review(&app).rows()[review(&app).selected], Row::File(1));
}

#[test]
fn selection_moves_to_the_nearest_row_when_its_file_leaves() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    review_mut(&mut app).diff_scroll.line = 3;
    check(&mut app, &jobs[2], Ok(1.0));
    let state = review(&app);
    assert_eq!(state.selected, 3);
    assert_eq!(state.rows()[3], Row::File(2));
    assert_eq!(state.diff_scroll.line, 0);
}

#[test]
fn file_list_movement_is_clamped_and_resets_the_diff_scroll() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).diff_scroll.line = 2;
    press(&mut app, KeyCode::Up);
    assert_eq!(review(&app).diff_scroll.line, 2, "no move, no reset");
    press(&mut app, KeyCode::PageDown);
    assert_eq!(
        (review(&app).selected, review(&app).diff_scroll.line),
        (4, 0)
    );
    press(&mut app, KeyCode::PageUp);
    assert_eq!(review(&app).selected, 0);
    press(&mut app, KeyCode::End);
    assert_eq!(review(&app).selected, 4);
    press(&mut app, KeyCode::Home);
    assert_eq!(review(&app).selected, 0);
}

#[test]
fn diff_movement_scrolls_within_the_diff() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(review(&app).diff_scroll.line, 1);
    press(&mut app, KeyCode::End);
    let last = review(&app).diff_panes()[0].lines.len() - 1;
    assert_eq!(review(&app).diff_scroll.line, last);
    press(&mut app, KeyCode::Down);
    assert_eq!(review(&app).diff_scroll.line, last);
    press(&mut app, KeyCode::Char('k'));
    assert_eq!(review(&app).diff_scroll.line, last - 1);
    press(&mut app, KeyCode::Home);
    assert_eq!(review(&app).diff_scroll.line, 0);
    assert_eq!(review(&app).selected, 0);
}

#[test]
fn moved_clamps_to_the_list() {
    let cases = [
        ("before the start", 0, Move::By(-1), 3, 0),
        ("past the end", 1, Move::By(5), 3, 2),
        ("start", 1, Move::Start, 3, 0),
        ("end", 0, Move::End, 3, 2),
        ("step in an empty list", 0, Move::By(1), 0, 0),
        ("end of an empty list", 0, Move::End, 0, 0),
    ];
    for (name, current, step, len, want) in cases {
        assert_eq!(moved(current, step, len), want, "{name}");
    }
}

#[test]
fn next_tab_wraps_both_ways() {
    let cases = [
        ("previous from the first", Tab::Changes, -1, Tab::NoOps),
        ("next from the last", Tab::NoOps, 1, Tab::Changes),
        ("next in the middle", Tab::Unit, 1, Tab::Functional),
    ];
    for (name, tab, step, want) in cases {
        assert_eq!(next_tab(tab, step), want, "{name}");
    }
}

#[test]
fn refresh_resets_the_scroll_when_the_selected_file_is_gone() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    review_mut(&mut app).diff_scroll.line = 1;
    let mut refreshed = sample_pr();
    refreshed.files.remove(1);
    app.handle_message(loaded(&app, Ok(refreshed)));
    assert_eq!(review(&app).selected, 3);
    assert_eq!(review(&app).diff_scroll.line, 0);
}

#[test]
fn refresh_keeps_the_list_scroll() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let many = || {
        let files = (0..20)
            .map(|index| file(&format!("f{index:02}.png"), FileContent::Binary))
            .collect();
        pull_request(files)
    };
    app.handle_message(loaded(&app, Ok(many())));
    app.resize(60, 14);
    for _ in 0..10 {
        press(&mut app, KeyCode::Down);
    }
    for _ in 0..5 {
        press(&mut app, KeyCode::Up);
    }
    assert_eq!((review(&app).selected, review(&app).list_offset), (5, 3));
    app.handle_message(loaded(&app, Ok(many())));
    assert_eq!(
        (review(&app).selected, review(&app).list_offset),
        (5, 3),
        "the list does not jump"
    );
}

#[test]
fn r_refreshes_the_pr_and_keeps_the_view() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('1'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Down);
    review_mut(&mut app).search = "d".to_string();
    assert_eq!(
        press(&mut app, KeyCode::Char('r')),
        [Effect::OpenPr {
            arg: PrArg::Url(pr_ref()),
            request: app.pr_request
        }]
    );
    assert_eq!(app.status, REFRESHING);
    let mut refreshed = sample_pr();
    refreshed.files.insert(
        0,
        file_with_hunks("src/new.rs", vec![hunk("@@ -1 +1 @@", &["+n"])]),
    );
    app.handle_message(loaded(&app, Ok(refreshed)));
    let state = review(&app);
    assert_eq!(app.status, "");
    assert_eq!(app.focus, Focus::Diff);
    assert_eq!(
        state.rows()[state.selected],
        Row::File(2),
        "src/b.rs moved down"
    );
    assert_eq!(state.diff_scroll.line, 1);
    assert_eq!(state.search, "d");
}

#[test]
fn tab_keys_switch_tabs_and_wrap() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Tab);
    assert_eq!(review(&app).tab, Tab::Unit);
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::BackTab);
    assert_eq!(review(&app).tab, Tab::NoOps);
    press_with(&mut app, KeyCode::Tab, KeyModifiers::SHIFT);
    assert_eq!(review(&app).tab, Tab::Blackbox);
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(review(&app).tab, Tab::Functional);
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(review(&app).tab, Tab::Changes);
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(review(&app).tab, Tab::NoOps);
}

#[test]
fn switching_tabs_resets_the_view() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    let state = review_mut(&mut app);
    state.selected = 1;
    state.diff_scroll.line = 2;
    state.diff_scroll.column = 8;
    press(&mut app, KeyCode::Tab);
    let state = review(&app);
    assert_eq!(
        (
            state.selected,
            state.diff_scroll.line,
            state.diff_scroll.column
        ),
        (0, 0, 0)
    );
}

#[test]
fn refresh_keeps_the_selected_folder_and_collapsed_folders() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let src = Row::Folder {
        group: None,
        path: "src".to_string(),
    };
    assert_eq!(review(&app).rows(), [Row::Root, src.clone(), Row::File(2)]);
    let mut refreshed = sample_pr();
    refreshed.files.insert(
        0,
        file_with_hunks("docs/new.md", vec![hunk("@@ -1 +1 @@", &["+n"])]),
    );
    app.handle_message(loaded(&app, Ok(refreshed)));
    let state = review(&app);
    assert_eq!(state.rows()[state.selected], src);
    assert!(state.collapsed.contains(&src));
}

#[test]
fn refresh_with_other_groups_keeps_only_folders_collapsed_outside_groups() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    let src = Row::Folder {
        group: None,
        path: "src".to_string(),
    };
    let state = review_mut(&mut app);
    state.show_groups(Tab::Changes, vec![group("Old", &["src/a.rs"])]);
    state.collapsed = HashSet::from([src.clone()]);
    *state.collapsed_rows_mut() = HashSet::from([
        Row::GroupHeading(0),
        Row::Folder {
            group: Some(0),
            path: "src".to_string(),
        },
    ]);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    let state = review(&app);
    assert_eq!(state.groups(), None, "never saved");
    assert_eq!(state.collapsed, HashSet::from([src]));
}
