use super::*;
use crate::github::source::Source;
use std::collections::HashSet;
use std::sync::atomic::Ordering;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::app::test_helpers::{
    app, grouped, groups_reply, loaded, open, press, press_with, review, review_mut, sample_pr,
};
use crate::app::{Effect, Focus, Loading, Screen};
use crate::github::source::PrArg;
use crate::review::Row;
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
    assert_eq!(app.toggle_grouping(), Vec::new());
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
    assert_eq!(review(&app).diff_hscroll, HSCROLL_STEP);
    press(&mut app, KeyCode::Char('>'));
    let last_column = review(&app).diff_width() - 1;
    assert_eq!(
        review(&app).diff_hscroll,
        last_column,
        "the widest line is 11 columns"
    );
    press(&mut app, KeyCode::Char('>'));
    assert_eq!(review(&app).diff_hscroll, last_column);
    press(&mut app, KeyCode::Char('<'));
    press(&mut app, KeyCode::Char('<'));
    assert_eq!(review(&app).diff_hscroll, 0);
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
    assert_eq!(state.collapsed, HashSet::new());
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
