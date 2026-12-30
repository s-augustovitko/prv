use std::sync::mpsc;
use std::time::Duration;

use super::*;
use crate::local::actions::GitAction;
use crate::review::Tab;
use crate::store::Store;
use crate::test_support::{self, FakeRunner, TempDir, git_effect};
use crate::worker::HunkJob;

const WAIT: Duration = Duration::from_secs(5);

struct Setup {
    _dir: TempDir,
    app: App,
    config: Config,
    runner: Arc<FakeRunner>,
    tx: Sender<WorkerMessage>,
    rx: mpsc::Receiver<WorkerMessage>,
}

impl Setup {
    fn new(replies: Vec<Result<&str, &str>>) -> Setup {
        let dir = TempDir::new();
        let config = test_support::config(&[]);
        let app = App::new(config.clone(), Store::new(dir.path().into()), true);
        let (tx, rx) = mpsc::channel();
        Setup {
            _dir: dir,
            app,
            config,
            runner: Arc::new(FakeRunner::new(replies)),
            tx,
            rx,
        }
    }

    fn execute_all(&self, effects: Vec<Effect>) -> bool {
        let runner: Arc<dyn CommandRunner> = Arc::clone(&self.runner) as Arc<dyn CommandRunner>;
        let context = EffectContext {
            config: self.config.clone(),
            runner,
            tx: self.tx.clone(),
        };
        effects
            .into_iter()
            .all(|effect| execute(effect, &self.app, &context))
    }

    fn message(&self) -> WorkerMessage {
        self.rx.recv_timeout(WAIT).unwrap()
    }
}

#[test]
fn quit_stops_before_later_effects() {
    let setup = Setup::new(Vec::new());
    assert!(!setup.execute_all(vec![Effect::Quit, Effect::ListPrs]));
    assert_eq!(setup.runner.args(), Vec::<Vec<String>>::new());
}

#[test]
fn no_effects_keep_running() {
    let setup = Setup::new(Vec::new());
    assert!(setup.execute_all(Vec::new()));
}

#[test]
fn list_prs_sends_the_pr_list() {
    let setup = Setup::new(vec![Ok("[]"), Ok("[]")]);
    assert!(setup.execute_all(vec![Effect::ListPrs]));
    assert!(
        matches!(setup.message(), WorkerMessage::PrList(Ok(listing)) if listing.prs.is_empty())
    );
}

#[test]
fn open_pr_sends_the_loaded_pr() {
    let setup = Setup::new(vec![Err("not found")]);
    assert!(setup.execute_all(vec![Effect::OpenPr {
        arg: PrArg::Number(1),
        request: 1
    }]));
    assert!(
        matches!(setup.message(), WorkerMessage::PrLoaded { result: Err(e), .. } if e == "not found")
    );
}

#[test]
fn group_sends_the_groups() {
    let setup = Setup::new(vec![Err("claude missing")]);
    assert!(setup.execute_all(vec![Effect::Group {
        request: 7,
        pr_key: "o/r#1".to_string(),
        tab: Tab::Unit,
        files: Vec::new(),
    }]));
    assert!(
        matches!(setup.message(), WorkerMessage::Grouped { request: 7, tab: Tab::Unit, result: Err(e), .. } if e == "claude missing")
    );
}

/// Checks one hunk of `a.rs` and returns the result.
fn check_one_hunk(setup: &Setup) -> Result<f64, String> {
    let job = HunkJob {
        generation: 0,
        file_index: 0,
        hunk_index: 0,
        path: "a.rs".to_string(),
        hunk_text: "@@".to_string(),
        cache_key: "key".to_string(),
    };
    assert!(setup.execute_all(vec![Effect::CheckHunks { jobs: vec![job] }]));
    match setup.message() {
        WorkerMessage::HunkChecked { result, .. } => result,
        _ => panic!("unexpected message"),
    }
}

#[test]
fn check_hunks_asks_the_decision_model_on_the_configured_host() {
    // Nothing can listen on port 0, so connecting fails at once.
    let host = "http://127.0.0.1:0".to_string();
    let mut setup = Setup::new(Vec::new());
    setup.config = test_support::config(&[("DECISION_LOCAL_HOST", &host)]);
    let error = check_one_hunk(&setup).unwrap_err();
    assert!(
        error.starts_with(&format!("Ollama unreachable at {host}")),
        "{error}"
    );
}

#[test]
fn check_hunks_asks_the_openai_check_api() {
    let url = "http://127.0.0.1:0".to_string();
    let mut setup = Setup::new(Vec::new());
    setup.config = test_support::config(&[
        ("CHECK_PROVIDER", "openai"),
        ("CHECK_URL", &url),
        ("CHECK_MODEL", "m"),
    ]);
    let error = check_one_hunk(&setup).unwrap_err();
    assert!(
        error.starts_with(&format!("check API unreachable at {url}")),
        "{error}"
    );
}

#[test]
fn check_hunks_asks_claude_with_the_check_timeout() {
    let reply = r#"{"structured_output":{"hunks":[{"hunk":1,"noop_confidence":75}]}}"#;
    let mut setup = Setup::new(vec![Ok(reply)]);
    setup.config = test_support::config(&[
        ("CHECK_PROVIDER", "claude"),
        ("CHECK_TIMEOUT_SECONDS", "42"),
    ]);
    assert_eq!(check_one_hunk(&setup), Ok(0.75));
    let calls = setup.runner.calls.lock().unwrap();
    assert_eq!(calls[0].program, "claude");
    assert_eq!(calls[0].timeout, Some(Duration::from_secs(42)));
}

#[test]
fn open_in_browser_reports_back() {
    let setup = Setup::new(vec![Err("no browser")]);
    let pr = test_support::pr_ref();
    assert!(setup.execute_all(vec![Effect::OpenInBrowser(pr)]));
    assert!(matches!(setup.message(), WorkerMessage::BrowserOpened(Err(e)) if e == "no browser"));
}

#[test]
fn local_changes_are_read_with_git() {
    let setup = Setup::new(vec![Err("fatal: not a git repository")]);
    let effect = Effect::OpenPr {
        arg: PrArg::Local,
        request: 1,
    };
    assert!(setup.execute_all(vec![effect]));
    assert!(matches!(
        setup.message(),
        WorkerMessage::PrLoaded { result: Err(e), .. } if e == "fatal: not a git repository"
    ));
    assert_eq!(
        setup.runner.args()[0],
        [
            "rev-parse",
            "--show-toplevel",
            "--path-format=absolute",
            "--git-path",
            "index"
        ]
    );
}

#[test]
fn git_actions_report_back() {
    let setup = Setup::new(vec![Ok(""), Err("fatal: index.lock exists")]);
    let effect = git_effect(GitAction::Stage(vec!["a.rs".to_string()]));
    assert!(setup.execute_all(vec![effect]));
    assert!(
        matches!(setup.message(), WorkerMessage::ActionDone(Err(e)) if e == "fatal: index.lock exists")
    );
    assert_eq!(setup.runner.args()[1][..3], ["-C", "/repo", "update-index"]);
}

#[test]
fn approve_reports_back() {
    let setup = Setup::new(vec![Ok("")]);
    assert!(setup.execute_all(vec![Effect::Approve(test_support::pr_ref())]));
    assert!(
        matches!(setup.message(), WorkerMessage::ActionDone(Ok(text)) if text == "Approved owner/repo #7")
    );
}

#[test]
fn watching_a_missing_folder_reports_why() {
    let dir = TempDir::new();
    let missing = dir.path().join("gone").to_string_lossy().into_owned();
    let index = format!("{missing}/.git/index\n");
    let setup = Setup::new(vec![Ok(&index)]);
    let effect = Effect::WatchFiles {
        root: missing.clone(),
    };
    assert!(setup.execute_all(vec![effect]));
    match setup.message() {
        WorkerMessage::FilesChanged(Err(error)) => {
            let prefix = format!("cannot watch {missing} for changes: ");
            assert!(error.starts_with(&prefix), "{error}");
        }
        _ => panic!("unexpected message"),
    }
}

#[test]
fn watching_outside_a_repository_reports_gits_error() {
    let setup = Setup::new(vec![Err("fatal: not a git repository")]);
    let effect = Effect::WatchFiles {
        root: "/repo".to_string(),
    };
    assert!(setup.execute_all(vec![effect]));
    assert!(matches!(
        setup.message(),
        WorkerMessage::FilesChanged(Err(e)) if e == "fatal: not a git repository"
    ));
    assert_eq!(
        setup.runner.args()[0],
        [
            "-C",
            "/repo",
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "index"
        ]
    );
}
