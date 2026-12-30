use super::*;
use crate::github::source::Source;
use std::collections::HashSet;
use std::sync::atomic::Ordering;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::app::Focus;
use crate::app::screen::{Effect, Loading, Screen};
use crate::app::test_helpers::{
    app, grouped, groups_reply, loaded, local_changes, open, open_partly_staged, press, press_with,
    review, review_mut, sample_pr,
};
use crate::github::source::PrArg;
use crate::review::Row;
use crate::review::diff_panes::Scroll;
use crate::test_support::{TempDir, pr_ref};
use crate::worker::WorkerMessage;

#[test]
fn q_and_ctrl_c_quit() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let cases = [
        (KeyCode::Char('q'), KeyModifiers::NONE),
        (KeyCode::Char('c'), KeyModifiers::CONTROL),
    ];
    for (code, modifiers) in cases {
        assert_eq!(
            press_with(&mut app, code, modifiers),
            [Effect::Quit],
            "key {code:?} with {modifiers:?}"
        );
    }
}

#[test]
fn key_releases_and_other_modifiers_are_ignored() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let mut release = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
    release.kind = KeyEventKind::Release;
    assert_eq!(app.handle_key(release), Vec::new());
    assert_eq!(
        press_with(&mut app, KeyCode::Char('q'), KeyModifiers::ALT),
        Vec::new()
    );
    assert_eq!(
        press_with(&mut app, KeyCode::Char('x'), KeyModifiers::CONTROL),
        Vec::new()
    );
}

#[test]
fn help_opens_with_question_mark_and_swallows_keys() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    assert_eq!(press(&mut app, KeyCode::Char('?')), Vec::new());
    assert!(app.help_open);
    assert_eq!(press(&mut app, KeyCode::Char('q')), Vec::new());
    assert!(app.help_open);
    press(&mut app, KeyCode::Esc);
    assert!(!app.help_open);
    press(&mut app, KeyCode::Char('?'));
    press(&mut app, KeyCode::Char('?'));
    assert!(!app.help_open);
}

#[test]
fn loading_and_failed_screens_ignore_keys() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    assert_eq!(press(&mut app, KeyCode::Enter), Vec::new());
    app.handle_message(loaded(&app, Err("boom".to_string())));
    assert_eq!(press(&mut app, KeyCode::Enter), Vec::new());
}

#[test]
fn h_and_l_move_focus() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.focus, Focus::Diff);
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(app.focus, Focus::Files);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.focus, Focus::Diff);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.focus, Focus::Files);
}

#[test]
fn unknown_review_keys_do_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    assert_eq!(press(&mut app, KeyCode::Char('z')), Vec::new());
}

#[test]
fn review_actions_outside_a_review_do_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.toggle_mark();
    assert_eq!(app.toggle_groups(), Vec::new());
    let effects = app.review_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(effects, Vec::new());
    assert_eq!(app.picker_key(KeyCode::Enter), Vec::new());
}

#[test]
fn any_key_press_clears_the_status() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.status = "old news".to_string();
    let mut release = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
    release.kind = KeyEventKind::Release;
    app.handle_key(release);
    assert_eq!(app.status, "old news", "releases are ignored");
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.status, "");
}

#[test]
fn o_opens_the_pr_in_the_browser() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    assert_eq!(
        press(&mut app, KeyCode::Char('o')),
        [Effect::OpenInBrowser(pr_ref())]
    );
    app.handle_message(WorkerMessage::BrowserOpened(Ok(())));
    assert_eq!(app.status, "");
    app.handle_message(WorkerMessage::BrowserOpened(Err("no browser".to_string())));
    assert_eq!(app.status, "no browser");
}

#[test]
fn esc_goes_back_to_the_pr_list() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    assert_eq!(press(&mut app, KeyCode::Esc), [Effect::ListPrs]);
    assert!(matches!(&app.screen, Screen::Loading(Loading::PrList)));
    assert_eq!(
        app.generation.load(Ordering::SeqCst),
        2,
        "old checks are dropped"
    );
}

#[test]
fn esc_on_the_error_screen_goes_back_to_the_pr_list() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Err("no such PR".to_string())));
    assert!(matches!(app.screen, Screen::Failed(_)));
    assert_eq!(press(&mut app, KeyCode::Esc), [Effect::ListPrs]);
    assert!(matches!(app.screen, Screen::Loading(_)));
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        Vec::new(),
        "only Esc does something"
    );
}

#[test]
fn esc_while_a_pr_loads_goes_back_to_the_pr_list() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.start(Some(PrArg::Number(3)));
    let stale_request = app.pr_request;
    assert_eq!(press(&mut app, KeyCode::Esc), [Effect::ListPrs]);
    app.handle_message(WorkerMessage::PrLoaded {
        request: stale_request,
        result: Ok(Box::new(sample_pr())),
    });
    assert!(matches!(&app.screen, Screen::Loading(Loading::PrList)));
    assert_eq!(
        press(&mut app, KeyCode::Esc),
        Vec::new(),
        "already loading the list"
    );
}

#[test]
fn angle_brackets_scroll_sideways_within_the_longest_line() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('>'));
    assert_eq!(review(&app).diff_scroll.column, 8);
    press(&mut app, KeyCode::Char('>'));
    let last_column = review(&app).diff_width(&review(&app).diff_panes()[0].lines) - 1;
    assert_eq!(
        review(&app).diff_scroll.column,
        last_column,
        "the widest line is 11 columns"
    );
    press(&mut app, KeyCode::Char('>'));
    assert_eq!(review(&app).diff_scroll.column, last_column);
    press(&mut app, KeyCode::Char('<'));
    press(&mut app, KeyCode::Char('<'));
    assert_eq!(review(&app).diff_scroll.column, 0);
}

#[test]
fn u_jumps_to_the_next_unreviewed_file() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).selected = 2;
    app.focus = Focus::Diff;
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(review(&app).selected, 3);
    assert_eq!(app.focus, Focus::Files);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.status, ALL_REVIEWED);
}

#[test]
fn u_opens_a_collapsed_group_to_reach_its_file() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        review(&app).rows()[1],
        Row::GroupHeading(1),
        "B is collapsed"
    );
    press(&mut app, KeyCode::Char('u'));
    let state = review(&app);
    assert_eq!(*state.collapsed_rows(), HashSet::new());
    assert_eq!(state.rows()[state.selected], Row::File(1));
}

#[test]
fn local_changes_refresh_from_git_and_have_no_page_to_open() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let mut changes = sample_pr();
    changes.source = Source::Local("/repo".to_string());
    app.handle_message(loaded(&app, Ok(changes)));
    assert_eq!(press(&mut app, KeyCode::Char('o')), Vec::new());
    assert_eq!(app.status, NO_PAGE_TO_OPEN);
    let effects = press(&mut app, KeyCode::Char('r'));
    assert!(matches!(
        effects.as_slice(),
        [Effect::OpenPr {
            arg: PrArg::Local,
            ..
        }]
    ));
}

#[test]
fn esc_while_local_changes_load_goes_back_to_the_pr_list() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.start(Some(PrArg::Local));
    assert_eq!(press(&mut app, KeyCode::Esc), [Effect::ListPrs]);
}

#[test]
fn f_selects_the_parent_folder_then_the_one_above() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).selected = 3;
    app.focus = Focus::Diff;
    for (want, name) in [(1, "src"), (0, "/"), (0, "/ has no parent")] {
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(review(&app).selected, want, "{name}");
        assert_eq!(app.focus, Focus::Files, "{name}");
    }
}

#[test]
fn f_goes_from_a_top_level_file_to_the_root() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).selected = 4;
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(review(&app).selected, 0, "not the src folder above it");
}

#[test]
fn f_stops_at_the_group_of_the_file() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::End);
    let file = review(&app).selected;
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('f'));
    }
    let state = review(&app);
    assert!(state.selected > 0 && state.selected < file);
    assert_eq!(state.rows()[state.selected], Row::GroupHeading(1));
}

#[test]
fn f_does_nothing_in_an_empty_tab() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(press(&mut app, KeyCode::Char('f')), Vec::new());
    assert_eq!(review(&app).selected, 0);
}

#[test]
fn h_and_l_step_through_the_unstaged_and_staged_boxes() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_partly_staged(&mut app);
    for (key, want) in [
        ('l', Focus::Diff),
        ('l', Focus::StagedDiff),
        ('l', Focus::StagedDiff),
        ('h', Focus::Diff),
        ('h', Focus::Files),
        ('h', Focus::Files),
    ] {
        press(&mut app, KeyCode::Char(key));
        assert_eq!(app.focus, want, "after {key}");
    }
}

#[test]
fn l_stays_on_the_only_box_of_the_diff() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.focus, Focus::Diff);
}

#[test]
fn each_box_scrolls_on_its_own() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_partly_staged(&mut app);
    app.focus = Focus::StagedDiff;
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('>'));
    let staged = Scroll { line: 1, column: 8 };
    let state = review(&app);
    assert_eq!(
        (state.diff_scroll, state.staged_scroll),
        (Scroll::default(), staged)
    );
    press(&mut app, KeyCode::Char('h'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    let unstaged = Scroll { line: 2, column: 0 };
    let state = review(&app);
    assert_eq!((state.diff_scroll, state.staged_scroll), (unstaged, staged));
    press(&mut app, KeyCode::Char('h'));
    press(&mut app, KeyCode::Char('j'));
    let state = review(&app);
    assert_eq!(
        (state.diff_scroll, state.staged_scroll),
        (Scroll::default(), Scroll::default()),
        "another row starts at the top"
    );
}

#[test]
fn focus_moves_up_when_the_staged_box_goes_away() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_partly_staged(&mut app);
    app.focus = Focus::StagedDiff;
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert_eq!(app.focus, Focus::Diff);
}
