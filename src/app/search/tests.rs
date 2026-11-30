use super::*;

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::app::test_helpers::{app, open, press, press_with, review, review_mut, type_text};
use crate::app::{Focus, Screen};
use crate::review::Tab;
use crate::test_support::TempDir;

#[test]
fn slash_types_a_search_and_enter_jumps_to_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).selected = 1;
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
    assert_eq!(review(&app).diff_scroll, 5);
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
    review_mut(&mut app).selected = 1;
    review_mut(&mut app).search = "@@".to_string();
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(
        review(&app).diff_scroll,
        4,
        "header, 2 lines, checking marker, header"
    );
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(review(&app).diff_scroll, 0, "wraps to the first");
    press_with(&mut app, KeyCode::Char('N'), KeyModifiers::SHIFT);
    assert_eq!(review(&app).diff_scroll, 4, "wraps to the last");
    press_with(&mut app, KeyCode::Char('N'), KeyModifiers::SHIFT);
    assert_eq!(review(&app).diff_scroll, 0);
}

#[test]
fn n_without_a_search_does_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!((review(&app).diff_scroll, app.focus), (0, Focus::Files));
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
