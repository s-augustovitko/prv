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
    assert_eq!(files.len(), 3);
    assert_eq!(review(&app).running_grouping, Some(Tab::Changes));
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
    assert_eq!(state.running_grouping, None);
    assert_eq!(state.selected, 0);
    let names: Vec<&str> = state
        .groups()
        .unwrap()
        .iter()
        .map(|g| g.name.as_str())
        .collect();
    assert_eq!(names, ["B", "Ungrouped"]);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(review(&app).groups(), None);
    assert_eq!(review(&app).rows()[review(&app).selected], Row::File(1));
}

#[test]
fn failed_grouping_shows_the_error() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Err("claude failed".to_string())));
    assert_eq!(review(&app).running_grouping, None);
    assert_eq!(review(&app).groups(), None);
    assert_eq!(app.status, "claude failed");
}

#[test]
fn groups_outside_a_review_are_ignored() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::Grouped {
        request: app.group_request,
        pr_key: pr_ref().key(),
        tab: Tab::Changes,
        result: Ok(Vec::new()),
    });
    assert!(matches!(app.screen, Screen::Loading(_)));
}

#[test]
fn saved_groups_show_when_asked_for_after_the_same_pr_opens_again() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    let mut app = self::app(&dir);
    open(&mut app);
    assert_eq!(group_names(&app), Vec::<String>::new());
    assert_eq!(
        press(&mut app, KeyCode::Char('g')),
        Vec::new(),
        "no call to the AI"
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
    let groups = review(&app).groups().unwrap();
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
        Store::new(dir.path().into())
            .load_groups(&pr_ref().key())
            .tabs
            .get(&Tab::Changes),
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
    assert!(app.status.starts_with("cannot read"), "{}", app.status);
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
    assert_eq!(*review(&app).collapsed_rows(), HashSet::new());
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
    assert_eq!(review(&app).collapsed_rows().len(), 1, "only the group");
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
    assert_eq!(review(&app).groups(), None, "not asked for");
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
        tab: Tab::Changes,
        result: Ok(groups_reply()),
    });
    assert_eq!(review(&app).groups(), None);
    assert_eq!(review(&app).running_grouping, Some(Tab::Changes));
    let saved = Store::new(dir.path().into()).load_groups("other/repo#1");
    assert_eq!(saved.tabs.get(&Tab::Changes), Some(&groups_reply()));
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
    assert_eq!(review(&app).groups(), None, "opens ungrouped");
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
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
    assert_eq!(review(&app).running_grouping, Some(Tab::Changes));
    app.handle_message(answer);
    assert_eq!(review(&app).running_grouping, None);
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(saved.tabs.get(&Tab::Changes), Some(&groups_reply()));
}

#[test]
fn a_crashed_grouping_stops_running_and_says_so() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Err(crate::worker::TASK_CRASHED.to_string())));
    assert_eq!(review(&app).running_grouping, None);
    assert_eq!(app.status, crate::worker::TASK_CRASHED);
}

#[test]
fn groups_matching_no_file_are_neither_shown_nor_saved() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(vec![group("Ghosts", &["ghost.rs"])])));
    assert_eq!(review(&app).groups(), None);
    assert_eq!(app.status, NO_MATCHING_GROUPS);
    assert_eq!(
        Store::new(dir.path().into())
            .load_groups(&pr_ref().key())
            .tabs
            .get(&Tab::Changes),
        None
    );
    let effects = press(&mut app, KeyCode::Char('g'));
    assert!(
        matches!(effects.as_slice(), [Effect::Group { .. }]),
        "asks again: {effects:?}"
    );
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
        saved.tabs.contains_key(&Tab::Changes),
        "saved: the PR was not on screen to check them against"
    );
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(review(&app).groups(), None, "not shown on open");
    let effects = press(&mut app, KeyCode::Char('g'));
    assert!(
        matches!(effects.as_slice(), [Effect::Group { .. }]),
        "asks the AI again: {effects:?}"
    );
}

#[test]
fn nothing_to_group_does_not_call_the_ai() {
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
    assert_eq!(review(&app).running_grouping, None);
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
    assert_eq!(review(&app).groups(), None);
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
    assert_eq!(review(&app).collapsed_rows().len(), 1);
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(review(&app).groups().map(<[_]>::len), Some(2));
    review_mut(&mut app).shown_groups.remove(&Tab::Changes);
    review_mut(&mut app).running_grouping = Some(Tab::Changes);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(review(&app).running_grouping, Some(Tab::Changes));
}

#[test]
fn capital_g_replaces_the_groups_saved_and_shown() {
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
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(
        group_names(&app),
        ["New", "Ungrouped"],
        "the new groups are saved"
    );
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
    assert_eq!(review(&app).running_grouping, None);
    app.handle_message(cancelled);
    assert_eq!(review(&app).groups(), None);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(saved.tabs.get(&Tab::Changes), Some(&groups_reply()));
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
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('G'));
    let latest = grouped(&app, Ok(vec![group("Latest", &["src/a.rs"])]));
    app.handle_message(latest);
    app.handle_message(older);
    assert_eq!(group_names(&app), ["Latest", "Ungrouped"]);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(
        saved.tabs.get(&Tab::Changes),
        Some(&vec![group("Latest", &["src/a.rs"])])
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
    assert_eq!(review(&app).groups(), None);
    assert_eq!(
        review(&app).running_grouping,
        Some(Tab::Changes),
        "still waits for the latest"
    );
    assert_eq!(
        Store::new(dir.path().into())
            .load_groups(&pr_ref().key())
            .tabs
            .get(&Tab::Changes),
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
    assert_eq!(review(&app).groups(), None);
    assert_eq!(review(&app).running_grouping, Some(Tab::Changes));
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(saved.tabs.get(&Tab::Changes), Some(&groups_reply()));
}

/// The tab and paths of the one grouping asked for.
fn asked(effects: &[Effect]) -> (Tab, Vec<&str>) {
    let [Effect::Group { tab, files, .. }] = effects else {
        panic!("{effects:?}");
    };
    (*tab, files.iter().map(|(path, _)| path.as_str()).collect())
}

/// Opens the sample PR with groups "A" saved for Changes and "T" for Unit.
fn open_with_saved_tabs(dir: &TempDir) -> App {
    let store = Store::new(dir.path().into());
    let key = pr_ref().key();
    store
        .save_groups(&key, Tab::Changes, &[group("A", &["src/a.rs"])])
        .unwrap();
    store
        .save_groups(&key, Tab::Unit, &[group("T", &["src/a_test.go"])])
        .unwrap();
    let mut app = app(dir);
    open(&mut app);
    app
}

#[test]
fn opening_a_pr_shows_no_groups_and_asks_for_none() {
    let dir = TempDir::new();
    // `open` fails on any effect other than the no-op checks.
    let app = open_with_saved_tabs(&dir);
    assert!(review(&app).shown_groups.is_empty());
    assert_eq!(review(&app).running_grouping, None);
}

#[test]
fn an_answer_for_another_tab_keeps_the_view() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('2'));
    let state = review_mut(&mut app);
    state.selected = 1;
    state.diff_scroll.line = 1;
    app.handle_message(grouped(&app, Ok(groups_reply())));
    let state = review(&app);
    assert_eq!((state.selected, state.diff_scroll.line), (1, 1));
    assert_eq!(state.running_grouping, None);
    assert_eq!(state.groups(), None);
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
}

#[test]
fn tab_groups_naming_only_files_of_another_tab_are_dropped() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let groups = vec![group("X", &["src/a_test.go"])];
    app.handle_message(grouped(&app, Ok(groups)));
    assert_eq!(review(&app).groups(), None);
    assert_eq!(app.status, NO_MATCHING_GROUPS);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(saved.tabs.get(&Tab::Changes), None);
}

#[test]
fn g_in_an_empty_tab_does_not_call_the_ai() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(app.status, NOTHING_TO_GROUP);
    assert_eq!(review(&app).running_grouping, None);
}

#[test]
fn refresh_keeps_groups_that_could_not_be_saved() {
    let dir = TempDir::new();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "").unwrap();
    let mut app = App::new(config(&[]), Store::new(blocker), true);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(grouped(&app, Ok(groups_reply())));
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
    press(&mut app, KeyCode::Char('G'));
    let newer = vec![group("New", &["src/a.rs"])];
    app.handle_message(grouped(&app, Ok(newer)));
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(group_names(&app), ["New", "Ungrouped"]);
}

#[test]
fn groups_changed_by_a_refresh_start_expanded() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let groups = vec![group("A", &["src/a.rs"]), group("B", &["src/b.rs"])];
    app.handle_message(grouped(&app, Ok(groups)));
    let collapsed = review_mut(&mut app).collapsed_rows_mut();
    collapsed.insert(Row::GroupHeading(1));
    let mut without_a = sample_pr();
    without_a.files.remove(0);
    app.handle_message(loaded(&app, Ok(without_a)));
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
    assert_eq!(*review(&app).collapsed_rows(), HashSet::new());
}

#[test]
fn both_keys_send_the_files_of_the_current_tab() {
    let changes = vec!["src/a.rs", "src/b.rs", "logo.png"];
    for (tab_key, tab, paths) in [
        ('1', Tab::Changes, changes),
        ('2', Tab::Unit, vec!["src/a_test.go"]),
    ] {
        for key in ['g', 'G'] {
            let dir = TempDir::new();
            let mut app = app(&dir);
            open(&mut app);
            press(&mut app, KeyCode::Char(tab_key));
            let effects = press(&mut app, KeyCode::Char(key));
            assert_eq!(asked(&effects), (tab, paths.clone()), "{tab_key} {key}");
            assert_eq!(review(&app).running_grouping, Some(tab), "{tab_key} {key}");
        }
    }
}

#[test]
fn both_keys_explain_why_they_do_nothing() {
    for key in ['g', 'G'] {
        let dir = TempDir::new();
        let mut app = app(&dir);
        open(&mut app);
        press(&mut app, KeyCode::Char(key));
        for (tab_key, want) in [
            ('1', GROUPING_RUNNING),
            ('2', GROUPING_RUNNING),
            ('5', NO_GROUPS_IN_NOOPS),
        ] {
            press(&mut app, KeyCode::Char(tab_key));
            assert_eq!(press(&mut app, KeyCode::Char(key)), Vec::new(), "{key}");
            assert_eq!(app.status, want, "{tab_key} {key}");
        }
        assert_eq!(review(&app).running_grouping, Some(Tab::Changes), "{key}");
    }
}

#[test]
fn g_shows_and_removes_only_the_groups_of_the_current_tab() {
    let dir = TempDir::new();
    let mut app = open_with_saved_tabs(&dir);
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(group_names(&app), ["A", "Ungrouped"]);
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(review(&app).groups(), None);
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(group_names(&app), ["T"]);
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(review(&app).groups(), None);
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(group_names(&app), ["A", "Ungrouped"]);
}

#[test]
fn capital_g_asks_again_even_when_the_saved_groups_are_not_shown() {
    let dir = TempDir::new();
    let mut app = open_with_saved_tabs(&dir);
    let effects = press(&mut app, KeyCode::Char('G'));
    assert_eq!(asked(&effects).0, Tab::Changes);
    app.handle_message(grouped(&app, Ok(groups_reply())));
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
}

#[test]
fn ungrouping_a_tab_keeps_the_grouping_of_another_tab_running() {
    let dir = TempDir::new();
    let mut app = open_with_saved_tabs(&dir);
    press(&mut app, KeyCode::Char('G'));
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(review(&app).groups(), None);
    assert_eq!(review(&app).running_grouping, Some(Tab::Changes));
}

#[test]
fn refresh_keeps_the_groups_of_every_tab() {
    let dir = TempDir::new();
    let mut app = open_with_saved_tabs(&dir);
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('1'));
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Enter);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(group_names(&app), ["A", "Ungrouped"]);
    assert_eq!(
        *review(&app).collapsed_rows(),
        HashSet::from([Row::GroupHeading(0)])
    );
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(group_names(&app), ["T"]);
}

#[test]
fn an_answer_for_a_tab_is_saved_after_another_tab_is_asked_for() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let changes_answer = grouped(&app, Ok(groups_reply()));
    press(&mut app, KeyCode::Esc);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Char('g'));
    app.handle_message(changes_answer);
    assert_eq!(review(&app).running_grouping, Some(Tab::Unit));
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(saved.tabs.get(&Tab::Changes), Some(&groups_reply()));
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
}

#[test]
fn a_cancelled_answer_is_dropped_after_another_tab_is_asked_for() {
    let dir = TempDir::new();
    let mut app = open_with_saved_tabs(&dir);
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('G'));
    let cancelled = grouped(&app, Ok(groups_reply()));
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Char('G'));
    app.handle_message(cancelled);
    let saved = Store::new(dir.path().into()).load_groups(&pr_ref().key());
    assert_eq!(
        saved.tabs.get(&Tab::Changes),
        Some(&vec![group("A", &["src/a.rs"])])
    );
}

#[test]
fn groups_saved_by_another_window_show_without_asking_the_ai() {
    let dir = TempDir::new();
    let mut other_window = app(&dir);
    open(&mut other_window);
    let mut app = app(&dir);
    open(&mut app);
    press(&mut other_window, KeyCode::Char('g'));
    let answer = grouped(&other_window, Ok(groups_reply()));
    other_window.handle_message(answer);
    assert_eq!(press(&mut app, KeyCode::Char('g')), Vec::new());
    assert_eq!(group_names(&app), ["B", "Ungrouped"]);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(group_names(&app), ["B", "Ungrouped"], "kept by a refresh");
}
