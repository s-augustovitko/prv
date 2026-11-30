use super::*;
use crate::github::PullRequest;

use ratatui::crossterm::event::KeyCode;

use crate::app::test_helpers::{
    app, check, listing, loaded, open, picker, picker_selected, press, review, review_mut,
    sample_pr,
};
use crate::app::{App, Effect, Focus, Loading, Screen};
use crate::config::Provider;
use crate::diff::FileContent;
use crate::github::{PrArg, PrListing, Source};
use crate::review::Tab;
use crate::store::{CachedCheck, ClefCache, Store};
use crate::test_support::{TempDir, config, file, pr_ref, pull_request, summary};
use crate::worker::WorkerMessage;

#[test]
fn new_app_uses_the_config_and_saved_cache() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    store
        .save_cache(&ClefCache::from([(
            "k".to_string(),
            CachedCheck {
                probability: 0.5,
                last_used: 0,
            },
        )]))
        .unwrap();
    let app = App::new(
        config(&[("OLLAMA_DEFAULT", "cloud"), ("OLLAMA_MODEL", "m")]),
        store,
    );
    assert!(matches!(app.screen, Screen::Loading(_)));
    assert_eq!(app.focus, Focus::Files);
    assert_eq!(app.provider, Provider::Cloud);
    assert_eq!(app.model(), "m");
    assert_eq!(app.cache.len(), 1);
}

#[test]
fn start_with_a_pr_opens_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    assert_eq!(
        app.start(Some(PrArg::Number(3))),
        [Effect::OpenPr {
            arg: PrArg::Number(3),
            request: app.pr_request
        }]
    );
    assert!(matches!(&app.screen, Screen::Loading(Loading::Pr)));
}

#[test]
fn start_without_a_pr_lists_prs() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    assert_eq!(app.start(None), [Effect::ListPrs]);
    assert!(matches!(&app.screen, Screen::Loading(Loading::PrList)));
}

#[test]
fn failed_loads_show_the_error() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Err("no pr".to_string())));
    assert!(matches!(&app.screen, Screen::Failed(error) if error == "no pr"));
    app.handle_message(WorkerMessage::PrList(Err("no list".to_string())));
    assert!(matches!(&app.screen, Screen::Failed(error) if error == "no list"));
}

#[test]
fn listed_prs_open_the_picker() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::PrList(Ok(listing(vec![summary(1)]))));
    assert_eq!(picker_selected(&app), 0);
    assert_eq!(app.status, "");
}

#[test]
fn no_listed_prs_says_so() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::PrList(Ok(listing(Vec::new()))));
    assert!(matches!(app.screen, Screen::Picker(_)));
    assert_eq!(app.status, NO_PRS);
}

#[test]
fn opening_a_pr_loads_its_marks() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char(' '));
    let mut app = self::app(&dir);
    open(&mut app);
    assert!(!review(&app).marks.is_empty());
}

#[test]
fn space_marks_the_file_and_saves_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char(' '));
    assert!(review(&app).is_reviewed(0, crate::review::MarkKind::Real));
    let saved = Store::new(dir.path().into()).load_marks(&pr_ref().key());
    assert_eq!(saved, review(&app).marks);
}

#[test]
fn space_on_nothing_saves_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    review_mut(&mut app).selected = 99;
    press(&mut app, KeyCode::Char(' '));
    assert!(!dir.path().join("marks").exists());
}

#[test]
fn failing_to_save_marks_shows_the_error() {
    let dir = TempDir::new();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "").unwrap();
    let mut app = App::new(config(&[]), Store::new(blocker));
    open(&mut app);
    press(&mut app, KeyCode::Char(' '));
    assert!(app.status.starts_with("cannot write"), "{}", app.status);
}

#[test]
fn shutdown_saves_the_cache() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let jobs = open(&mut app);
    check(&mut app, &jobs[0], Ok(0.5));
    app.shutdown();
    assert_eq!(Store::new(dir.path().into()).load_cache().len(), 1);
}

#[test]
fn failing_to_save_the_cache_shows_the_error() {
    let dir = TempDir::new();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "").unwrap();
    let mut app = App::new(config(&[]), Store::new(blocker));
    app.shutdown();
    assert!(app.status.starts_with("cannot write"), "{}", app.status);
}

#[test]
fn failed_refresh_keeps_the_review_and_shows_the_error() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('r'));
    app.handle_message(loaded(&app, Err("network down".to_string())));
    assert!(matches!(app.screen, Screen::Review(_)));
    assert_eq!(app.status, "network down");
}

#[test]
fn opening_another_pr_starts_on_the_file_list() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    app.focus = Focus::Diff;
    let mut other = sample_pr();
    other.source = Source::Pr(summary(8).pr);
    app.handle_message(loaded(&app, Ok(other)));
    assert_eq!(app.focus, Focus::Files);
    assert_eq!(review(&app).tab, Tab::Changes);
}

#[test]
fn a_late_refresh_does_not_replace_another_pr() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('r'));
    let stale_request = app.pr_request;
    press(&mut app, KeyCode::Esc);
    app.handle_message(WorkerMessage::PrList(Ok(listing(vec![summary(8)]))));
    press(&mut app, KeyCode::Enter);
    let mut other = sample_pr();
    other.source = Source::Pr(summary(8).pr);
    app.handle_message(loaded(&app, Ok(other)));
    app.handle_message(WorkerMessage::PrLoaded {
        request: stale_request,
        result: Ok(sample_pr()),
    });
    assert_eq!(review(&app).pr().source, Source::Pr(summary(8).pr));
}

#[test]
fn a_late_refresh_after_going_back_is_dropped() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open(&mut app);
    press(&mut app, KeyCode::Char('r'));
    let stale_request = app.pr_request;
    press(&mut app, KeyCode::Esc);
    for result in [Ok(sample_pr()), Err("timeout".to_string())] {
        app.handle_message(WorkerMessage::PrLoaded {
            request: stale_request,
            result,
        });
        assert!(matches!(&app.screen, Screen::Loading(Loading::PrList)));
    }
}

#[test]
fn only_changed_marks_are_saved_so_other_windows_keep_theirs() {
    let dir = TempDir::new();
    let mut first = app(&dir);
    let mut second = app(&dir);
    open(&mut first);
    open(&mut second);
    press(&mut first, KeyCode::Char(' '));
    press(&mut second, KeyCode::Down);
    press(&mut second, KeyCode::Char(' '));
    let saved = Store::new(dir.path().into()).load_marks(&pr_ref().key());
    assert_eq!(saved.len(), 2, "{saved:?}");
}

#[test]
fn a_partial_pr_list_says_what_is_missing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::PrList(Ok(PrListing {
        prs: vec![summary(1)],
        failed_search: Some("rate limited".to_string()),
        limit_reached: false,
    })));
    assert_eq!(app.status, "Some PRs may be missing: rate limited");
    assert_eq!(picker(&app).prs.len(), 1);
}

#[test]
fn the_file_list_scrolls_to_follow_the_selection() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let many: Vec<_> = (0..20)
        .map(|index| file(&format!("f{index:02}.png"), FileContent::Binary))
        .collect();
    app.handle_message(loaded(&app, Ok(pull_request(many))));
    app.resize(60, 14);
    for _ in 0..10 {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(review(&app).selected, 10);
    assert_eq!(
        review(&app).list_offset,
        3,
        "8 rows fit, so row 10 is the last shown"
    );
    press(&mut app, KeyCode::Home);
    assert_eq!(review(&app).list_offset, 0);
    press(&mut app, KeyCode::End);
    app.resize(60, 24);
    assert_eq!(
        review(&app).list_offset,
        2,
        "a taller terminal shows more rows"
    );
}

#[test]
fn the_picker_scrolls_to_follow_the_selection() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.resize(60, 8);
    app.handle_message(WorkerMessage::PrList(Ok(listing(
        (1..=10).map(summary).collect(),
    ))));
    for _ in 0..9 {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(picker(&app).list_offset, 9 + 1 - 3, "3 rows fit");
}

#[test]
fn a_full_search_says_the_list_may_be_cut() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(WorkerMessage::PrList(Ok(PrListing {
        prs: Vec::new(),
        failed_search: Some("rate limited".to_string()),
        limit_reached: true,
    })));
    assert_eq!(
        app.status,
        "Some PRs may be missing: rate limited  Only the first 100 PRs of each search are listed"
    );
}

fn local_changes(root: &str) -> PullRequest {
    let mut changes = sample_pr();
    changes.source = Source::Local(root.to_string());
    changes
}

#[test]
fn starting_with_a_dot_reads_local_changes() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let effects = app.start(Some(PrArg::Local));
    assert!(matches!(
        effects.as_slice(),
        [Effect::OpenPr {
            arg: PrArg::Local,
            ..
        }]
    ));
    assert!(matches!(app.screen, Screen::Loading(Loading::Local)));
}

#[test]
fn local_marks_are_kept_per_repository() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(local_changes("/home/me/prv"))));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' '));
    let store = Store::new(dir.path().into());
    assert_eq!(store.load_marks("local:/home/me/prv").len(), 1);
    assert_eq!(store.load_marks(&pr_ref().key()).len(), 0);
}

#[test]
fn a_notice_is_shown_when_the_review_opens() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let mut changes = local_changes("/repo");
    changes.notice = Some("Untracked files listed without their content: 3".to_string());
    app.handle_message(loaded(&app, Ok(changes)));
    assert_eq!(
        app.status,
        "Untracked files listed without their content: 3"
    );
}
