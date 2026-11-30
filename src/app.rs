use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::Rect;

use crate::layout::{inside_border, review_areas, screen_areas, window_start};

use crate::config::{Config, Provider};
use crate::github::{PrArg, PullRequest, SEARCH_LIMIT};
use crate::review::ReviewState;
use crate::store::{ClefCache, Marks, Store};
use crate::worker::{CheckSlots, WorkerMessage};

mod checks;
mod groups;
mod keys;
mod mouse;
mod navigation;
mod picker;
mod screen;
mod search;
#[cfg(test)]
mod test_helpers;

pub use picker::PickerState;
pub use screen::{Effect, Loading, Screen};

use checks::{classify, note_cache_use};
use groups::saved_groups;
use navigation::keep_view;

const SOME_PRS_MISSING: &str = "Some PRs may be missing";
const NO_PRS: &str = "No open PRs where your review is requested or that you authored";
const REFRESHING: &str = "Refreshing…";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    Files,
    Diff,
}

pub struct App {
    pub screen: Screen,
    pub focus: Focus,
    pub help_open: bool,
    /// Whether keys type into the diff search.
    pub searching: bool,
    pub status: String,
    pub provider: Provider,
    pub generation: Arc<AtomicU64>,
    /// Shared by every batch of Clef checks to the local host, to limit how many run at once.
    local_slots: Arc<CheckSlots>,
    /// The same for the cloud, so switching provider never waits for the other host.
    cloud_slots: Arc<CheckSlots>,
    /// The latest PR load asked for; replies to older ones are dropped.
    pr_request: u64,
    /// The latest grouping asked for; older answers for the same PR are dropped.
    group_request: u64,
    /// The PR the latest grouping was asked for.
    group_request_pr_key: String,
    /// The terminal area, to map clicks and keep the selection on screen.
    size: Rect,
    config: Config,
    store: Store,
    cache: ClefCache,
}

impl App {
    pub fn new(config: Config, store: Store) -> App {
        App {
            screen: Screen::Loading(Loading::PrList),
            focus: Focus::Files,
            help_open: false,
            searching: false,
            status: String::new(),
            provider: config.default_provider,
            generation: Arc::new(AtomicU64::new(0)),
            local_slots: Arc::new(CheckSlots::default()),
            cloud_slots: Arc::new(CheckSlots::default()),
            pr_request: 0,
            group_request: 0,
            group_request_pr_key: String::new(),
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

    /// The limit on checks running at once against `provider`'s host.
    pub fn check_slots(&self, provider: Provider) -> &Arc<CheckSlots> {
        match provider {
            Provider::Local => &self.local_slots,
            Provider::Cloud => &self.cloud_slots,
        }
    }

    pub fn model(&self) -> &str {
        &self.config.model
    }

    pub fn start(&mut self, arg: Option<PrArg>) -> Vec<Effect> {
        self.searching = false;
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

    pub fn handle_click(&mut self, column: u16, row: u16) -> Vec<Effect> {
        let effects = self.click(column, row);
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

    /// Scrolls the list so the selected row stays on screen.
    fn follow_selection(&mut self) {
        let body = screen_areas(self.size).body;
        match &mut self.screen {
            Screen::Picker(picker) => {
                let height = usize::from(inside_border(body).height);
                let rows = picker.visible().len();
                picker.list_offset =
                    window_start(picker.list_offset, picker.selected, height, rows);
            }
            Screen::Review(state) => {
                let list = review_areas(body, &state.tab_titles()).list;
                let height = usize::from(inside_border(list).height);
                let rows = state.rows().len();
                state.list_offset = window_start(state.list_offset, state.selected, height, rows);
            }
            Screen::Loading(_) | Screen::Failed(_) => {}
        }
    }

    fn message(&mut self, msg: WorkerMessage) -> Vec<Effect> {
        match msg {
            WorkerMessage::PrLoaded { request, .. } if request != self.pr_request => {}
            WorkerMessage::PrLoaded { result: Ok(pr), .. } => return self.open_review(pr),
            WorkerMessage::PrLoaded { result: Err(e), .. }
                if matches!(self.screen, Screen::Review(_)) =>
            {
                self.status = e;
            }
            WorkerMessage::PrLoaded { result: Err(e), .. } | WorkerMessage::PrList(Err(e)) => {
                self.screen = Screen::Failed(e);
            }
            WorkerMessage::PrList(Ok(listing)) => {
                let mut notes = Vec::new();
                if let Some(e) = &listing.failed_search {
                    notes.push(format!("{SOME_PRS_MISSING}: {e}"));
                }
                if listing.limit_reached {
                    notes.push(format!(
                        "Only the first {SEARCH_LIMIT} PRs of each search are listed"
                    ));
                }
                if notes.is_empty() && listing.prs.is_empty() {
                    notes.push(NO_PRS.to_string());
                }
                self.status = notes.join("  ");
                self.screen = Screen::Picker(PickerState::new(listing.prs));
            }
            WorkerMessage::HunkChecked { job, result } => self.apply_check(&job, result),
            WorkerMessage::Grouped {
                request, pr_key, ..
            } if request != self.group_request && pr_key == self.group_request_pr_key => {}
            WorkerMessage::Grouped { pr_key, result, .. } => self.apply_groups(&pr_key, result),
            WorkerMessage::BrowserOpened(Err(e)) => self.status = e,
            WorkerMessage::BrowserOpened(Ok(())) => {}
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

    fn back_to_list(&mut self) -> Vec<Effect> {
        self.next_generation();
        self.start(None)
    }

    fn open_review(&mut self, pr: PullRequest) -> Vec<Effect> {
        let generation = self.next_generation();
        let pr_key = pr.source.key();
        self.store.touch_pr(&pr_key);
        let marks = self.store.load_marks(&pr_key);
        let classified = classify(
            &self.cache,
            &self.config,
            self.provider,
            &pr.files,
            generation,
        );
        note_cache_use(&mut self.cache, &classified.cached_keys);
        let mut state = ReviewState::new(pr, classified.verdicts, marks);
        state.groups = saved_groups(&self.store, &state);
        match &self.screen {
            Screen::Review(old) if old.pr().source == state.pr().source => {
                keep_view(old, &mut state);
            }
            _ => self.focus = Focus::Files,
        }
        if self.status == REFRESHING {
            self.status.clear();
        }
        if let Some(notice) = &state.pr().notice {
            self.status.clone_from(notice);
        }
        self.screen = Screen::Review(Box::new(state));
        self.check_effects(classified.jobs)
    }

    fn toggle_mark(&mut self) {
        let Screen::Review(state) = &mut self.screen else {
            return;
        };
        let before = state.marks.clone();
        state.toggle_selected();
        let changes: Marks = state
            .marks
            .iter()
            .filter(|(path, marks)| before.get(*path) != Some(marks))
            .map(|(path, marks)| (path.clone(), marks.clone()))
            .collect();
        if !changes.is_empty()
            && let Err(e) = self.store.save_marks(&state.pr().source.key(), &changes)
        {
            self.status = e;
        }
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
