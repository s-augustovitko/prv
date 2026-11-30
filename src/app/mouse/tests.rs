use ratatui::crossterm::event::KeyCode;

use crate::app::test_helpers::{
    app, clickable, grouped, groups_reply, open, picker, picker_mut, picking, press, review,
    review_mut, tab_column,
};
use crate::app::{Effect, Focus};
use crate::github::PrArg;
use crate::review::Tab;
use crate::test_support::{TempDir, summary};

#[test]
fn clicking_a_tab_switches_to_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    assert_eq!(app.handle_click(tab_column(&app, 1), 1), Vec::new());
    assert_eq!(review(&app).tab, Tab::Unit);
    app.handle_click(tab_column(&app, 4), 1);
    assert_eq!(review(&app).tab, Tab::NoOps);
}

#[test]
fn clicking_a_row_focuses_the_list_and_selects_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    app.focus = Focus::Diff;
    review_mut(&mut app).diff_scroll = 4;
    app.handle_click(5, 5);
    assert_eq!(app.focus, Focus::Files);
    assert_eq!(review(&app).selected, 2);
    assert_eq!(review(&app).diff_scroll, 0);
}

#[test]
fn clicking_scrolled_rows_accounts_for_the_offset() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    review_mut(&mut app).list_offset = 1;
    app.handle_click(5, 3);
    assert_eq!(review(&app).selected, 1);
}

#[test]
fn clicking_the_list_border_or_below_the_rows_only_focuses() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    review_mut(&mut app).selected = 1;
    app.focus = Focus::Diff;
    app.handle_click(0, 2);
    assert_eq!((app.focus, review(&app).selected), (Focus::Files, 1));
    app.focus = Focus::Diff;
    app.handle_click(5, 10);
    assert_eq!((app.focus, review(&app).selected), (Focus::Files, 1));
}

#[test]
fn clicking_the_diff_focuses_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    app.handle_click(30, 5);
    assert_eq!(app.focus, Focus::Diff);
    app.handle_click(70, 20);
    assert_eq!(app.focus, Focus::Diff, "clicks elsewhere change nothing");
}

#[test]
fn clicks_clear_the_status_and_are_ignored_under_help_or_outside_a_review() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.status = "old".to_string();
    assert_eq!(app.handle_click(0, 0), Vec::new());
    assert_eq!(app.status, "");
    open(&mut app);
    clickable(&mut app);
    app.help_open = true;
    app.handle_click(7, 1);
    assert_eq!(review(&app).tab, Tab::Changes);
}

#[test]
fn clicking_a_picker_row_opens_that_pr() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    app.resize(60, 14);
    assert_eq!(app.handle_click(5, 1), Vec::new(), "above the rows");
    assert_eq!(app.handle_click(5, 6), Vec::new(), "below the last PR");
    picker_mut(&mut app).list_offset = 1;
    assert_eq!(
        app.handle_click(5, 2),
        [Effect::OpenPr {
            arg: PrArg::Url(summary(2).pr),
            request: app.pr_request
        }]
    );
}

#[test]
fn wheel_moves_the_picker_selection() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    app.handle_wheel(0, 0, 1);
    app.handle_wheel(0, 0, 1);
    assert_eq!(picker(&app).selected, 2);
    app.handle_wheel(0, 0, -1);
    assert_eq!(picker(&app).selected, 1);
}

#[test]
fn wheel_moves_the_list_or_scrolls_the_diff_under_the_mouse() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    review_mut(&mut app).selected = 1;
    app.handle_wheel(5, 5, 1);
    assert_eq!(review(&app).selected, 2);
    app.handle_wheel(30, 5, 1);
    assert_eq!(review(&app).diff_scroll, review(&app).diff_line_count() - 1);
    app.handle_wheel(70, 20, 1);
    assert_eq!(review(&app).selected, 2, "outside both panels");
    assert_eq!(app.focus, Focus::Files, "the wheel never moves focus");
}

#[test]
fn wheel_is_ignored_under_help_or_while_loading() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_wheel(0, 0, 1);
    open(&mut app);
    clickable(&mut app);
    app.help_open = true;
    app.handle_wheel(5, 5, 1);
    assert_eq!(review(&app).selected, 0);
}

#[test]
fn clicking_the_selected_group_collapses_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    clickable(&mut app);
    let rows = review(&app).rows().len();
    app.handle_click(5, 3);
    assert_eq!(review(&app).rows().len(), rows - 2, "its folder and file");
    app.handle_click(5, 3);
    assert_eq!(review(&app).rows().len(), rows);
}
