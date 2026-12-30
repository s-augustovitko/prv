use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::Rect;

use crate::check::CheckProvider;
use crate::config::Config;
use crate::github::PullRequest;
use crate::github::source::{PrArg, PrRef};
use crate::local::watch::Change;
use crate::review::{ReviewState, Row, Tab};
use crate::store::{CheckCache, Store};
use crate::worker::{CheckSlots, WorkerMessage};

mod actions;
mod checks;
mod groups;
mod keys;
mod mouse;
mod navigation;
pub mod picker;
pub mod screen;
mod search;
#[cfg(test)]
mod test_helpers;

use actions::Busy;
use checks::note_cache_use;
use groups::keep_groups;
use navigation::keep_view;
use screen::{Effect, Loading, Screen};

const REFRESHING: &str = "Refreshing…";
const GH_NEEDED: &str = "gh is needed to review PRs; prv . works without it";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    Files,
    /// The diff, or its top box when it has two.
    Diff,
    /// The bottom box of a diff split into unstaged and staged changes.
    StagedDiff,
}

/// The focus of each box of the diff, from top to bottom.
pub const DIFF_FOCUS: [Focus; 2] = [Focus::Diff, Focus::StagedDiff];

pub struct App {
    pub screen: Screen,
    pub focus: Focus,
    pub help_open: bool,
    /// Whether keys type into the diff search.
    pub searching: bool,
    pub status: String,
    pub gh_installed: bool,
    /// `Some` while the commit popup is open.
    pub commit_message: Option<String>,
    /// The typed message of the commit in flight, to open the popup again if it fails.
    committing: Option<String>,
    /// `Some` while asking whether to approve this PR.
    pub approve_prompt: Option<PrRef>,
    /// Whether a git command or an approval runs, so a second one waits.
    busy: Busy,
    /// The local changes whose files are watched for changes.
    watched_root: Option<String>,
    /// A change seen while a git command ran, handled once its reload lands.
    pending_change: Option<Change>,
    /// When and on which list row the last click landed, to tell a double click.
    last_click: Option<(Instant, Row)>,
    pub generation: Arc<AtomicU64>,
    /// Shared by every batch of no-op checks, to limit how many run at once.
    check_slots: Arc<CheckSlots>,
    /// The latest PR load asked for; replies to older ones are dropped.
    pr_request: u64,
    /// The number of the latest grouping asked for or cancelled.
    group_request: u64,
    /// The latest `group_request` of each PR and tab; older answers for them are dropped.
    latest_group_requests: HashMap<(String, Tab), u64>,
    /// The terminal area, to map clicks and keep the selection on screen.
    size: Rect,
    config: Config,
    store: Store,
    cache: CheckCache,
}

impl App {
    pub fn new(config: Config, store: Store, gh_installed: bool) -> App {
        App {
            screen: Screen::Loading(Loading::PrList),
            focus: Focus::Files,
            help_open: false,
            searching: false,
            status: String::new(),
            gh_installed,
            commit_message: None,
            committing: None,
            approve_prompt: None,
            busy: Busy::Idle,
            watched_root: None,
            pending_change: None,
            last_click: None,
            generation: Arc::new(AtomicU64::new(0)),
            check_slots: Arc::new(CheckSlots::new(config.check_workers)),
            pr_request: 0,
            group_request: 0,
            latest_group_requests: HashMap::new(),
            size: Rect::default(),
            cache: store.load_cache(),
            config,
            store,
        }
    }

    /// Saves what is worth keeping before the app exits.
    pub fn shutdown(&mut self) {
        self.save_cache();
    }

    /// The limit on no-op checks running at once.
    pub fn check_slots(&self) -> &Arc<CheckSlots> {
        &self.check_slots
    }

    /// What checks the hunks, like `local: clef`, `openai: gpt-4o-mini` or `claude`.
    pub fn check_label(&self) -> String {
        match &self.config.check {
            CheckProvider::Decision => {
                format!("{}: {}", self.config.provider.label(), self.config.model)
            }
            CheckProvider::OpenAi(api) => format!("openai: {}", api.model),
            CheckProvider::Claude { .. } => "claude".to_string(),
        }
    }

    pub fn start(&mut self, arg: Option<PrArg>) -> Vec<Effect> {
        self.searching = false;
        if !self.gh_installed && arg != Some(PrArg::Local) {
            self.screen = Screen::Failed(GH_NEEDED.to_string());
            return Vec::new();
        }
        if let Some(arg) = arg {
            let loading = if arg == PrArg::Local {
                Loading::Local
            } else {
                Loading::Pr
            };
            self.screen = Screen::Loading(loading);
            vec![self.open_pr(arg)]
        } else {
            self.pr_request += 1;
            self.screen = Screen::Loading(Loading::PrList);
            vec![Effect::ListPrs]
        }
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.size = Rect::new(0, 0, width, height);
        self.follow_selection();
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let effects = self.key(key);
        self.follow_selection();
        effects
    }

    pub fn handle_click(&mut self, column: u16, row: u16, now: Instant) -> Vec<Effect> {
        let effects = self.click(column, row, now);
        self.follow_selection();
        effects
    }

    pub fn handle_wheel(&mut self, column: u16, row: u16, delta: isize) {
        self.wheel(column, row, delta);
        self.follow_selection();
    }

    pub fn handle_message(&mut self, msg: WorkerMessage) -> Vec<Effect> {
        let effects = self.message(msg);
        self.follow_selection();
        effects
    }

    fn message(&mut self, msg: WorkerMessage) -> Vec<Effect> {
        if let WorkerMessage::PrLoaded { request, .. } = msg {
            self.reload_landed(request);
        }
        match msg {
            WorkerMessage::PrLoaded { request, .. } if request != self.pr_request => {}
            WorkerMessage::PrLoaded { result: Ok(pr), .. } => return self.open_review(*pr),
            WorkerMessage::PrLoaded { result: Err(e), .. }
                if matches!(self.screen, Screen::Review(_)) =>
            {
                self.status = e;
            }
            WorkerMessage::PrLoaded { result: Err(e), .. } | WorkerMessage::PrList(Err(e)) => {
                self.screen = Screen::Failed(e);
            }
            WorkerMessage::PrList(Ok(listing)) => self.list_loaded(listing),
            WorkerMessage::HunkChecked { job, result } => self.apply_check(&job, result),
            WorkerMessage::Grouped {
                request,
                pr_key,
                tab,
                ..
            } if self.is_old_grouping(request, &pr_key, tab) => {}
            WorkerMessage::Grouped {
                pr_key,
                tab,
                result,
                ..
            } => self.apply_groups(&pr_key, tab, result),
            WorkerMessage::BrowserOpened(Err(e)) => self.status = e,
            WorkerMessage::BrowserOpened(Ok(())) => {}
            WorkerMessage::ActionDone(result) => return self.action_done(result),
            WorkerMessage::FilesChanged(result) => return self.files_changed(result),
        }
        Vec::new()
    }

    /// Asks for a PR; the reply to any earlier request will be dropped.
    fn open_pr(&mut self, arg: PrArg) -> Effect {
        self.pr_request += 1;
        Effect::OpenPr {
            arg,
            request: self.pr_request,
        }
    }

    /// Waits for a running git command or approval and its reload. Without gh there is no PR
    /// list to go back to, so prv closes.
    fn back_to_list(&mut self) -> Vec<Effect> {
        if self.refuse_while_busy() {
            return Vec::new();
        }
        if !self.gh_installed {
            return self.quit();
        }
        self.next_generation();
        self.start(None)
    }

    fn open_review(&mut self, pr: PullRequest) -> Vec<Effect> {
        // Rows may point at other files now, so a click before the reload starts no double click.
        self.last_click = None;
        let generation = self.next_generation();
        let pr_key = pr.source.key();
        self.store.touch_pr(&pr_key);
        let marks = self.load_marks(&pr.source);
        let failed = self.failed_checks(&pr.source);
        let classified = self.classify(&pr.files, generation, &failed);
        note_cache_use(&mut self.cache, &classified.cached_keys);
        let mut state = ReviewState::new(pr, classified.verdicts, marks, &self.config.test_folders);
        match &self.screen {
            Screen::Review(old) if old.pr().source == state.pr().source => {
                keep_groups(old, &mut state);
                keep_view(old, &mut state);
            }
            _ => self.focus = Focus::Files,
        }
        if self.status == REFRESHING {
            self.status.clear();
        }
        if let Some(notice) = &state.pr().notice
            && self.status.is_empty()
        {
            self.status.clone_from(notice);
        }
        self.screen = Screen::Review(Box::new(state));
        let mut effects = self.check_effects(classified.jobs);
        effects.extend(self.watch_effect());
        effects.extend(self.pending_change_effects());
        effects
    }

    fn save_cache(&mut self) {
        if let Err(e) = self.store.save_cache(&self.cache) {
            self.status = e;
        }
    }

    fn next_generation(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }
}
#[cfg(test)]
mod tests;
