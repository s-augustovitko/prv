use ratatui::crossterm::event::KeyCode;

use crate::app::screen::{Effect, Screen};
use crate::app::test_helpers::{
    app, listing, picker, picker_mut, picker_selected, picking, press, type_text,
};
use crate::github::source::PrArg;
use crate::test_support::{TempDir, summary};
use crate::worker::WorkerMessage;

#[test]
fn picker_moves_within_the_list() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::PrList(Ok(listing(vec![
        summary(1),
        summary(2),
    ]))));
    press(&mut app, KeyCode::Char('k'));
    assert_eq!(picker_selected(&app), 0);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Down);
    assert_eq!(picker_selected(&app), 1);
    press(&mut app, KeyCode::Up);
    assert_eq!(picker_selected(&app), 0);
    assert_eq!(press(&mut app, KeyCode::Char('x')), Vec::new());
}

#[test]
fn enter_opens_the_selected_pr() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::PrList(Ok(listing(vec![
        summary(1),
        summary(2),
    ]))));
    press(&mut app, KeyCode::Down);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Effect::OpenPr {
            arg: PrArg::Url(summary(2).pr),
            request: app.pr_request
        }]
    );
    assert!(matches!(app.screen, Screen::Loading(_)));
}

#[test]
fn enter_on_an_empty_picker_does_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::PrList(Ok(listing(Vec::new()))));
    assert_eq!(press(&mut app, KeyCode::Enter), Vec::new());
    assert!(matches!(app.screen, Screen::Picker(_)));
}

#[test]
fn picker_filter_matches_repo_number_title_and_author() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    assert_eq!(picker(&app).visible(), [0, 1, 2]);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "LOGIN");
    assert_eq!(picker(&app).visible(), [2]);
    for _ in 0..5 {
        press(&mut app, KeyCode::Backspace);
    }
    type_text(&mut app, "#1");
    assert_eq!(picker(&app).visible(), [0, 2]);
}

#[test]
fn filtering_types_keys_that_are_otherwise_commands() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    press(&mut app, KeyCode::Char('/'));
    assert_eq!(press(&mut app, KeyCode::Char('q')), Vec::new());
    type_text(&mut app, "j?");
    assert_eq!(picker(&app).filter, "qj?");
    assert!(!app.help_open);
    assert_eq!(
        press(&mut app, KeyCode::Tab),
        Vec::new(),
        "other keys are ignored"
    );
}

#[test]
fn filtering_resets_the_selection_and_arrows_still_move() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "o/r");
    assert_eq!(picker(&app).selected, 0);
    press(&mut app, KeyCode::Down);
    assert_eq!(picker(&app).selected, 1);
    press(&mut app, KeyCode::Up);
    assert_eq!(picker(&app).selected, 0);
}

#[test]
fn enter_opens_the_selected_match() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "login");
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Effect::OpenPr {
            arg: PrArg::Url(summary(12).pr),
            request: app.pr_request
        }]
    );
}

#[test]
fn esc_clears_the_filter_while_typing_or_after() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "x");
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        (picker(&app).filter.as_str(), picker(&app).filtering),
        ("", false)
    );
    picker_mut(&mut app).filter = "2".to_string();
    press(&mut app, KeyCode::Esc);
    assert_eq!(picker(&app).filter, "");
}

#[test]
fn enter_with_no_match_does_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    picking(&mut app);
    picker_mut(&mut app).filter = "nothing".to_string();
    assert_eq!(press(&mut app, KeyCode::Enter), Vec::new());
}
