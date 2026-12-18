use super::*;

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::app::test_helpers::{
    app, check, loaded, local_changes, open, open_job, press, press_with, review, review_mut,
    sample_pr,
};
use crate::app::{App, Effect, Loading, Screen};
use crate::diff::StagedSplit;
use crate::review::{DiffLine, Row, Stage};
use crate::store::{CachedCheck, CheckCache, Store, cache_key};
use crate::test_support::{TempDir, config, file_with_hunks, hunk, pull_request};
use crate::verdict::Verdict;

#[test]
fn opening_a_pr_checks_every_hunk() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    let [Effect::CheckHunks { jobs }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    let indexes: Vec<(usize, usize)> = jobs
        .iter()
        .map(|job| (job.file_index, job.hunk_index))
        .collect();
    assert_eq!(indexes, [(0, 0), (0, 1), (1, 0), (3, 0)]);
    assert_eq!(jobs[0].hunk_text, "@@ -1 +1 @@\n-a\n+b");
    let generations: Vec<u64> = jobs.iter().map(|job| job.generation).collect();
    assert_eq!(generations, [1, 1, 1, 1]);
    assert_eq!(review(&app).checking_progress(), (0, 4));
}

#[test]
fn opening_a_fully_cached_pr_asks_for_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    for job in &jobs {
        check(&mut app, job, Ok(0.0));
    }
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(effects, Vec::new());
    assert_eq!(review(&app).checking_progress(), (4, 4));
}

#[test]
fn cloud_without_api_key_leaves_hunks_unchecked() {
    let dir = TempDir::new();
    let mut app = App::new(
        config(&[("DECISION_DEFAULT", "cloud")]),
        Store::new(dir.path().into()),
        true,
    );
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(effects, Vec::new());
    assert_eq!(app.status, EMPTY_API_KEY);
    assert_eq!(
        review(&app).verdicts[0][0],
        Verdict::Unchecked(EMPTY_API_KEY.to_string())
    );
}

#[test]
fn cloud_with_api_key_checks_hunks() {
    let dir = TempDir::new();
    let cloud = config(&[("DECISION_DEFAULT", "cloud"), ("DECISION_API_KEY", "k")]);
    let mut app = App::new(cloud, Store::new(dir.path().into()), true);
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    assert!(matches!(effects.as_slice(), [Effect::CheckHunks { .. }]));
}

#[test]
fn other_check_providers_do_not_need_the_decision_cloud_key() {
    let dir = TempDir::new();
    for provider in [
        &[("CHECK_PROVIDER", "claude")][..],
        &[
            ("CHECK_PROVIDER", "openai"),
            ("CHECK_URL", "http://x/v1"),
            ("CHECK_MODEL", "m"),
        ],
    ] {
        let mut pairs = vec![("DECISION_DEFAULT", "cloud")];
        pairs.extend_from_slice(provider);
        let mut app = App::new(config(&pairs), Store::new(dir.path().into()), true);
        let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
        assert!(
            matches!(effects.as_slice(), [Effect::CheckHunks { .. }]),
            "{provider:?}: {effects:?}"
        );
        assert_eq!(app.status, "", "{provider:?}");
    }
}

#[test]
fn each_check_provider_and_model_has_its_own_cached_answers() {
    let openai = |model: &'static str| {
        config(&[
            ("CHECK_PROVIDER", "openai"),
            ("CHECK_URL", "http://x/v1"),
            ("CHECK_MODEL", model),
        ])
    };
    let checkers = [
        checker(&config(&[])),
        checker(&config(&[("DECISION_MODEL", "other")])),
        checker(&config(&[("CHECK_PROVIDER", "claude")])),
        checker(&openai("a")),
        checker(&openai("b")),
    ];
    for (index, one) in checkers.iter().enumerate() {
        for other in &checkers[index + 1..] {
            assert_ne!(one, other);
        }
    }
    assert_eq!(checkers[0].question_hash, decision_question_hash());
    assert_eq!(checkers[3].host, "http://x/v1");
    assert_eq!(checkers[3].question_hash, chat_question_hash());
}

#[test]
fn answers_cached_for_one_provider_are_not_used_by_another() {
    let dir = TempDir::new();
    let mut decision = app(&dir);
    for job in &open(&mut decision) {
        check(&mut decision, job, Ok(0.0));
    }
    decision.shutdown();
    let claude = config(&[("CHECK_PROVIDER", "claude")]);
    let mut app = App::new(claude, Store::new(dir.path().into()), true);
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    assert!(
        matches!(effects.as_slice(), [Effect::CheckHunks { jobs }] if jobs.len() == 4),
        "{effects:?}"
    );
}

#[test]
fn huge_hunks_are_not_checked() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let big = "+".repeat(MAX_HUNK_BYTES);
    let pr = pull_request(vec![file_with_hunks(
        "a.rs",
        vec![hunk("@@ -1 +1 @@", &[&big])],
    )]);
    let effects = app.handle_message(loaded(&app, Ok(pr)));
    assert_eq!(effects, Vec::new());
    assert_eq!(
        review(&app).verdicts[0][0],
        Verdict::Unchecked(HUNK_TOO_LARGE.to_string())
    );
}

#[test]
fn checked_hunk_gets_its_verdict_and_is_cached() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    check(&mut app, &jobs[1], Ok(0.97));
    assert_eq!(review(&app).verdicts[0][1], Verdict::NoOp);
    assert_eq!(app.cache.len(), 1);
    assert!(Store::new(dir.path().into()).load_cache().is_empty());
}

#[test]
fn cache_is_saved_when_all_hunks_are_checked() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    for job in &open(&mut app) {
        check(&mut app, job, Ok(0.5));
    }
    assert_eq!(Store::new(dir.path().into()).load_cache().len(), 4);
}

#[test]
fn a_check_error_is_added_to_the_result_of_a_git_command() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    app.status = "Pushed".to_string();
    check(&mut app, &jobs[0], Err("Ollama down".to_string()));
    assert_eq!(app.status, "Pushed  Ollama down");
}

#[test]
fn a_check_error_replaces_refreshing_so_the_refresh_still_clears_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    press(&mut app, KeyCode::Char('r'));
    check(&mut app, &jobs[0], Err("Ollama down".to_string()));
    assert_eq!(app.status, "Ollama down");
}

#[test]
fn the_same_check_error_is_shown_once() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Err("Ollama down".to_string()));
    check(&mut app, &jobs[1], Err("Ollama down".to_string()));
    assert_eq!(app.status, "Ollama down");
}

#[test]
fn failed_check_is_unchecked_and_shown() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Err("Ollama down".to_string()));
    assert_eq!(
        review(&app).verdicts[0][0],
        Verdict::Unchecked("Ollama down".to_string())
    );
    assert_eq!(app.status, "Ollama down");
    assert!(app.cache.is_empty());
}

#[test]
fn invalid_probability_is_unchecked_and_not_cached() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Ok(7.0));
    assert!(matches!(review(&app).verdicts[0][0], Verdict::Unchecked(_)));
    assert!(app.cache.is_empty());
}

#[test]
fn stale_or_unknown_checks_are_cached_but_not_shown() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let mut job = open(&mut app)[0].clone();
    job.generation = 0;
    check(&mut app, &job, Ok(0.0));
    assert!(
        app.cache.contains_key(&job.cache_key),
        "a stale answer is still cached"
    );
    job.generation = 1;
    job.file_index = 99;
    check(&mut app, &job, Ok(0.0));
    job.file_index = 2;
    check(&mut app, &job, Ok(0.0));
    assert_eq!(review(&app).checking_progress(), (0, 4));
    app.screen = Screen::Loading(Loading::PrList);
    check(&mut app, &open_job(), Ok(0.5));
    assert!(matches!(app.screen, Screen::Loading(Loading::PrList)));
    assert_eq!(app.cache["key"].probability, 0.5);
}

#[test]
fn marking_while_checking_survives_the_results() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    press(&mut app, KeyCode::Char(' '));
    check(&mut app, &jobs[1], Ok(0.99));
    check(&mut app, &jobs[0], Ok(0.1));
    assert!(review(&app).is_reviewed(0, crate::review::MarkKind::Real));
}

#[test]
fn opening_a_pr_refreshes_its_cached_answers() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().into());
    let mut app = App::new(config(&[]), Store::new(dir.path().into()), true);
    for job in &open(&mut app) {
        check(&mut app, job, Ok(0.5));
    }
    let old: CheckCache = app
        .cache
        .iter()
        .map(|(key, check)| {
            (
                key.clone(),
                CachedCheck {
                    last_used: 1,
                    ..*check
                },
            )
        })
        .collect();
    store.save_cache(&old).unwrap();
    let mut app = App::new(config(&[]), Store::new(dir.path().into()), true);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert!(app.cache.values().all(|check| check.last_used > 1));
}

#[test]
fn the_diff_stays_put_while_checks_finish() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    press(&mut app, KeyCode::Char('l'));
    review_mut(&mut app).diff_scroll = 5;
    let top = review(&app).diff_layout()[5];
    check(&mut app, &jobs[0], Ok(0.1));
    let state = review(&app);
    assert_eq!(
        state.diff_layout()[state.diff_scroll],
        top,
        "the marker above went away"
    );
    assert_eq!(state.diff_scroll, 4);
}

/// Opens the sample as local changes with `src/a.rs` and `src/b.rs` partly staged; the one
/// change of `src/b.rs` is half staged, so its marker shows in both sections.
fn open_partly_staged(app: &mut App) -> Vec<HunkJob> {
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

/// Selects the row `row` and scrolls the diff so `line` is at the top.
fn scroll_to(app: &mut App, row: &Row, line: DiffLine) {
    let state = review_mut(app);
    state.selected = state.rows().iter().position(|each| each == row).unwrap();
    state.diff_scroll = state
        .diff_layout()
        .iter()
        .position(|&each| each == line)
        .unwrap();
}

fn top_line(app: &App) -> DiffLine {
    let state = review(app);
    state.diff_layout()[state.diff_scroll]
}

#[test]
fn the_diff_stays_on_a_note_shown_under_both_sections_while_checks_finish() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open_partly_staged(&mut app);
    let staged_note = DiffLine::StageMarker(1, Stage::Staged, 0, 0);
    scroll_to(&mut app, &Row::File(1), staged_note);
    check(&mut app, &jobs[0], Ok(0.1));
    assert_eq!(top_line(&app), staged_note);
}

#[test]
fn the_diff_stays_on_the_second_file_of_a_folder_while_checks_finish() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open_partly_staged(&mut app);
    let folder = Row::Folder {
        group: None,
        path: "src".to_string(),
    };
    let title = DiffLine::StageTitle(1, Stage::Unstaged);
    scroll_to(&mut app, &folder, title);
    check(&mut app, &jobs[2], Ok(0.1));
    assert_eq!(top_line(&app), title);
    check(&mut app, &jobs[0], Ok(0.99));
    check(&mut app, &jobs[1], Ok(0.99));
    assert_eq!(review(&app).selected_files(), [1], "src/a.rs left the tab");
    assert_eq!(top_line(&app), title);
}

#[test]
fn shift_r_checks_only_the_unchecked_hunks_again() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Err("Ollama down".to_string()));
    for job in &jobs[1..] {
        check(&mut app, job, Ok(0.1));
    }
    let effects = press_with(&mut app, KeyCode::Char('R'), KeyModifiers::SHIFT);
    let [Effect::CheckHunks { jobs: retried, .. }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(retried.len(), 1);
    assert_eq!((retried[0].file_index, retried[0].hunk_index), (0, 0));
    assert_eq!(retried[0].generation, 1, "the current generation");
    assert_eq!(review(&app).verdicts[0][0], Verdict::Checking);
    assert_eq!(review(&app).verdicts[1][0], Verdict::Real, "untouched");
    check(&mut app, &retried[0], Ok(0.99));
    assert_eq!(review(&app).verdicts[0][0], Verdict::NoOp);
}

#[test]
fn shift_r_waits_for_running_checks() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Err("Ollama down".to_string()));
    assert_eq!(press(&mut app, KeyCode::Char('R')), Vec::new());
    assert_eq!(app.status, WAIT_FOR_CHECKS);
    assert_eq!(
        review(&app).verdicts[0][0],
        Verdict::Unchecked("Ollama down".to_string())
    );
}

#[test]
fn shift_r_with_nothing_to_retry_says_so() {
    let dir = TempDir::new();
    let mut app = App::new(
        config(&[("DECISION_DEFAULT", "cloud")]),
        Store::new(dir.path().into()),
        true,
    );
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(press(&mut app, KeyCode::Char('R')), Vec::new());
    assert_eq!(
        app.status, NOTHING_TO_RETRY,
        "without an API key the cloud fails again"
    );
    app.screen = Screen::Loading(Loading::PrList);
    assert_eq!(app.retry_unchecked(), Vec::new());
}

#[test]
fn shift_r_uses_answers_already_in_the_cache() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Err("Ollama down".to_string()));
    for job in &jobs[1..] {
        check(&mut app, job, Ok(0.1));
    }
    let hunk = hunk("@@ -1 +1 @@", &["-a", "+b"]);
    let key = cache_key(&checker(&app.config), "src/a.rs", &hunk);
    let answer = CachedCheck {
        probability: 0.99,
        last_used: 1,
    };
    app.cache.insert(key.clone(), answer);
    assert_eq!(
        press(&mut app, KeyCode::Char('R')),
        Vec::new(),
        "nothing to ask Ollama"
    );
    assert_eq!(review(&app).verdicts[0][0], Verdict::NoOp);
    assert_eq!(app.status, "");
    assert!(
        app.cache[&key].last_used > 1,
        "the cached answer counts as used"
    );
}

#[test]
fn configured_thresholds_decide_the_verdicts() {
    let dir = TempDir::new();
    let thresholds = config(&[("NOOP_THRESHOLD", "80"), ("WARNING_THRESHOLD", "70")]);
    let mut app = App::new(thresholds, Store::new(dir.path().into()), true);
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Ok(0.85));
    check(&mut app, &jobs[1], Ok(0.75));
    assert_eq!(review(&app).verdicts[0][0], Verdict::NoOp);
    assert_eq!(review(&app).verdicts[0][1], Verdict::NoOpWithWarning);
    app.shutdown();
    let mut app = App::new(config(&[]), Store::new(dir.path().into()), true);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(
        review(&app).verdicts[0],
        [Verdict::Real, Verdict::Real],
        "cached answers use the thresholds of this run"
    );
}

#[test]
fn a_stale_answer_is_still_cached() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    press(&mut app, KeyCode::Char('r'));
    app.handle_message(loaded(&app, Ok(sample_pr())));
    check(&mut app, &jobs[0], Ok(0.99));
    assert_eq!(
        review(&app).verdicts[0][0],
        Verdict::Checking,
        "not shown: it is stale"
    );
    assert_eq!(app.cache[&jobs[0].cache_key].probability, 0.99);
    check(&mut app, &jobs[1], Ok(7.0));
    assert!(
        !app.cache.contains_key(&jobs[1].cache_key),
        "invalid answers are not kept"
    );
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(
        review(&app).verdicts[0][0],
        Verdict::NoOp,
        "used on the next load"
    );
}

/// Opens `sample_pr`, the first hunk's check fails and the others pass.
fn open_with_a_failed_check(app: &mut App) {
    let jobs = open(app);
    check(app, &jobs[0], Err("Ollama down".to_string()));
    for job in &jobs[1..] {
        check(app, job, Ok(0.1));
    }
    app.status.clear();
}

#[test]
fn a_reload_keeps_failed_hunks_unchecked_without_asking_again() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_with_a_failed_check(&mut app);
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(effects, Vec::new());
    assert_eq!(
        review(&app).verdicts[0][0],
        Verdict::Unchecked("Ollama down".to_string())
    );
    assert_eq!(app.status, "", "the error is not shown again");
    let effects = press_with(&mut app, KeyCode::Char('R'), KeyModifiers::SHIFT);
    assert!(matches!(effects.as_slice(), [Effect::CheckHunks { jobs, .. }] if jobs.len() == 1));
}

#[test]
fn a_reload_asks_about_a_failed_hunk_whose_content_changed() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_with_a_failed_check(&mut app);
    let mut changed = sample_pr();
    changed.files[0] = file_with_hunks(
        "src/a.rs",
        vec![
            hunk("@@ -1 +1 @@", &["-a", "+z"]),
            hunk("@@ -9 +9 @@", &["+c"]),
        ],
    );
    let effects = app.handle_message(loaded(&app, Ok(changed)));
    let [Effect::CheckHunks { jobs, .. }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(
        jobs.iter()
            .map(|job| (job.file_index, job.hunk_index))
            .collect::<Vec<_>>(),
        [(0, 0)]
    );
}

#[test]
fn opening_another_source_asks_about_failed_hunks_again() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_with_a_failed_check(&mut app);
    let mut other = sample_pr();
    other.source = Source::Local("/repo".to_string());
    let effects = app.handle_message(loaded(&app, Ok(other)));
    let [Effect::CheckHunks { jobs, .. }, Effect::WatchFiles { .. }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(jobs.len(), 1);
    assert_eq!(review(&app).verdicts[0][0], Verdict::Checking);
}
