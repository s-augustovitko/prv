use super::*;

use crate::app::{App, Focus, Loading, PickerState, Screen};
use crate::test_support::TempDir;
use crate::ui::test_helpers::{draw_app, reviewing};

#[test]
fn key_hints_depend_on_screen_and_focus() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    assert!(key_hints(&app).starts_with("j/k: move  space: mark"));
    app.focus = Focus::Diff;
    assert!(key_hints(&app).starts_with("j/k: scroll"));
    app.help_open = true;
    assert_eq!(key_hints(&app), "?/Esc: close help");
    app.help_open = false;
    app.screen = Screen::Failed(String::new());
    assert_eq!(
        key_hints(&app),
        "esc: back to the PR list  ?: help  q: quit"
    );
    app.screen = Screen::Loading(Loading::PrList);
    assert_eq!(key_hints(&app), "?: help  q: quit");
}

#[test]
fn help_lists_the_keys_of_the_current_screen() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    let keys = |app: &App| -> Vec<&str> { help_entries(app).iter().map(|(key, _)| *key).collect() };
    assert!(keys(&app).contains(&"space"));
    assert!(help_entries(&app).contains(&("j/k  ↓/↑", "move selection")));
    app.focus = Focus::Diff;
    assert!(help_entries(&app).contains(&("j/k  ↓/↑", "scroll diff")));
    assert!(help_entries(&app).contains(&("PgUp/PgDn", "scroll a page")));
    assert!(help_entries(&app).contains(&("Home/End", "top / bottom of diff")));
    app.screen = Screen::Picker(PickerState::new(Vec::new()));
    assert_eq!(
        keys(&app),
        ["j/k  ↓/↑", "Enter", "/", "click", "? / Esc", "q"]
    );
    app.screen = Screen::Loading(Loading::PrList);
    assert_eq!(keys(&app), ["? / Esc", "q"]);
}

#[test]
fn help_popup_is_drawn_over_the_screen() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    app.help_open = true;
    let text = draw_app(&app, 100, 24).text();
    assert!(text.contains(" Help "));
    assert!(text.contains(" ?/Esc: close "));
    assert!(text.contains("group files with AI / ungroup"));
}

#[test]
fn key_hints_fit_in_80_columns() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    for focus in [Focus::Files, Focus::Diff] {
        app.focus = focus;
        assert!(key_hints(&app).chars().count() <= 80, "{}", key_hints(&app));
    }
    app.screen = Screen::Picker(PickerState::new(Vec::new()));
    assert!(key_hints(&app).chars().count() <= 80);
}

#[test]
fn help_mentions_collapsing_and_clicks() {
    let dir = TempDir::new();
    let app = reviewing(&dir);
    let keys: Vec<&str> = help_entries(&app).iter().map(|(key, _)| *key).collect();
    assert!(keys.contains(&"Enter"));
    assert!(keys.contains(&"click"));
}

#[test]
fn typing_hints_explain_the_keys() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    app.searching = true;
    assert_eq!(key_hints(&app), "type to search  enter: find  esc: cancel");
}

#[test]
fn help_uses_two_columns_on_a_short_wide_terminal() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    app.help_open = true;
    let short = draw_app(&app, 140, 16).text();
    let row = short
        .lines()
        .find(|line| line.contains("next / previous / go to tab"))
        .unwrap();
    assert!(
        row.contains("next / previous match"),
        "two entries share a row: {row}"
    );
    let narrow = draw_app(&app, 60, 16).text();
    let row = narrow
        .lines()
        .find(|line| line.contains("Tab  S-Tab"))
        .unwrap();
    assert!(
        !row.contains("next / previous match"),
        "two columns would not fit: {row}"
    );
}

#[test]
fn help_shows_every_entry_on_80x24() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    app.help_open = true;
    for focus in [Focus::Files, Focus::Diff] {
        app.focus = focus;
        let text = draw_app(&app, 80, 24).text();
        for (key, desc) in help_entries(&app) {
            assert!(text.contains(desc), "{key}: {desc} missing from\n{text}");
        }
    }
}
