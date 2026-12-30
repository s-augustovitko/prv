use ratatui::crossterm::event::KeyCode;

use crate::github::source::{PrArg, PrRef, Source};
use crate::local::actions::GitAction;
use crate::local::watch::Change;
use crate::store::Marks;

use super::App;
use super::screen::{Effect, Screen};

const LOCAL_ONLY: &str = "Commit, pull and push work on local changes only";
const WAIT_FOR_ACTION: &str = "Wait for the running git command or approval";
const EMPTY_COMMIT_MESSAGE: &str = "The commit message is empty";
const ONLY_PRS_APPROVE: &str = "Only a PR can be approved";
const APPROVAL_CANCELLED: &str = "Approval cancelled";

/// What keeps git keys and approval waiting.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Busy {
    Idle,
    /// A git command or an approval runs.
    Running,
    /// The local changes reload after a git command.
    Reloading,
}

impl App {
    /// Types into the open commit popup.
    pub(super) fn commit_key(&mut self, code: KeyCode) -> Vec<Effect> {
        let Some(message) = self.commit_message.as_mut() else {
            return Vec::new();
        };
        match code {
            KeyCode::Char(c) => message.push(c),
            KeyCode::Backspace => {
                message.pop();
            }
            KeyCode::Esc => self.commit_message = None,
            KeyCode::Enter => return self.commit(),
            _ => {}
        }
        Vec::new()
    }

    /// Stages or unstages the selection in local changes, and marks it reviewed in a PR.
    pub(super) fn toggle_mark(&mut self) -> Vec<Effect> {
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        if state.pr().source.is_local() {
            let (files, reviewed) = state.toggle_target();
            if files.is_empty() {
                return Vec::new();
            }
            let paths = state.file_paths(&files);
            let action = if reviewed {
                GitAction::Stage(paths)
            } else {
                GitAction::Unstage(paths)
            };
            return self.run_git(action);
        }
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
            // A mark that is not saved is not shown either.
            state.marks = before;
            self.status = e;
        }
        Vec::new()
    }

    /// The marks saved for a PR; when they cannot be read, none, and the status says why. Local
    /// changes have none: staged is what counts as reviewed there.
    pub(super) fn load_marks(&mut self, source: &Source) -> Marks {
        if source.is_local() {
            return Marks::new();
        }
        match self.store.load_marks(&source.key()) {
            Ok(marks) => marks,
            Err(error) => {
                self.status = error;
                Marks::new()
            }
        }
    }

    pub(super) fn open_commit_popup(&mut self) {
        if self.git_root().is_some() {
            self.commit_message = Some(String::new());
        }
    }

    pub(super) fn run_git(&mut self, action: GitAction) -> Vec<Effect> {
        let Some(root) = self.git_root() else {
            return Vec::new();
        };
        self.busy = Busy::Running;
        vec![Effect::Git { root, action }]
    }

    pub(super) fn ask_approval(&mut self) {
        if !self.gh_installed || self.refuse_while_busy() {
            return;
        }
        let Screen::Review(state) = &self.screen else {
            return;
        };
        match &state.pr().source {
            Source::Pr(pr) => self.approve_prompt = Some(pr.clone()),
            Source::Local(_) => self.status = ONLY_PRS_APPROVE.into(),
        }
    }

    /// Shows how a git command or an approval went, and reloads local changes. Local changes
    /// stay busy until the reload lands, so a key never acts on what git has already changed.
    pub(super) fn action_done(&mut self, result: Result<String, String>) -> Vec<Effect> {
        if let Some(message) = self.committing.take()
            && result.is_err()
        {
            self.commit_message = Some(message);
        }
        match result {
            Ok(text) if text.is_empty() => {}
            Ok(text) | Err(text) => self.status = text,
        }
        // Even a failed pull can change files.
        if self.local_root().is_some() {
            let reload = self.open_pr(PrArg::Local);
            self.busy = Busy::Reloading;
            return vec![reload];
        }
        self.busy = Busy::Idle;
        Vec::new()
    }

    /// Frees the git keys once the latest reload has landed.
    pub(super) fn reload_landed(&mut self, request: u64) {
        if self.busy == Busy::Reloading && request == self.pr_request {
            self.busy = Busy::Idle;
        }
    }

    pub(super) fn answer_approval(&mut self, pr: PrRef, code: KeyCode) -> Vec<Effect> {
        if code == KeyCode::Char('y') {
            self.busy = Busy::Running;
            return vec![Effect::Approve(pr)];
        }
        self.status = APPROVAL_CANCELLED.into();
        Vec::new()
    }

    fn commit(&mut self) -> Vec<Effect> {
        let message = self.commit_message.as_deref().unwrap_or_default().trim();
        if message.is_empty() {
            self.status = EMPTY_COMMIT_MESSAGE.into();
            return Vec::new();
        }
        let effects = self.run_git(GitAction::Commit(message.to_string()));
        if !effects.is_empty() {
            self.committing = self.commit_message.take();
        }
        effects
    }

    /// Quits, unless git or an approval runs: stopping git mid-write can leave its lock behind.
    pub(super) fn quit(&mut self) -> Vec<Effect> {
        if self.refuse_while_busy() {
            return Vec::new();
        }
        vec![Effect::Quit]
    }

    /// The root of the local changes when a git command may run now; else says why not.
    fn git_root(&mut self) -> Option<String> {
        let Some(root) = self.local_root() else {
            self.status = LOCAL_ONLY.into();
            return None;
        };
        if self.refuse_while_busy() {
            return None;
        }
        Some(root)
    }

    /// Whether a git command or an approval still runs (or its reload); if so, says to wait.
    pub(super) fn refuse_while_busy(&mut self) -> bool {
        let busy = self.busy != Busy::Idle;
        if busy {
            self.status = WAIT_FOR_ACTION.into();
        }
        busy
    }

    /// Refreshes the local changes after their files changed, unless git runs or reloads them.
    pub(super) fn files_changed(&mut self, result: Result<Change, String>) -> Vec<Effect> {
        let change = match result {
            Ok(change) => change,
            Err(error) => {
                self.status = error;
                // The next load watches again.
                self.watched_root = None;
                return Vec::new();
            }
        };
        if self.local_root().is_none() {
            return Vec::new();
        }
        if self.busy != Busy::Idle {
            // A file change says more than an index change, so it is kept.
            if self.pending_change != Some(Change::Files) {
                self.pending_change = Some(change);
            }
            return Vec::new();
        }
        // prv's own git commands change the index, and their reload already shows it.
        if let (Change::Index(stamp), Screen::Review(state)) = (change, &self.screen)
            && Some(stamp) == state.pr().index_stamp
        {
            return Vec::new();
        }
        vec![self.open_pr(PrArg::Local)]
    }

    /// Handles a change seen while a git command ran, once nothing runs anymore.
    pub(super) fn pending_change_effects(&mut self) -> Vec<Effect> {
        if self.busy != Busy::Idle {
            return Vec::new();
        }
        let Some(change) = self.pending_change.take() else {
            return Vec::new();
        };
        self.files_changed(Ok(change))
    }

    /// Watches the files of the local changes under review, the first time they open.
    pub(super) fn watch_effect(&mut self) -> Option<Effect> {
        if self.watched_root.is_some() {
            return None;
        }
        let root = self.local_root()?;
        self.watched_root = Some(root.clone());
        Some(Effect::WatchFiles { root })
    }

    /// The root of the local changes under review.
    fn local_root(&self) -> Option<String> {
        let Screen::Review(state) = &self.screen else {
            return None;
        };
        match &state.pr().source {
            Source::Local(root) => Some(root.clone()),
            Source::Pr(_) => None,
        }
    }
}

#[cfg(test)]
mod tests;
