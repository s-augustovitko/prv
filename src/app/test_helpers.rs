use std::collections::HashMap;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::App;
use crate::app::picker::PickerState;
use crate::app::screen::{Effect, Screen};
use crate::diff::{FileContent, StagedSplit};
use crate::github::PullRequest;
use crate::github::source::Source;
use crate::github::{PrListing, PrSummary};
use crate::grouping::Group;
use crate::layout::{review_areas, screen_areas};
use crate::review::{ReviewState, Tab};
use crate::store::Store;
use crate::test_support::{
    TempDir, config, file, file_with_hunks, group, hunk, pr_ref, pull_request, string_set, summary,
};
use crate::worker::{HunkJob, WorkerMessage};

pub(super) fn app(dir: &TempDir) -> App {
    App::new(config(&[]), Store::new(dir.path().to_path_buf()), true)
}

pub(super) fn app_without_gh(dir: &TempDir) -> App {
    App::new(config(&[]), Store::new(dir.path().to_path_buf()), false)
}

pub(super) fn press(app: &mut App, code: KeyCode) -> Vec<Effect> {
    app.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
}

pub(super) fn press_with(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> Vec<Effect> {
    app.handle_key(KeyEvent::new(code, modifiers))
}

/// The sample PR as local changes in `/repo`, with `staged` paths fully staged.
pub(super) fn local_changes(staged: &[&str]) -> PullRequest {
    let mut changes = sample_pr();
    changes.source = Source::Local("/repo".to_string());
    changes.staged = Some(string_set(staged));
    changes
}

pub(super) fn sample_pr() -> PullRequest {
    pull_request(vec![
        file_with_hunks(
            "src/a.rs",
            vec![
                hunk("@@ -1 +1 @@", &["-a", "+b"]),
                hunk("@@ -9 +9 @@", &["+c"]),
            ],
        ),
        file_with_hunks("src/b.rs", vec![hunk("@@ -1 +1 @@", &["+d"])]),
        file("logo.png", FileContent::Binary),
        file_with_hunks("src/a_test.go", vec![hunk("@@ -1 +1 @@", &["+t"])]),
    ])
}

/// Opens `sample_pr` and returns the hunk jobs it asked for.
pub(super) fn open(app: &mut App) -> Vec<HunkJob> {
    match app.handle_message(loaded(app, Ok(sample_pr()))).as_slice() {
        [Effect::CheckHunks { jobs, .. }] => jobs.clone(),
        effects => panic!("unexpected effects: {effects:?}"),
    }
}

/// A loaded PR, answering the latest request.
pub(super) fn loaded(app: &App, result: Result<PullRequest, String>) -> WorkerMessage {
    WorkerMessage::PrLoaded {
        request: app.pr_request,
        result: result.map(Box::new),
    }
}

pub(super) fn listing(prs: Vec<PrSummary>) -> PrListing {
    PrListing {
        prs,
        failed_search: None,
        limit_reached: false,
    }
}

/// The AI's answer to a grouping of the Changes tab asked for the open PR.
pub(super) fn grouped(app: &App, result: Result<Vec<Group>, String>) -> WorkerMessage {
    WorkerMessage::Grouped {
        request: app.group_request,
        pr_key: pr_ref().key(),
        tab: Tab::Changes,
        result,
    }
}

pub(super) fn review(app: &App) -> &ReviewState {
    match &app.screen {
        Screen::Review(state) => state,
        _ => panic!("not reviewing"),
    }
}

pub(super) fn review_mut(app: &mut App) -> &mut ReviewState {
    match &mut app.screen {
        Screen::Review(state) => state,
        _ => panic!("not reviewing"),
    }
}

pub(super) fn check(app: &mut App, job: &HunkJob, result: Result<f64, String>) {
    let effects = app.handle_message(WorkerMessage::HunkChecked {
        job: job.clone(),
        result,
    });
    assert_eq!(effects, Vec::new());
}

pub(super) fn picker_selected(app: &App) -> usize {
    match &app.screen {
        Screen::Picker(picker) => picker.selected,
        _ => panic!("not picking"),
    }
}

pub(super) fn open_job() -> HunkJob {
    HunkJob {
        generation: 1,
        file_index: 0,
        hunk_index: 0,
        path: "src/a.rs".to_string(),
        hunk_text: String::new(),
        cache_key: "key".to_string(),
    }
}

pub(super) fn groups_reply() -> Vec<Group> {
    vec![group("B", &["src/b.rs"])]
}

pub(super) fn group_names(app: &App) -> Vec<String> {
    review(app).groups().map_or_else(Vec::new, |groups| {
        groups.iter().map(|group| group.name.clone()).collect()
    })
}

/// A 60x14 terminal: the file list is columns 0-29 with rows from line 3, the diff
/// columns 30-59, and the tabs are on line 1.
pub(super) fn clickable(app: &mut App) {
    app.resize(60, 14);
}

pub(super) fn tab_column(app: &App, tab: usize) -> u16 {
    let body = screen_areas(app.size).body;
    review_areas(body, &review(app).tab_titles()).tab_titles[tab].x + 1
}

pub(super) fn picker(app: &App) -> &PickerState {
    match &app.screen {
        Screen::Picker(picker) => picker,
        _ => panic!("not picking"),
    }
}

pub(super) fn picking(app: &mut App) {
    let mut prs = vec![summary(1), summary(2), summary(12)];
    prs[2].title = "Fix Login".to_string();
    app.handle_message(WorkerMessage::PrList(Ok(listing(prs))));
}

pub(super) fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

pub(super) fn picker_mut(app: &mut App) -> &mut PickerState {
    match &mut app.screen {
        Screen::Picker(picker) => picker,
        _ => panic!("not picking"),
    }
}

/// Opens the sample as local changes with `src/a.rs` and `src/b.rs` partly staged; the one
/// change of `src/b.rs` is half staged, so its marker shows in both boxes.
pub(super) fn open_partly_staged(app: &mut App) -> Vec<HunkJob> {
    let mut changes = local_changes(&[]);
    let a_split = StagedSplit {
        staged: vec![hunk("@@ -1 +1 @@", &["-a", "+b"])],
        unstaged: vec![hunk("@@ -9 +9 @@", &["+c"])],
    };
    let b_split = StagedSplit {
        staged: vec![hunk("@@ -1 +1 @@", &["+d"])],
        unstaged: vec![hunk("@@ -1 +1 @@", &["+d"])],
    };
    changes.split_hunks = HashMap::from([
        ("src/a.rs".to_string(), a_split),
        ("src/b.rs".to_string(), b_split),
    ]);
    match app.handle_message(loaded(app, Ok(changes))).as_slice() {
        [Effect::CheckHunks { jobs }, Effect::WatchFiles { .. }] => jobs.clone(),
        effects => panic!("unexpected effects: {effects:?}"),
    }
}
