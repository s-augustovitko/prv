use super::*;
use crate::local::actions::GitAction;
use crate::test_support::{FakeRunner, TempDir};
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
        effects
            .into_iter()
            .all(|effect| execute(effect, &self.app, &self.config, &runner, &self.tx))
    }

    fn message(&self) -> WorkerMessage {
        self.rx.recv_timeout(WAIT).unwrap()
    }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_string()).collect()
}

#[test]
fn no_args_lists_prs() {
    assert_eq!(parse_args(&[]), Ok(None));
}

#[test]
fn one_arg_is_a_pr() {
    assert_eq!(parse_args(&args(&["12"])), Ok(Some(PrArg::Number(12))));
    assert!(parse_args(&args(&["nope"])).is_err());
}

#[test]
fn more_args_show_the_usage() {
    assert_eq!(parse_args(&args(&["1", "2"])), Err(USAGE.to_string()));
}

#[test]
fn fail_exits_with_code_2() {
    assert_eq!(fail("message"), ExitCode::from(2));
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
        files: Vec::new(),
    }]));
    assert!(
        matches!(setup.message(), WorkerMessage::Grouped { request: 7, result: Err(e), .. } if e == "claude missing")
    );
}

#[test]
fn check_hunks_asks_the_configured_host() {
    // Nothing can listen on port 0, so connecting fails at once.
    let host = "http://127.0.0.1:0".to_string();
    let mut setup = Setup::new(Vec::new());
    setup.config = test_support::config(&[("OLLAMA_LOCAL_HOST", &host)]);
    let job = HunkJob {
        generation: 0,
        file_index: 0,
        hunk_index: 0,
        path: "a.rs".to_string(),
        hunk_text: "@@".to_string(),
        cache_key: "key".to_string(),
    };
    let effect = Effect::CheckHunks { jobs: vec![job] };
    assert!(setup.execute_all(vec![effect]));
    match setup.message() {
        WorkerMessage::HunkChecked {
            result: Err(error), ..
        } => {
            assert!(
                error.starts_with(&format!("Ollama unreachable at {host}")),
                "{error}"
            );
        }
        _ => panic!("unexpected message"),
    }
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
    assert_eq!(setup.runner.args()[0], ["rev-parse", "--show-toplevel"]);
}

fn git_effect(action: GitAction) -> Effect {
    Effect::Git {
        root: "/repo".to_string(),
        action,
    }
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
fn commit_pull_and_push_run_in_the_terminal() {
    for action in [
        GitAction::Commit("Fix".to_string()),
        GitAction::Pull,
        GitAction::Push,
    ] {
        let effect = git_effect(action.clone());
        assert_eq!(git_for_the_terminal(&effect), Some(("/repo", &action)));
    }
}

#[test]
fn staging_and_other_effects_run_in_the_background() {
    let paths = vec!["a.rs".to_string()];
    assert_eq!(
        git_for_the_terminal(&git_effect(GitAction::Stage(paths.clone()))),
        None
    );
    assert_eq!(
        git_for_the_terminal(&git_effect(GitAction::Unstage(paths))),
        None
    );
    assert_eq!(git_for_the_terminal(&Effect::Quit), None);
}

#[test]
fn approve_reports_back() {
    let setup = Setup::new(vec![Ok("")]);
    assert!(setup.execute_all(vec![Effect::Approve(test_support::pr_ref())]));
    assert!(
        matches!(setup.message(), WorkerMessage::ActionDone(Ok(text)) if text == "Approved owner/repo #7")
    );
}
