use super::*;
use std::sync::Arc;

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::app::test_helpers::{
    app, check, loaded, open, open_job, press, press_with, review, review_mut, sample_pr,
};
use crate::app::{App, Effect, Loading, Screen};
use crate::config::Provider;
use crate::store::{CachedCheck, ClefCache, Store, cache_key};
use crate::test_support::{TempDir, config, file_with_hunks, hunk, pull_request};
use crate::verdict::Verdict;

#[test]
fn opening_a_pr_checks_every_hunk() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    let [Effect::CheckHunks { provider, jobs }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(*provider, Provider::Local);
    let indexes: Vec<(usize, usize)> = jobs
        .iter()
        .map(|job| (job.file_index, job.hunk_index))
        .collect();
    assert_eq!(indexes, [(0, 0), (0, 1), (1, 0), (3, 0)]);
    assert_eq!(jobs[0].hunk_text, "@@ -1 +1 @@\n-a\n+b");
    assert!(jobs.iter().all(|job| job.generation == 1));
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
        config(&[("OLLAMA_DEFAULT", "cloud")]),
        Store::new(dir.path().into()),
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
    let cloud = config(&[("OLLAMA_DEFAULT", "cloud"), ("OLLAMA_API_KEY", "k")]);
    let mut app = App::new(cloud, Store::new(dir.path().into()));
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    assert!(matches!(
        effects.as_slice(),
        [Effect::CheckHunks {
            provider: Provider::Cloud,
            ..
        }]
    ));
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
fn c_switches_provider_and_checks_again() {
    let dir = TempDir::new();
    let mut app = App::new(
        config(&[("OLLAMA_API_KEY", "k")]),
        Store::new(dir.path().into()),
    );
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Ok(0.5));
    app.status = "old".to_string();
    let effects = press(&mut app, KeyCode::Char('c'));
    assert_eq!(app.provider, Provider::Cloud);
    assert_eq!(app.status, "");
    let [Effect::CheckHunks { provider, jobs }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(*provider, Provider::Cloud);
    assert_eq!(jobs.len(), 4);
    assert!(jobs.iter().all(|job| job.generation == 2));
    assert_eq!(Store::new(dir.path().into()).load_cache().len(), 1);
    let effects = press(&mut app, KeyCode::Char('c'));
    assert!(matches!(effects.as_slice(), [Effect::CheckHunks { jobs, .. }] if jobs.len() == 3));
    assert_eq!(
        review(&app).verdicts[0][0],
        Verdict::Real,
        "cached for local"
    );
}

#[test]
fn switching_to_cloud_without_a_key_reports_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    assert_eq!(press(&mut app, KeyCode::Char('c')), Vec::new());
    assert_eq!(app.status, EMPTY_API_KEY);
}

#[test]
fn switching_provider_outside_a_review_only_toggles() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    assert_eq!(app.switch_provider(), Vec::new());
    assert_eq!(app.provider, Provider::Cloud);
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
    let mut app = App::new(config(&[]), Store::new(dir.path().into()));
    for job in &open(&mut app) {
        check(&mut app, job, Ok(0.5));
    }
    let old: ClefCache = app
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
    let mut app = App::new(config(&[]), Store::new(dir.path().into()));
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
        config(&[("OLLAMA_DEFAULT", "cloud")]),
        Store::new(dir.path().into()),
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
    let key = cache_key(
        app.config.host(app.provider),
        &app.config.model,
        "src/a.rs",
        &hunk,
    );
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
    let mut app = App::new(thresholds, Store::new(dir.path().into()));
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Ok(0.85));
    check(&mut app, &jobs[1], Ok(0.75));
    assert_eq!(review(&app).verdicts[0][0], Verdict::NoOp);
    assert_eq!(review(&app).verdicts[0][1], Verdict::NoOpWithWarning);
    app.shutdown();
    let mut app = App::new(config(&[]), Store::new(dir.path().into()));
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

#[test]
fn local_and_cloud_checks_have_their_own_limit() {
    let dir = TempDir::new();
    let app = app(&dir);
    assert!(Arc::ptr_eq(
        app.check_slots(Provider::Local),
        app.check_slots(Provider::Local)
    ));
    assert!(!Arc::ptr_eq(
        app.check_slots(Provider::Local),
        app.check_slots(Provider::Cloud)
    ));
}
