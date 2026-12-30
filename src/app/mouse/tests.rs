use ratatui::crossterm::event::KeyCode;

use std::time::{Duration, Instant};

use crate::app::screen::Effect;
use crate::app::test_helpers::{
    app, check, clickable, grouped, groups_reply, loaded, local_changes, open, open_partly_staged,
    picker, picker_mut, picking, press, review, review_mut, tab_column,
};
use crate::app::{App, Focus};
use crate::github::source::PrArg;
use crate::local::actions::GitAction;
use crate::review::MarkKind;
use crate::review::Tab;
use crate::test_support::{TempDir, pr_ref, summary};

fn click(app: &mut App, column: u16, row: u16) -> Vec<Effect> {
    app.handle_click(column, row, Instant::now())
}

/// Clicks the `src/a.rs` row twice, `gap` apart.
fn click_a_rs_twice(app: &mut App, gap: Duration) -> Vec<Effect> {
    let start = Instant::now();
    app.handle_click(5, 5, start);
    app.handle_click(5, 5, start + gap)
}

#[test]
fn clicking_a_tab_switches_to_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    let column = tab_column(&app, 1);
    assert_eq!(click(&mut app, column, 1), Vec::new());
    assert_eq!(review(&app).tab, Tab::Unit);
    let column = tab_column(&app, 4);
    click(&mut app, column, 1);
    assert_eq!(review(&app).tab, Tab::NoOps);
}

#[test]
fn clicking_a_row_focuses_the_list_and_selects_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    app.focus = Focus::Diff;
    review_mut(&mut app).diff_scroll.line = 4;
    click(&mut app, 5, 5);
    assert_eq!(app.focus, Focus::Files);
    assert_eq!(review(&app).selected, 2);
    assert_eq!(review(&app).diff_scroll.line, 0);
}

#[test]
fn clicking_scrolled_rows_accounts_for_the_offset() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    review_mut(&mut app).list_offset = 1;
    click(&mut app, 5, 3);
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
    click(&mut app, 0, 2);
    assert_eq!((app.focus, review(&app).selected), (Focus::Files, 1));
    app.focus = Focus::Diff;
    click(&mut app, 5, 10);
    assert_eq!((app.focus, review(&app).selected), (Focus::Files, 1));
}

#[test]
fn clicking_the_diff_focuses_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    click(&mut app, 30, 5);
    assert_eq!(app.focus, Focus::Diff);
    click(&mut app, 70, 20);
    assert_eq!(app.focus, Focus::Diff, "clicks elsewhere change nothing");
}

#[test]
fn clicks_clear_the_status_and_are_ignored_under_help_or_outside_a_review() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.status = "old".to_string();
    assert_eq!(click(&mut app, 0, 0), Vec::new());
    assert_eq!(app.status, "");
    open(&mut app);
    clickable(&mut app);
    app.help_open = true;
    click(&mut app, 7, 1);
    assert_eq!(review(&app).tab, Tab::Changes);
}

#[test]
fn clicks_and_wheel_do_nothing_under_the_commit_popup() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    app.commit_message = Some(String::new());
    app.status = "kept".to_string();
    let column = tab_column(&app, 1);
    assert_eq!(click(&mut app, column, 1), Vec::new());
    app.handle_wheel(5, 5, 1);
    assert_eq!(review(&app).tab, Tab::Changes);
    assert_eq!(review(&app).selected, 0);
    assert_eq!(app.status, "kept");
}

#[test]
fn clicks_and_wheel_do_nothing_under_the_approve_confirm() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    app.approve_prompt = Some(pr_ref());
    app.status = "kept".to_string();
    let column = tab_column(&app, 1);
    assert_eq!(click(&mut app, column, 1), Vec::new());
    app.handle_wheel(5, 5, 1);
    assert_eq!(review(&app).tab, Tab::Changes);
    assert_eq!(review(&app).selected, 0);
    assert_eq!(app.status, "kept");
}

#[test]
fn clicking_a_picker_row_opens_that_pr() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    app.resize(60, 14);
    assert_eq!(click(&mut app, 5, 1), Vec::new(), "above the rows");
    assert_eq!(click(&mut app, 5, 6), Vec::new(), "below the last PR");
    picker_mut(&mut app).list_offset = 1;
    assert_eq!(
        click(&mut app, 5, 2),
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
    review_mut(&mut app).selected = 2;
    app.handle_wheel(5, 5, 1);
    assert_eq!(review(&app).selected, 3);
    app.handle_wheel(30, 5, 1);
    assert_eq!(
        review(&app).diff_scroll.line,
        review(&app).diff_panes()[0].lines.len() - 1
    );
    app.handle_wheel(70, 20, 1);
    assert_eq!(review(&app).selected, 3, "outside both panels");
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
    click(&mut app, 5, 3);
    assert_eq!(review(&app).rows().len(), rows - 2, "its folder and file");
    click(&mut app, 5, 3);
    assert_eq!(review(&app).rows().len(), rows);
}

#[test]
fn double_clicking_a_local_file_stages_it_like_space() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    clickable(&mut app);
    let effects = click_a_rs_twice(&mut app, Duration::from_millis(400));
    assert_eq!(
        effects,
        [Effect::Git {
            root: "/repo".to_string(),
            action: GitAction::Stage(vec!["src/a.rs".to_string()]),
        }]
    );
}

#[test]
fn a_reload_between_two_clicks_does_not_toggle() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    clickable(&mut app);
    let start = Instant::now();
    app.handle_click(5, 5, start);
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    let effects = app.handle_click(5, 5, start + Duration::from_millis(100));
    assert_eq!(effects, Vec::new());
}

#[test]
fn double_clicking_a_pr_file_marks_it_reviewed() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    assert_eq!(click_a_rs_twice(&mut app, Duration::ZERO), Vec::new());
    assert_eq!(review(&app).selected, 2);
    assert!(review(&app).is_reviewed(0, MarkKind::Real));
}

#[test]
fn a_third_click_does_not_toggle_the_file_back() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    let start = Instant::now();
    for gap in [0, 100, 200] {
        app.handle_click(5, 5, start + Duration::from_millis(gap));
    }
    assert!(review(&app).is_reviewed(0, MarkKind::Real));
}

#[test]
fn clicks_further_apart_than_400_ms_only_select() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    click_a_rs_twice(&mut app, Duration::from_millis(401));
    assert_eq!(review(&app).selected, 2);
    assert!(!review(&app).is_reviewed(0, MarkKind::Real));
}

#[test]
fn quick_clicks_on_two_rows_only_select() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    let start = Instant::now();
    app.handle_click(5, 6, start);
    app.handle_click(5, 5, start);
    assert_eq!(review(&app).selected, 2);
    assert!(!review(&app).is_reviewed(0, MarkKind::Real));
    assert!(!review(&app).is_reviewed(1, MarkKind::Real));
}

#[test]
fn double_clicking_a_folder_folds_it_and_unfolds_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    review_mut(&mut app).selected = 1;
    let rows = review(&app).rows().len();
    let start = Instant::now();
    app.handle_click(5, 4, start);
    assert_eq!(review(&app).rows().len(), rows - 2, "the src folder folds");
    app.handle_click(5, 4, start);
    assert_eq!(review(&app).rows().len(), rows);
    assert!(!review(&app).is_reviewed(0, MarkKind::Real));
}

#[test]
fn clicking_the_selected_root_folds_every_file() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    click(&mut app, 5, 3);
    assert_eq!(review(&app).rows().len(), 1);
    click(&mut app, 5, 3);
    assert_eq!(review(&app).rows().len(), 5);
}

#[test]
fn a_double_click_under_a_popup_does_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    clickable(&mut app);
    review_mut(&mut app).selected = 1;
    app.help_open = true;
    click_a_rs_twice(&mut app, Duration::ZERO);
    assert!(!review(&app).is_reviewed(0, MarkKind::Real));
}

#[test]
fn a_list_change_between_two_clicks_does_not_toggle_the_neighbor() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    clickable(&mut app);
    let start = Instant::now();
    app.handle_click(5, 4, start);
    // The check calls both hunks of src/a.rs no-ops, so it leaves the tab and src/b.rs moves up.
    for job in jobs.iter().filter(|job| job.path == "src/a.rs") {
        check(&mut app, job, Ok(1.0));
    }
    app.handle_click(5, 4, start);
    assert_eq!(review(&app).selected, 1);
    assert!(!review(&app).is_reviewed(0, MarkKind::Real));
    assert!(!review(&app).is_reviewed(1, MarkKind::Real));
}

#[test]
fn clicks_and_the_wheel_reach_the_box_under_the_mouse() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_partly_staged(&mut app);
    clickable(&mut app);
    click(&mut app, 40, 10);
    assert_eq!(app.focus, Focus::StagedDiff);
    click(&mut app, 40, 4);
    assert_eq!(app.focus, Focus::Diff);
    app.handle_wheel(40, 10, 1);
    let state = review(&app);
    assert_eq!((state.diff_scroll.line, state.staged_scroll.line), (0, 3));
    assert_eq!(app.focus, Focus::Diff, "the wheel never moves focus");
    app.handle_wheel(40, 4, 1);
    let state = review(&app);
    assert_eq!((state.diff_scroll.line, state.staged_scroll.line), (3, 3));
}
