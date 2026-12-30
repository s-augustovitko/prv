use std::collections::HashSet;

use super::*;
use crate::github::source::Source;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier};

use crate::app::Focus;
use crate::app::picker::PickerState;
use crate::app::screen::{Loading, Screen};
use crate::layout::{review_areas, screen_areas};
use crate::review::Tab;
use crate::test_support::{TempDir, pr_ref, summary};
use crate::ui::test_helpers::{
    app, draw_app, local_review, review_state_ref, review_state_with, reviewing, state_mut,
};

#[test]
fn loading_screen_shows_its_message_and_the_provider() {
    let dir = TempDir::new();
    let app = app(&dir, Screen::Loading(Loading::Pr));
    let screenshot = draw_app(&app, 60, 6);
    let rows = screenshot.rows();
    assert!(rows[0].starts_with("prv "), "{}", rows[0]);
    assert!(rows[0].ends_with(" [local: clef]"), "{}", rows[0]);
    assert_eq!(screenshot.style_of("[local: clef]").fg, Some(Color::Cyan));
    assert!(rows[1].starts_with("Fetching PR…"));
    assert!(rows[5].starts_with("esc: back to the PR list  ?: help  q: quit"));
}

#[test]
fn failed_screen_shows_the_error_in_red() {
    let dir = TempDir::new();
    let app = app(&dir, Screen::Failed("gh: not logged in".to_string()));
    let screenshot = draw_app(&app, 60, 6);
    assert!(screenshot.text().contains("q: quit"));
    assert_eq!(
        screenshot.style_of("gh: not logged in").fg,
        Some(Color::Red)
    );
}

#[test]
fn status_line_shows_the_status_message() {
    let dir = TempDir::new();
    let mut app = app(&dir, Screen::Loading(Loading::PrList));
    app.status = "something happened".to_string();
    let rows = draw_app(&app, 60, 6).rows();
    assert!(rows[4].starts_with("something happened"));
}

#[test]
fn picker_lists_prs_and_highlights_the_selected_one() {
    let dir = TempDir::new();
    let mut picker = PickerState::new(vec![summary(1), summary(2)]);
    picker.selected = 1;
    let app = app(&dir, Screen::Picker(picker));
    let screenshot = draw_app(&app, 60, 8);
    assert!(screenshot.text().contains("Pull requests"));
    assert!(screenshot.text().contains("o/r #1  PR 1  (ann)"));
    assert!(
        screenshot
            .style_of("o/r #2")
            .add_modifier
            .contains(Modifier::REVERSED)
    );
    assert!(
        !screenshot
            .style_of("o/r #1")
            .add_modifier
            .contains(Modifier::REVERSED)
    );
    assert!(
        screenshot
            .text()
            .contains("j/k: move  enter: open  /: filter  ?: help  q: quit")
    );
}

#[test]
fn review_header_shows_the_pr_and_the_provider_on_the_right() {
    let dir = TempDir::new();
    let rows = draw_app(&reviewing(&dir), 80, 12).rows();
    assert!(
        rows[0].starts_with("prv  owner/repo #7  Add feature "),
        "{}",
        rows[0]
    );
    assert!(rows[0].ends_with(" [local: clef]"), "{}", rows[0]);
}

#[test]
fn long_title_does_not_hide_the_provider() {
    let dir = TempDir::new();
    let state = review_state_with(|pr| {
        pr.title = "a very long pull request title that goes on and on".to_string();
    });
    let rows = draw_app(&app(&dir, Screen::Review(Box::new(state))), 50, 12).rows();
    assert!(rows[0].ends_with(" [local: clef]"), "{}", rows[0]);
}

#[test]
fn tabs_show_reviewed_and_total_counts() {
    let dir = TempDir::new();
    let rows = draw_app(&reviewing(&dir), 100, 12).rows();
    assert!(rows[1].contains("Changes 0/3"), "{}", rows[1]);
    assert!(rows[1].contains("Unit 0/0"));
    assert!(rows[1].contains("No-ops 0/1"));
}

#[test]
fn status_shows_grouping_and_the_message_together() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).running_grouping = Some(Tab::Changes);
    app.status = "saved".to_string();
    assert_eq!(status_text(&app), "grouping…  saved");
}

#[test]
fn focused_panel_has_a_green_border() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    assert_eq!(
        draw_app(&app, 100, 12).style_of(" Files ").fg,
        Some(Color::Green)
    );
    app.focus = Focus::Diff;
    assert_eq!(
        draw_app(&app, 100, 12).style_of(" Files ").fg,
        Some(Color::DarkGray)
    );
    assert_eq!(
        draw_app(&app, 100, 12).style_of(" src/a.rs ").fg,
        Some(Color::Green)
    );
}

#[test]
fn tabs_are_drawn_where_the_layout_puts_them() {
    let dir = TempDir::new();
    let app = reviewing(&dir);
    let rows = draw_app(&app, 100, 12).rows();
    let state = review_state_ref(&app);
    let body = screen_areas(Rect::new(0, 0, 100, 12)).body;
    let areas = review_areas(body, &state.tab_titles());
    for (tab, area) in Tab::ALL.iter().zip(areas.tab_titles) {
        let byte = rows[1].find(tab.title()).unwrap();
        let column = u16::try_from(rows[1][..byte].chars().count()).unwrap();
        assert!(
            area.contains(Position::new(column, 1)),
            "{tab:?} at {column}: {area:?}"
        );
    }
}

#[test]
fn the_list_is_drawn_from_its_scroll_position() {
    let dir = TempDir::new();
    let mut picker = PickerState::new((1..=10).map(summary).collect());
    picker.selected = 9;
    picker.list_offset = 7;
    let app = app(&dir, Screen::Picker(picker));
    let rows = draw_app(&app, 60, 8).rows();
    assert!(rows[2].contains("o/r #8 "), "{rows:#?}");
    assert!(rows[4].contains("o/r #10 "), "{rows:#?}");
}

#[test]
fn picker_filter_is_shown_and_applied() {
    let dir = TempDir::new();
    let mut picker = PickerState::new(vec![summary(1), summary(2)]);
    picker.filter = "2".to_string();
    picker.filtering = true;
    let mut app = app(&dir, Screen::Picker(picker));
    let screenshot = draw_app(&app, 60, 8);
    let text = screenshot.text();
    assert!(text.contains(" /2█ "), "{text}");
    assert!(text.contains("o/r #2"));
    assert!(!text.contains("o/r #1"));
    assert_eq!(screenshot.style_of("/2█").bg, Some(Color::Yellow));
    assert_eq!(key_hints(&app), "type to filter  enter: open  esc: clear");
    let Screen::Picker(picker) = &mut app.screen else {
        panic!("not picking")
    };
    picker.filtering = false;
    picker.filter = "zzz".to_string();
    let text = draw_app(&app, 60, 8).text();
    assert!(text.contains(" /zzz "));
    assert!(text.contains("No PRs match"));
}

#[test]
fn the_error_screen_says_how_to_go_back() {
    let dir = TempDir::new();
    let app = app(&dir, Screen::Failed("boom".to_string()));
    assert!(
        draw_app(&app, 60, 6)
            .text()
            .contains("esc: back to the PR list  q: quit")
    );
}

#[test]
fn without_gh_the_error_screen_says_esc_quits() {
    let dir = TempDir::new();
    let mut app = app(&dir, Screen::Failed("boom".to_string()));
    app.gh_installed = false;
    let screenshot = draw_app(&app, 60, 6);
    assert!(screenshot.text().contains("esc: quit  q: quit"));
    assert!(screenshot.rows()[5].starts_with("esc: quit  ?: help  q: quit"));
}

#[test]
fn local_changes_show_the_repository_in_the_header() {
    let dir = TempDir::new();
    let state = review_state_with(|pr| pr.source = Source::Local("/home/me/prv".to_string()));
    let rows = draw_app(&app(&dir, Screen::Review(Box::new(state))), 80, 12).rows();
    assert!(
        rows[0].starts_with("prv  /home/me/prv  Add feature"),
        "{}",
        rows[0]
    );
}

#[test]
fn reading_local_changes_says_so_and_how_to_go_back() {
    let dir = TempDir::new();
    let rows = draw_app(&app(&dir, Screen::Loading(Loading::Local)), 60, 6).rows();
    assert!(rows[1].starts_with("Reading local changes…"), "{}", rows[1]);
    assert!(
        rows[5].starts_with("esc: back to the PR list"),
        "{}",
        rows[5]
    );
}

#[test]
fn the_commit_popup_shows_the_typed_message() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    app.commit_message = Some("fix bug".to_string());
    let text = draw_app(&app, 100, 24).text();
    assert!(text.contains(" Commit 0 staged files "), "{text}");
    assert!(text.contains("fix bug█"));
}

#[test]
fn the_commit_popup_counts_fully_and_partly_staged_local_files() {
    let dir = TempDir::new();
    let mut app = local_review(&dir, |pr| {
        pr.partly_staged = HashSet::from(["src/b.rs".to_string()]);
    });
    app.commit_message = Some(String::new());
    let text = draw_app(&app, 100, 24).text();
    assert!(text.contains(" Commit 2 staged files "), "{text}");
}

#[test]
fn the_approve_confirm_shows_the_question() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    app.approve_prompt = Some(pr_ref());
    let text = draw_app(&app, 100, 24).text();
    assert!(text.contains(" Approve "));
    assert!(text.contains("Approve owner/repo #7? y/n"));
}

#[test]
fn a_missing_gh_is_warned_about_in_the_status_line() {
    let dir = TempDir::new();
    let mut app = app(&dir, Screen::Loading(Loading::PrList));
    app.gh_installed = false;
    app.status = "something happened".to_string();
    let rows = draw_app(&app, 80, 6).rows();
    assert!(rows[4].starts_with("something happened  Install gh for the full feature set"));
    app.gh_installed = true;
    assert!(!draw_app(&app, 80, 6).text().contains("Install gh"));
}
