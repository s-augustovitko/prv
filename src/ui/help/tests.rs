use super::*;

use crate::app::picker::PickerState;
use crate::app::screen::{Loading, Screen};
use crate::app::{App, Focus};
use crate::test_support::{TempDir, pr_ref};
use crate::ui::test_helpers::{draw_app, local_review, reviewing};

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
    assert!(text.contains("g / G"));
    assert!(text.contains("group the tab with AI / ungroup, or group again"));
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
        row.contains("search the diff"),
        "two entries share a row: {row}"
    );
    let narrow = draw_app(&app, 60, 16).text();
    let row = narrow
        .lines()
        .find(|line| line.contains("Tab  S-Tab"))
        .unwrap();
    assert!(
        !row.contains("search the diff"),
        "two columns would not fit: {row}"
    );
}

#[test]
fn help_shows_every_entry_on_80x24() {
    let dir = TempDir::new();
    for mut app in [reviewing(&dir), local_review(&dir, |_| {})] {
        app.help_open = true;
        for focus in [Focus::Files, Focus::Diff] {
            app.focus = focus;
            let rows = draw_app(&app, 80, 24).rows();
            let text = rows.join("\n");
            for (key, desc) in help_entries(&app) {
                assert!(text.contains(desc), "{key}: {desc} missing from\n{text}");
            }
            assert!(rows[23].contains("┘"), "{}", rows[23]);
        }
    }
}

#[test]
fn local_key_hints_name_the_git_keys() {
    let dir = TempDir::new();
    let mut app = local_review(&dir, |_| {});
    assert_eq!(
        key_hints(&app),
        "space: stage  C: commit  p/P: pull/push  u: next  l: diff  ?: help  q: quit"
    );
    app.focus = Focus::Diff;
    assert!(key_hints(&app).starts_with("j/k: scroll"));
}

#[test]
fn pr_key_hints_keep_the_review_keys() {
    let dir = TempDir::new();
    assert_eq!(
        key_hints(&reviewing(&dir)),
        "j/k: move  space: mark  u: next  tab: tabs  l: diff  g: group  ?: help  q: quit"
    );
}

#[test]
fn help_says_a_double_click_toggles_a_file() {
    let dir = TempDir::new();
    assert!(
        help_entries(&reviewing(&dir))
            .contains(&("click", "tab/row/panel; again: fold; double: toggle file"))
    );
}

#[test]
fn local_help_lists_commit_pull_and_push_but_not_approve() {
    let dir = TempDir::new();
    let entries = help_entries(&local_review(&dir, |_| {}));
    assert!(entries.contains(&("space", "stage / unstage file, folder or group")));
    assert!(entries.contains(&("u", "next unstaged file")));
    assert!(entries.contains(&("C", "commit the staged files")));
    assert!(entries.contains(&("p / P", "git pull / git push")));
    assert!(!entries.iter().any(|(key, _)| *key == "A"));
}

#[test]
fn pr_help_lists_approve_only_with_gh() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    let entries = help_entries(&app);
    assert!(entries.contains(&("A", "approve the PR")));
    assert!(entries.contains(&("space", "mark file, folder or group reviewed / unreviewed")));
    assert!(entries.contains(&("u", "next unreviewed file")));
    assert!(
        !entries
            .iter()
            .any(|(key, _)| *key == "C" || *key == "p / P")
    );
    app.gh_installed = false;
    assert!(!help_entries(&app).iter().any(|(key, _)| *key == "A"));
}

#[test]
fn without_gh_help_says_esc_quits() {
    let dir = TempDir::new();
    let mut app = local_review(&dir, |_| {});
    app.gh_installed = false;
    assert!(help_entries(&app).contains(&("Esc", "clear the search, or quit")));
}

#[test]
fn popup_hints_replace_the_key_hints() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    app.commit_message = Some(String::new());
    assert_eq!(
        key_hints(&app),
        "type the message  enter: commit  esc: cancel"
    );
    app.commit_message = None;
    app.approve_prompt = Some(pr_ref());
    assert_eq!(key_hints(&app), "y: approve  any other key: cancel");
}

#[test]
fn help_lists_the_parent_folder_key() {
    let dir = TempDir::new();
    for app in [reviewing(&dir), local_review(&dir, |_| {})] {
        assert!(help_entries(&app).contains(&("f", "go to the parent folder or group")));
    }
}

#[test]
fn local_help_and_hints_cover_the_two_diff_boxes() {
    let dir = TempDir::new();
    let mut app = local_review(&dir, |_| {});
    assert!(help_entries(&app).contains(&("h/l  ←/→", "focus file list / unstaged / staged diff")));
    assert!(help_entries(&reviewing(&dir)).contains(&("h/l  ←/→", "focus file list / diff")));
    app.focus = Focus::StagedDiff;
    assert!(
        key_hints(&app).contains("  h: back  "),
        "{}",
        key_hints(&app)
    );
}
