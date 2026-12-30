use super::*;

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::app::Focus;
use crate::app::screen::Screen;
use crate::app::test_helpers::{
    app, open, open_partly_staged, press, press_with, review, review_mut, type_text,
};
use crate::review::Tab;
use crate::test_support::TempDir;

#[test]
fn slash_types_a_search_and_enter_jumps_to_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).selected = 2;
    press(&mut app, KeyCode::Char('/'));
    assert!(app.searching);
    type_text(&mut app, "+cq");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(review(&app).search, "+c");
    press(&mut app, KeyCode::Tab);
    assert_eq!(
        review(&app).tab,
        Tab::Changes,
        "keys other than text are ignored"
    );
    press(&mut app, KeyCode::Enter);
    assert!(!app.searching);
    assert_eq!(app.focus, Focus::Diff);
    assert_eq!(review(&app).diff_scroll.line, 5);
}

#[test]
fn search_without_matches_says_so() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "zzz");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "No matches for \"zzz\"");
    assert_eq!(app.focus, Focus::Files);
}

#[test]
fn esc_cancels_the_search() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "abc");
    press(&mut app, KeyCode::Esc);
    assert!(!app.searching);
    assert_eq!(review(&app).search, "");
}

#[test]
fn n_and_shift_n_cycle_through_matches() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).selected = 2;
    review_mut(&mut app).search = "@@".to_string();
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(
        review(&app).diff_scroll.line,
        4,
        "header, 2 lines, checking marker, header"
    );
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(review(&app).diff_scroll.line, 0, "wraps to the first");
    press_with(&mut app, KeyCode::Char('N'), KeyModifiers::SHIFT);
    assert_eq!(review(&app).diff_scroll.line, 4, "wraps to the last");
    press_with(&mut app, KeyCode::Char('N'), KeyModifiers::SHIFT);
    assert_eq!(review(&app).diff_scroll.line, 0);
}

#[test]
fn n_without_a_search_does_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(
        (review(&app).diff_scroll.line, app.focus),
        (0, Focus::Files)
    );
    assert_eq!(app.status, "");
}

#[test]
fn searching_outside_a_review_stops_searching() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.searching = true;
    press(&mut app, KeyCode::Char('x'));
    assert!(!app.searching);
    app.find(Jump::Next);
}

#[test]
fn esc_clears_a_search_before_going_back() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).search = "x".to_string();
    assert_eq!(press(&mut app, KeyCode::Esc), Vec::new());
    assert_eq!(review(&app).search, "");
    assert!(matches!(app.screen, Screen::Review(_)));
}

#[test]
fn n_and_shift_n_cross_from_one_box_to_the_other() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_partly_staged(&mut app);
    review_mut(&mut app).selected = 2;
    review_mut(&mut app).search = "@@".to_string();
    for (key, focus) in [
        ('n', Focus::StagedDiff),
        ('n', Focus::Diff),
        ('N', Focus::StagedDiff),
        ('N', Focus::Diff),
    ] {
        press(&mut app, KeyCode::Char(key));
        assert_eq!(app.focus, focus, "after {key}");
    }
}

#[test]
fn a_match_only_in_the_staged_box_focuses_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_partly_staged(&mut app);
    review_mut(&mut app).selected = 2;
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "+b");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus, Focus::StagedDiff);
    let state = review(&app);
    assert_eq!((state.diff_scroll.line, state.staged_scroll.line), (0, 2));
}
