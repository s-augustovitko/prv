use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::app::screen::{Effect, Screen};
use crate::app::test_helpers::{
    app, app_without_gh, loaded, local_changes, press, press_with, review, review_mut, sample_pr,
    type_text,
};
use crate::app::{App, GH_NEEDED};
use crate::github::source::PrArg;
use crate::local::actions::GitAction;
use crate::local::watch::{Change, IndexStamp, index_stamp};
use crate::store::{Marks, Store};
use crate::test_support::{TempDir, pr_ref};
use crate::worker::WorkerMessage;

use super::{
    APPROVAL_CANCELLED, EMPTY_COMMIT_MESSAGE, LOCAL_ONLY, ONLY_PRS_APPROVE, WAIT_FOR_ACTION,
};

/// Opens local changes with `staged` paths and selects `src/a.rs`.
fn open_local(app: &mut App, staged: &[&str]) {
    app.handle_message(loaded(app, Ok(local_changes(staged))));
    press(app, KeyCode::Down);
    press(app, KeyCode::Down);
}

fn git(action: GitAction) -> Vec<Effect> {
    vec![Effect::Git {
        root: "/repo".to_string(),
        action,
    }]
}

fn is_reloading_local_changes(effects: &[Effect]) -> bool {
    matches!(
        effects,
        [Effect::OpenPr {
            arg: PrArg::Local,
            ..
        }]
    )
}

#[test]
fn space_stages_an_unstaged_local_file() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    let effects = press(&mut app, KeyCode::Char(' '));
    assert_eq!(effects, git(GitAction::Stage(vec!["src/a.rs".to_string()])));
    let store = Store::new(dir.path().into());
    assert_eq!(store.load_marks("local:/repo").unwrap().len(), 0);
}

#[test]
fn space_unstages_a_fully_staged_folder() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &["src/a.rs", "src/b.rs"]);
    press(&mut app, KeyCode::Up);
    let effects = press(&mut app, KeyCode::Char(' '));
    let paths = vec!["src/a.rs".to_string(), "src/b.rs".to_string()];
    assert_eq!(effects, git(GitAction::Unstage(paths)));
}

#[test]
fn space_on_the_partly_staged_root_stages_every_file_of_the_tab() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let all = ["src/a.rs", "src/b.rs", "logo.png"];
    app.handle_message(loaded(&app, Ok(local_changes(&["src/b.rs"]))));
    let effects = press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        effects,
        git(GitAction::Stage(all.map(String::from).to_vec()))
    );
}

#[test]
fn space_on_the_fully_staged_root_unstages_every_file_of_the_tab() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let all = ["src/a.rs", "src/b.rs", "logo.png"];
    app.handle_message(loaded(&app, Ok(local_changes(&all))));
    let effects = press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        effects,
        git(GitAction::Unstage(all.map(String::from).to_vec()))
    );
}

#[test]
fn space_in_a_pr_still_saves_a_mark() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Vec::new());
    let store = Store::new(dir.path().into());
    assert_eq!(store.load_marks(&pr_ref().key()).unwrap().len(), 1);
}

#[test]
fn git_keys_wait_for_the_running_command() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    for key in [' ', 'C', 'p', 'P'] {
        assert_eq!(
            press(&mut app, KeyCode::Char(key)),
            Vec::new(),
            "key {key:?}"
        );
        assert_eq!(app.status, WAIT_FOR_ACTION, "key {key:?}");
    }
    assert_eq!(app.commit_message, None);
}

#[test]
fn action_done_reloads_local_changes_and_shows_the_result() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    let effects = app.handle_message(WorkerMessage::ActionDone(Ok("Committed".to_string())));
    assert!(is_reloading_local_changes(&effects), "{effects:?}");
    assert_eq!(app.status, "Committed");
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert_eq!(press(&mut app, KeyCode::Char('p')), git(GitAction::Pull));
}

#[test]
fn next_unreviewed_in_local_changes_says_every_file_is_staged() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &["src/a.rs", "src/b.rs", "logo.png"]);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.status, "Every file in this tab is staged");
}

#[test]
fn git_keys_wait_until_the_reload_after_an_action_lands() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    // The file is staged now, but the reload that says so has not landed yet.
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Vec::new());
    assert_eq!(app.status, WAIT_FOR_ACTION);
    app.handle_message(loaded(&app, Ok(local_changes(&["src/a.rs"]))));
    assert_eq!(
        press(&mut app, KeyCode::Char(' ')),
        git(GitAction::Unstage(vec!["src/a.rs".to_string()]))
    );
}

#[test]
fn refresh_waits_for_a_running_git_command_and_its_reload() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(press(&mut app, KeyCode::Char('r')), Vec::new());
    assert_eq!(app.status, WAIT_FOR_ACTION);
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    assert_eq!(press(&mut app, KeyCode::Char('r')), Vec::new());
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert!(is_reloading_local_changes(&press(
        &mut app,
        KeyCode::Char('r')
    )));
}

#[test]
fn a_failed_reload_after_an_action_frees_the_keys() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char('p'));
    app.handle_message(WorkerMessage::ActionDone(Err("fatal: x".to_string())));
    app.handle_message(loaded(&app, Err("git broke".to_string())));
    assert_eq!(press(&mut app, KeyCode::Char('p')), git(GitAction::Pull));
}

#[test]
fn a_failed_action_shows_the_error_and_still_reloads() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char('p'));
    let effects = app.handle_message(WorkerMessage::ActionDone(Err("no remote".to_string())));
    assert!(is_reloading_local_changes(&effects), "{effects:?}");
    assert_eq!(app.status, "no remote");
}

#[test]
fn an_empty_result_keeps_the_status_and_a_pr_is_not_reloaded() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    app.status = "kept".to_string();
    let effects = app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    assert_eq!(effects, Vec::new());
    assert_eq!(app.status, "kept");
}

#[test]
fn commit_popup_types_a_message_and_commits_it() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char('C'));
    assert_eq!(app.commit_message, Some(String::new()));
    type_text(&mut app, " Fixq");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.commit_message, Some(" Fix".to_string()));
    let effects = press(&mut app, KeyCode::Enter);
    assert_eq!(effects, git(GitAction::Commit("Fix".to_string())));
    assert_eq!(app.commit_message, None);
}

#[test]
fn an_empty_commit_message_keeps_the_popup_open() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char('C'));
    type_text(&mut app, "  ");
    assert_eq!(press(&mut app, KeyCode::Enter), Vec::new());
    assert_eq!(app.status, EMPTY_COMMIT_MESSAGE);
    assert_eq!(app.commit_message, Some("  ".to_string()));
}

#[test]
fn esc_closes_the_commit_popup_without_committing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char('C'));
    type_text(&mut app, "Fix");
    assert_eq!(press(&mut app, KeyCode::Esc), Vec::new());
    assert_eq!(app.commit_message, None);
    assert!(matches!(app.screen, Screen::Review(_)));
}

#[test]
fn pull_and_push_keys_run_git() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    assert_eq!(press(&mut app, KeyCode::Char('p')), git(GitAction::Pull));
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert_eq!(press(&mut app, KeyCode::Char('P')), git(GitAction::Push));
}

#[test]
fn git_keys_in_a_pr_say_they_are_local_only() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    for key in ['C', 'p', 'P'] {
        assert_eq!(
            press(&mut app, KeyCode::Char(key)),
            Vec::new(),
            "key {key:?}"
        );
        assert_eq!(app.status, LOCAL_ONLY, "key {key:?}");
    }
    assert_eq!(app.commit_message, None);
}

#[test]
fn approve_asks_first_and_y_approves() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    assert_eq!(press(&mut app, KeyCode::Char('A')), Vec::new());
    assert_eq!(app.approve_prompt, Some(pr_ref()));
    assert_eq!(
        press(&mut app, KeyCode::Char('y')),
        vec![Effect::Approve(pr_ref())]
    );
    assert_eq!(app.approve_prompt, None);
}

#[test]
fn approve_waits_for_a_running_approval() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    press(&mut app, KeyCode::Char('A'));
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(press(&mut app, KeyCode::Char('A')), Vec::new());
    assert_eq!(app.approve_prompt, None);
    assert_eq!(app.status, WAIT_FOR_ACTION);
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    press(&mut app, KeyCode::Char('A'));
    assert_eq!(app.approve_prompt, Some(pr_ref()));
}

#[test]
fn approve_waits_for_a_running_git_command() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char('p'));
    app.handle_message(loaded(&app, Ok(sample_pr())));
    press(&mut app, KeyCode::Char('A'));
    assert_eq!(app.approve_prompt, None);
    assert_eq!(app.status, WAIT_FOR_ACTION);
}

#[test]
fn any_other_key_cancels_the_approval() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    press(&mut app, KeyCode::Char('A'));
    assert_eq!(press(&mut app, KeyCode::Char('q')), Vec::new());
    assert_eq!(app.approve_prompt, None);
    assert_eq!(app.status, APPROVAL_CANCELLED);
}

#[test]
fn approve_does_nothing_without_gh() {
    let dir = TempDir::new();
    let mut app = app_without_gh(&dir);
    open_local(&mut app, &[]);
    assert_eq!(press(&mut app, KeyCode::Char('A')), Vec::new());
    assert_eq!(app.approve_prompt, None);
    assert_eq!(app.status, "");
}

#[test]
fn approve_in_local_changes_says_only_prs() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    assert_eq!(press(&mut app, KeyCode::Char('A')), Vec::new());
    assert_eq!(app.approve_prompt, None);
    assert_eq!(app.status, ONLY_PRS_APPROVE);
}

#[test]
fn without_gh_the_pr_list_explains_gh_is_needed() {
    let dir = TempDir::new();
    let mut app = app_without_gh(&dir);
    assert_eq!(app.start(None), Vec::new());
    assert!(matches!(&app.screen, Screen::Failed(e) if e == GH_NEEDED));
    assert_eq!(app.start(Some(PrArg::Number(7))), Vec::new());
    assert!(matches!(&app.screen, Screen::Failed(e) if e == GH_NEEDED));
}

#[test]
fn without_gh_local_changes_still_open() {
    let dir = TempDir::new();
    let mut app = app_without_gh(&dir);
    let effects = app.start(Some(PrArg::Local));
    assert!(is_reloading_local_changes(&effects), "{effects:?}");
}

#[test]
fn ctrl_c_quits_from_the_commit_popup() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char('C'));
    let effects = press_with(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(effects, vec![Effect::Quit]);
}

#[test]
fn without_gh_esc_closes_prv_instead_of_going_to_the_pr_list() {
    let dir = TempDir::new();
    let mut app = app_without_gh(&dir);
    open_local(&mut app, &[]);
    assert_eq!(press(&mut app, KeyCode::Esc), vec![Effect::Quit]);
}

#[test]
fn without_gh_esc_still_clears_the_search_first() {
    let dir = TempDir::new();
    let mut app = app_without_gh(&dir);
    open_local(&mut app, &[]);
    review_mut(&mut app).search = "fn".to_string();
    assert_eq!(press(&mut app, KeyCode::Esc), Vec::new());
    assert_eq!(review(&app).search, "");
}

#[test]
fn without_gh_esc_on_the_error_screen_closes_prv() {
    let dir = TempDir::new();
    let mut app = app_without_gh(&dir);
    app.start(None);
    assert_eq!(press(&mut app, KeyCode::Esc), vec![Effect::Quit]);
}

#[test]
fn the_action_result_stays_over_the_notice_of_the_reload() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char('P'));
    app.handle_message(WorkerMessage::ActionDone(Ok("Pushed".to_string())));
    let mut changes = local_changes(&[]);
    changes.notice = Some("Untracked files listed without their content: 3".to_string());
    app.handle_message(loaded(&app, Ok(changes)));
    assert_eq!(app.status, "Pushed");
}

/// Types `message` into the commit popup and commits it.
fn commit(app: &mut App, message: &str) -> Vec<Effect> {
    press(app, KeyCode::Char('C'));
    type_text(app, message);
    press(app, KeyCode::Enter)
}

#[test]
fn quitting_waits_for_a_running_git_command_and_its_reload() {
    let dir = TempDir::new();
    let mut app = app_without_gh(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    let quit_keys = [
        (KeyCode::Char('q'), KeyModifiers::NONE),
        (KeyCode::Char('c'), KeyModifiers::CONTROL),
        (KeyCode::Esc, KeyModifiers::NONE),
    ];
    for (code, modifiers) in quit_keys {
        assert_eq!(
            press_with(&mut app, code, modifiers),
            Vec::new(),
            "key {code:?} with {modifiers:?}"
        );
        assert_eq!(
            app.status, WAIT_FOR_ACTION,
            "key {code:?} with {modifiers:?}"
        );
    }
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    assert_eq!(press(&mut app, KeyCode::Char('q')), Vec::new());
    assert_eq!(app.status, WAIT_FOR_ACTION);
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert_eq!(press(&mut app, KeyCode::Char('q')), vec![Effect::Quit]);
}

#[test]
fn esc_waits_for_the_reload_after_an_action_then_goes_back_to_the_list() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    assert_eq!(press(&mut app, KeyCode::Esc), Vec::new());
    assert_eq!(app.status, WAIT_FOR_ACTION);
    assert!(matches!(app.screen, Screen::Review(_)));
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert_eq!(press(&mut app, KeyCode::Esc), vec![Effect::ListPrs]);
    assert_eq!(press(&mut app, KeyCode::Char('q')), vec![Effect::Quit]);
}

#[test]
fn quitting_waits_for_a_running_approval() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    press(&mut app, KeyCode::Char('A'));
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(press(&mut app, KeyCode::Char('q')), Vec::new());
    assert_eq!(app.status, WAIT_FOR_ACTION);
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    assert_eq!(press(&mut app, KeyCode::Char('q')), vec![Effect::Quit]);
}

#[test]
fn a_failed_commit_reopens_the_popup_with_the_typed_message() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    assert_eq!(
        commit(&mut app, " Fix"),
        git(GitAction::Commit("Fix".to_string()))
    );
    assert_eq!(app.commit_message, None);
    let error = "error: gpg failed".to_string();
    app.handle_message(WorkerMessage::ActionDone(Err(error.clone())));
    assert_eq!(app.commit_message, Some(" Fix".to_string()));
    assert_eq!(app.status, error);
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert_eq!(app.commit_message, Some(" Fix".to_string()));
    assert_eq!(app.status, error);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.commit_message, None);
}

#[test]
fn a_successful_commit_does_not_reopen_the_popup() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    commit(&mut app, "Fix");
    app.handle_message(WorkerMessage::ActionDone(Ok("Committed".to_string())));
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert_eq!(app.commit_message, None);
    press(&mut app, KeyCode::Char('p'));
    app.handle_message(WorkerMessage::ActionDone(Err("fatal: x".to_string())));
    assert_eq!(
        app.commit_message, None,
        "a later failure is not the commit's"
    );
}

#[test]
fn a_reopened_commit_waits_for_the_reload_and_keeps_its_message() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    commit(&mut app, "Fix");
    app.handle_message(WorkerMessage::ActionDone(Err("error: x".to_string())));
    assert_eq!(press(&mut app, KeyCode::Enter), Vec::new());
    assert_eq!(app.status, WAIT_FOR_ACTION);
    assert_eq!(app.commit_message, Some("Fix".to_string()));
    let effects = press_with(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(effects, Vec::new(), "Ctrl-C in the popup waits too");
    app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        git(GitAction::Commit("Fix".to_string()))
    );
}

fn watches_files(effects: &[Effect]) -> bool {
    effects.contains(&Effect::WatchFiles {
        root: "/repo".to_string(),
    })
}

#[test]
fn opening_local_changes_watches_their_files_once() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let effects = app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert!(watches_files(&effects), "{effects:?}");
    let effects = app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    assert!(!watches_files(&effects), "{effects:?}");
}

#[test]
fn a_pr_is_never_watched() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let effects = app.handle_message(loaded(&app, Ok(sample_pr())));
    let watched: Vec<&Effect> = effects
        .iter()
        .filter(|effect| matches!(effect, Effect::WatchFiles { .. }))
        .collect();
    assert_eq!(watched, Vec::<&Effect>::new());
}

#[test]
fn changed_files_refresh_the_local_changes_quietly() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    let effects = app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Files)));
    assert!(is_reloading_local_changes(&effects), "{effects:?}");
    assert_eq!(app.status, "");
}

#[test]
fn changed_files_wait_for_a_running_git_command_without_a_message() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    let effects = app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Files)));
    assert_eq!(effects, Vec::new());
    assert_eq!(app.status, "");
}

#[test]
fn changed_files_outside_local_changes_do_nothing() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    app.handle_message(loaded(&app, Ok(sample_pr())));
    let effects = app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Files)));
    assert_eq!(effects, Vec::new());
}

#[test]
fn a_failed_watch_is_shown_in_the_status_bar() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    let error = "cannot watch /repo for changes: too many open files".to_string();
    let effects = app.handle_message(WorkerMessage::FilesChanged(Err(error.clone())));
    assert_eq!(effects, Vec::new());
    assert_eq!(app.status, error);
}

/// The stamp of a new file `name` in `dir`, standing in for git's index.
fn stamp_of(dir: &TempDir, name: &str) -> IndexStamp {
    let index = dir.path().join(name);
    std::fs::write(&index, name).unwrap();
    index_stamp(&index).unwrap()
}

/// Opens local changes loaded while git's index had `stamp`.
fn open_local_with_index(app: &mut App, stamp: IndexStamp) {
    let mut changes = local_changes(&[]);
    changes.index_stamp = Some(stamp);
    app.handle_message(loaded(app, Ok(changes)));
}

#[test]
fn an_index_change_prv_already_loaded_is_skipped() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    let stamp = stamp_of(&dir, "index");
    open_local_with_index(&mut app, stamp);
    let effects = app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Index(stamp))));
    assert_eq!(effects, Vec::new());
}

#[test]
fn an_index_change_after_the_load_refreshes() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local_with_index(&mut app, stamp_of(&dir, "index"));
    let newer = stamp_of(&dir, "index.new");
    let effects = app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Index(newer))));
    assert!(is_reloading_local_changes(&effects), "{effects:?}");
}

#[test]
fn an_index_change_refreshes_when_the_load_had_no_index() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    let stamp = stamp_of(&dir, "index");
    let effects = app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Index(stamp))));
    assert!(is_reloading_local_changes(&effects), "{effects:?}");
}

/// Whether `effects` ask for the local changes again.
fn reloads_local_changes(effects: &[Effect]) -> bool {
    effects.iter().any(|effect| {
        matches!(
            effect,
            Effect::OpenPr {
                arg: PrArg::Local,
                ..
            }
        )
    })
}

#[test]
fn a_file_change_during_a_git_command_refreshes_once_its_reload_lands() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    let effects = app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Files)));
    assert_eq!(effects, Vec::new());
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    let effects = app.handle_message(loaded(&app, Ok(local_changes(&["src/a.rs"]))));
    assert!(reloads_local_changes(&effects), "{effects:?}");
    let effects = app.handle_message(loaded(&app, Ok(local_changes(&["src/a.rs"]))));
    assert!(!reloads_local_changes(&effects), "only once: {effects:?}");
}

#[test]
fn prvs_own_index_change_during_its_git_command_is_skipped_after_the_reload() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    let stamp = stamp_of(&dir, "index");
    app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Index(stamp))));
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    let mut changes = local_changes(&["src/a.rs"]);
    changes.index_stamp = Some(stamp);
    let effects = app.handle_message(loaded(&app, Ok(changes)));
    assert!(!reloads_local_changes(&effects), "{effects:?}");
}

#[test]
fn a_file_change_wins_over_an_index_change_seen_during_the_same_git_command() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    press(&mut app, KeyCode::Char(' '));
    let stamp = stamp_of(&dir, "index");
    app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Files)));
    app.handle_message(WorkerMessage::FilesChanged(Ok(Change::Index(stamp))));
    app.handle_message(WorkerMessage::ActionDone(Ok(String::new())));
    let mut changes = local_changes(&["src/a.rs"]);
    changes.index_stamp = Some(stamp);
    let effects = app.handle_message(loaded(&app, Ok(changes)));
    assert!(reloads_local_changes(&effects), "{effects:?}");
}

#[test]
fn a_failed_watch_starts_again_on_the_next_load() {
    let dir = TempDir::new();
    let mut app = app(&dir);
    open_local(&mut app, &[]);
    app.handle_message(WorkerMessage::FilesChanged(Err(
        "no watches left".to_string()
    )));
    let effects = app.handle_message(loaded(&app, Ok(local_changes(&[]))));
    let watches = effects
        .iter()
        .filter(|effect| matches!(effect, Effect::WatchFiles { .. }))
        .count();
    assert_eq!(watches, 1, "{effects:?}");
}

#[test]
fn marks_that_cannot_be_read_do_not_hide_how_a_git_command_went() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    store.save_marks("local:/repo", &Marks::new()).unwrap();
    for entry in std::fs::read_dir(dir.path().join("marks")).unwrap() {
        std::fs::write(entry.unwrap().path(), "not json").unwrap();
    }
    let mut app = app(&dir);
    let message = loaded(&app, Ok(local_changes(&[])));
    app.handle_message(message);
    app.handle_message(WorkerMessage::ActionDone(Err("fatal: no upstream".into())));
    let message = loaded(&app, Ok(local_changes(&[])));
    app.handle_message(message);
    assert_eq!(app.status, "fatal: no upstream");
}
