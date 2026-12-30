use super::*;
use std::collections::HashSet;

use ratatui::crossterm::event::KeyCode;

use crate::app::App;
use crate::app::screen::{Effect, Screen};
use crate::app::test_helpers::{
    app, check, group_names, grouped, groups_reply, loaded, open, press, review, review_mut,
    sample_pr,
};
use crate::diff::FileContent;
use crate::github::source::Source;
use crate::review::Row;
use crate::store::Store;
use crate::test_support::{TempDir, config, file_with_hunks, group, hunk, pr_ref, pull_request};
use crate::worker::WorkerMessage;

#[test]
fn g_asks_for_groups_once() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    let effects = press(&mut app, KeyCode::Char('g'));
    let [Effect::Group { files, .. }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(files.len(), 4);
    assert!(review(&app).grouping_running);
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
}

#[test]
fn groups_arrive_and_g_removes_them() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    review_mut(&mut app).selected = 2;
    let groups = vec![group("B", &["src/b.rs"])];
    app.handle_message(grouped(&app, Ok(groups)));
    let state = review(&app);
    assert!(!state.grouping_running);
    assert_eq!(state.selected, 0);
    let names: Vec<&str> = state
        .groups
        .as_ref()
        .unwrap()
        .iter()
        .map(|g| g.name.as_str())
        .collect();
    assert_eq!(names, ["B", "Ungrouped"]);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(review(&app).groups, None);
    assert_eq!(review(&app).rows()[review(&app).selected], Row::File(1));
}

#[test]
fn failed_grouping_shows_the_error() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Err("claude failed".to_string())));
    assert!(!review(&app).grouping_running);
    assert_eq!(review(&app).groups, None);
    assert_eq!(app.status, "claude failed");
}

#[test]
fn groups_outside_a_review_are_ignored() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::Grouped {
        request: app.group_request,
        pr_key: pr_ref().key(),
        result: Ok(Vec::new()),
    });
    assert!(matches!(app.screen, Screen::Loading(_)));
}

#[test]
fn saved_groups_show_when_the_same_pr_opens_again() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    let mut app = self::app(&dir);
    open(&mut app);
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(group_names(&app), Vec::<String>::new());
    assert_eq!(
        press(&mut app, KeyCode::Char('g')),
        Vec::new(),
        "no call to claude"
    );
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
}

#[test]
fn groups_are_kept_when_the_pr_changes_and_new_files_are_ungrouped() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(vec![group("A", &["src/a.rs"])])));
    let mut changed = sample_pr();
    changed.files[1].content = FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+changed"])]);
    changed.files.push(file_with_hunks(
        "src/new.rs",
        vec![hunk("@@ -1 +1 @@", &["+n"])],
    ));
    app.handle_message(loaded(&app, Ok(changed)));
    assert_eq!(group_names(&app), ["A", "Ungrouped"]);
    let groups = review(&app).groups.clone().unwrap();
    assert!(groups[1].files.contains(&"src/new.rs".to_string()));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(
        press(&mut app, KeyCode::Char('g')),
        Vec::new(),
        "no call to the AI"
    );
    assert_eq!(group_names(&app), ["A", "Ungrouped"]);
}

#[test]
fn failed_grouping_is_not_saved() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Err("claude failed".to_string())));
    assert_eq!(
        Store::new(dir.path().into()).load_groups(&pr_ref().key()),
        None
    );
    let effects = press(&mut app, KeyCode::Char('g'));
    assert!(
        matches!(effects.as_slice(), [Effect::Group { .. }]),
        "{effects:?}"
    );
}

#[test]
fn failing_to_save_groups_still_shows_them() {
    let dir = TempDir::new();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "").unwrap();
    let mut app = App::new(config(&[]), Store::new(blocker), true);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
    assert!(app.status.starts_with("cannot write"), "{}", app.status);
}

#[test]
fn enter_collapses_and_expands_the_selected_group() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    let rows = review(&app).rows().len();
    press(&mut app, KeyCode::Enter);
    assert_eq!(review(&app).rows().len(), rows - 2, "its folder and file");
    assert_eq!(review(&app).selected, 0);
    press(&mut app, KeyCode::Enter);
    assert_eq!(review(&app).rows().len(), rows);
}

#[test]
fn new_or_removed_groups_start_expanded() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(review(&app).collapsed, HashSet::new());
}

#[test]
fn folders_collapsed_outside_groups_stay_collapsed_after_grouping() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::Enter);
    let src = Row::Folder {
        group: None,
        path: "src".to_string(),
    };
    assert_eq!(review(&app).collapsed.len(), 3, "root, src and a group");
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(review(&app).collapsed, HashSet::from([Row::Root, src]));
}

#[test]
fn groups_not_asked_for_are_saved_but_not_shown() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    app.handle_message(grouped(&app, Ok(groups_reply())));
    assert_eq!(review(&app).groups, None, "not asked for");
    assert_eq!(
        press(&mut app, KeyCode::Char('g')),
        Vec::new(),
        "already saved"
    );
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
}

#[test]
fn groups_for_another_pr_are_saved_for_it_but_not_shown() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(WorkerMessage::Grouped {
        request: app.group_request,
        pr_key: "other/repo#1".to_string(),
        result: Ok(groups_reply()),
    });
    assert_eq!(review(&app).groups, None);
    assert!(review(&app).grouping_running);
    let saved = Store::new(dir.path().into()).load_groups("other/repo#1");
    assert_eq!(saved.map(|saved| saved.groups), Some(groups_reply()));
}

#[test]
fn a_grouping_finished_after_leaving_the_pr_is_reused() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let reply = grouped(&app, Ok(groups_reply()));
    press(&mut app, KeyCode::Esc);
    app.handle_message(reply);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(
        group_names(&app),
        ["B", "Ungrouped"],
        "no second call to claude"
    );
}

#[test]
fn groups_answered_after_the_pr_changed_are_shown_and_saved() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let answer = grouped(&app, Ok(groups_reply()));
    let mut changed = sample_pr();
    changed.files[1].content = FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+new"])]);
    app.handle_message(loaded(&app, Ok(changed)));
    assert!(review(&app).grouping_running);
    app.handle_message(answer);
    assert!(!review(&app).grouping_running);
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(saved.map(|saved| saved.groups), Some(groups_reply()));
}

#[test]
fn g_explains_why_it_does_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(app.status, GROUPING_RUNNING);
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(app.status, NO_GROUPS_IN_NOOPS);
}

#[test]
fn a_crashed_grouping_stops_running_and_says_so() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Err(crate::worker::TASK_CRASHED.to_string())));
    assert!(!review(&app).grouping_running);
    assert_eq!(app.status, crate::worker::TASK_CRASHED);
}

#[test]
fn groups_matching_no_file_are_neither_shown_nor_saved() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(vec![group("Ghosts", &["ghost.rs"])])));
    assert_eq!(review(&app).groups, None);
    assert_eq!(app.status, NO_MATCHING_GROUPS);
    assert_eq!(
        Store::new(dir.path().into()).load_groups(&pr_ref().key()),
        None
    );
    let effects = press(&mut app, KeyCode::Char('g'));
    assert!(
        matches!(effects.as_slice(), [Effect::Group { .. }]),
        "asks again: {effects:?}"
    );
}

#[test]
fn empty_groups_for_a_pr_not_on_screen_are_not_saved() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::Grouped {
        request: app.group_request,
        pr_key: "o/r#9".to_string(),
        result: Ok(vec![group("Empty", &[])]),
    });
    assert_eq!(Store::new(dir.path().into()).load_groups("o/r#9"), None);
}

#[test]
fn saved_groups_that_match_no_file_are_not_reused() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let useless = grouped(&app, Ok(vec![group("X", &["./src/a.rs"])]));
    press(&mut app, KeyCode::Esc);
    app.handle_message(useless);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert!(
        saved.is_some(),
        "saved: the PR was not on screen to check them against"
    );
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(review(&app).groups, None, "not shown on open");
    let effects = press(&mut app, KeyCode::Char('g'));
    assert!(
        matches!(effects.as_slice(), [Effect::Group { .. }]),
        "asks the AI again: {effects:?}"
    );
}

#[test]
fn g_with_nothing_to_group_does_not_call_claude() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let only_noops = pull_request(vec![file_with_hunks(
        "a.rs",
        vec![hunk("@@ -1 +1 @@", &["+a"])],
    )]);
    let effects = app.handle_message(loaded(&app, Ok(only_noops)));
    let [Effect::CheckHunks { jobs, .. }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    check(&mut app, &jobs[0], Ok(1.0));
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(app.status, NOTHING_TO_GROUP);
    assert!(!review(&app).grouping_running);
}

#[test]
fn refresh_keeps_groups_removed() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(review(&app).groups, None);
}

#[test]
fn refresh_keeps_collapsed_groups_and_a_running_grouping() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::Enter);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(review(&app).collapsed.len(), 1);
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(review(&app).groups.as_ref().map(Vec::len), Some(2));
    review_mut(&mut app).groups = None;
    review_mut(&mut app).grouping_running = true;
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert!(review(&app).grouping_running);
}

#[test]
fn capital_g_asks_again_even_when_groups_are_saved_and_shown() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    let effects = press(&mut app, KeyCode::Char('G'));
    assert!(
        matches!(effects.as_slice(), [Effect::Group { .. }]),
        "{effects:?}"
    );
    assert_eq!(
        group_names(&app),
        ["B", "Ungrouped"],
        "kept until the answer"
    );
    app.handle_message(grouped(&app, Ok(vec![group("New", &["src/a.rs"])])));
    assert_eq!(group_names(&app), ["New", "Ungrouped"]);
    let mut app = self::app(&dir);
    open(&mut app);
    assert_eq!(
        group_names(&app),
        ["New", "Ungrouped"],
        "the new groups are saved"
    );
}

#[test]
fn capital_g_explains_why_it_does_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('G'));
    assert_eq!(press(&mut app, KeyCode::Char('G')), Vec::new());
    assert_eq!(app.status, GROUPING_RUNNING);
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(press(&mut app, KeyCode::Char('G')), Vec::new());
    assert_eq!(app.status, NO_GROUPS_IN_NOOPS);
}

#[test]
fn a_failed_regrouping_keeps_the_groups_shown() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::Char('G'));
    app.handle_message(grouped(&app, Err("claude failed".to_string())));
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
    assert_eq!(app.status, "claude failed");
}

#[test]
fn ungrouping_during_a_regrouping_cancels_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::Char('G'));
    let cancelled = grouped(&app, Ok(vec![group("New", &["src/a.rs"])]));
    press(&mut app, KeyCode::Char('g'));
    assert!(!review(&app).grouping_running);
    app.handle_message(cancelled);
    assert_eq!(review(&app).groups, None);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(saved.map(|saved| saved.groups), Some(groups_reply()));
    assert_eq!(
        press(&mut app, KeyCode::Char('g')),
        Vec::new(),
        "no call to the AI"
    );
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
}

#[test]
fn only_the_answer_to_the_latest_grouping_is_shown_and_saved() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    press(&mut app, KeyCode::Char('G'));
    let older = grouped(&app, Ok(vec![group("Older", &["src/a.rs"])]));
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('G'));
    let latest = grouped(&app, Ok(vec![group("Latest", &["src/a.rs"])]));
    app.handle_message(latest);
    app.handle_message(older);
    assert_eq!(group_names(&app), ["Latest", "Ungrouped"]);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(
        saved.map(|saved| saved.groups),
        Some(vec![group("Latest", &["src/a.rs"])])
    );
}

#[test]
fn an_answer_from_before_reopening_the_pr_is_dropped() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let older = grouped(&app, Ok(vec![group("Older", &["src/a.rs"])]));
    press(&mut app, KeyCode::Esc);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    press(&mut app, KeyCode::Char('G'));
    app.handle_message(older);
    assert_eq!(review(&app).groups, None);
    assert!(review(&app).grouping_running, "still waits for the latest");
    assert_eq!(
        Store::new(dir.path().into()).load_groups(&pr_ref().key()),
        None
    );
    app.handle_message(grouped(&app, Ok(groups_reply())));
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
}

#[test]
fn an_answer_for_a_pr_left_for_another_grouping_is_still_saved() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let first_pr_answer = grouped(&app, Ok(groups_reply()));
    let mut local = sample_pr();
    local.source = Source::Local("/repo".to_string());
    press(&mut app, KeyCode::Esc);
    app.handle_message(loaded(&app, Ok(local)));
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(first_pr_answer);
    assert_eq!(review(&app).groups, None);
    assert!(review(&app).grouping_running);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(saved.map(|saved| saved.groups), Some(groups_reply()));
}
