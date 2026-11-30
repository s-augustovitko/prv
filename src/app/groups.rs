use crate::grouping::{Group, groups_match_files, normalize_groups};
use crate::review::{ReviewState, Row, Tab};
use crate::store::{SavedGroups, Store};

use super::App;
use super::navigation::{keep_selection, selected_row};
use super::screen::{Effect, Screen};

const GROUPING_RUNNING: &str = "Grouping is already running";

const NO_GROUPS_IN_NOOPS: &str = "Groups are not shown in the No-ops tab";

const NOTHING_TO_GROUP: &str = "Nothing to group: every changed file is a no-op";

const NO_MATCHING_GROUPS: &str = "The AI's groups did not match any file, press G to try again";

impl App {
    pub(super) fn toggle_grouping(&mut self) -> Vec<Effect> {
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        if state.tab == Tab::NoOps {
            self.status = NO_GROUPS_IN_NOOPS.into();
            return Vec::new();
        }
        let selected = selected_row(state);
        if state.groups.take().is_some() {
            // Ungrouping cancels a running regrouping: its answer is dropped.
            state.grouping_running = false;
            self.group_request += 1;
            keep_selection(state, selected.as_ref());
            return Vec::new();
        }
        if state.grouping_running {
            self.status = GROUPING_RUNNING.into();
            return Vec::new();
        }
        if let Some(groups) = saved_groups(&self.store, state) {
            show_groups(state, groups);
            return Vec::new();
        }
        self.request_grouping()
    }

    /// Asks the AI for new groups, even when groups are saved or shown.
    pub(super) fn regroup(&mut self) -> Vec<Effect> {
        let Screen::Review(state) = &self.screen else {
            return Vec::new();
        };
        if state.tab == Tab::NoOps {
            self.status = NO_GROUPS_IN_NOOPS.into();
            return Vec::new();
        }
        if state.grouping_running {
            self.status = GROUPING_RUNNING.into();
            return Vec::new();
        }
        self.request_grouping()
    }

    /// Asks the AI to group the files; the answer to any earlier request will be dropped.
    fn request_grouping(&mut self) -> Vec<Effect> {
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        let files = state.real_hunks_for_grouping();
        if files.is_empty() {
            self.status = NOTHING_TO_GROUP.into();
            return Vec::new();
        }
        state.grouping_running = true;
        self.group_request += 1;
        self.group_request_pr_key = state.pr().source.key();
        vec![Effect::Group {
            request: self.group_request,
            pr_key: self.group_request_pr_key.clone(),
            files,
        }]
    }

    /// Shows and saves the groups, unless they were not asked for, or were asked for another PR.
    pub(super) fn apply_groups(&mut self, pr_key: &str, result: Result<Vec<Group>, String>) {
        // Saved even when nothing waits for them any more, so opening that PR again does not
        // ask the AI again.
        if let Ok(groups) = &result
            && self.groups_worth_saving(pr_key, groups)
        {
            let saved = SavedGroups {
                groups: groups.clone(),
            };
            if let Err(e) = self.store.save_groups(pr_key, &saved) {
                self.status = e;
            }
        }
        let Screen::Review(state) = &mut self.screen else {
            return;
        };
        if !state.grouping_running || state.pr().source.key() != pr_key {
            return;
        }
        state.grouping_running = false;
        match result {
            Ok(groups) => {
                let groups = normalized(groups, state);
                if groups_match_files(&groups) {
                    show_groups(state, groups);
                } else {
                    self.status = NO_MATCHING_GROUPS.into();
                }
            }
            Err(e) => self.status = e,
        }
    }

    /// Whether the AI's groups are worth keeping: never when none of them matches a file.
    fn groups_worth_saving(&self, pr_key: &str, groups: &[Group]) -> bool {
        match &self.screen {
            Screen::Review(state) if state.pr().source.key() == pr_key => {
                groups_match_files(&normalized(groups.to_vec(), state))
            }
            _ => groups.iter().any(|group| !group.files.is_empty()),
        }
    }
}

/// The groups last saved for this PR, fitted to its current files: new files go to "Ungrouped".
/// None when they put no file in a group of its own.
pub(super) fn saved_groups(store: &Store, state: &ReviewState) -> Option<Vec<Group>> {
    store
        .load_groups(&state.pr().source.key())
        .map(|saved| normalized(saved.groups, state))
        .filter(|groups| groups_match_files(groups))
}

/// The AI's groups made to fit the PR: every file in exactly one group, using all paths so a file
/// that turns real later still lands in a group.
fn normalized(groups: Vec<Group>, state: &ReviewState) -> Vec<Group> {
    let paths: Vec<String> = state.pr().files.iter().map(|f| f.path.clone()).collect();
    normalize_groups(groups, &paths)
}

/// Shows `groups` fully expanded; folders collapsed outside groups stay collapsed.
fn show_groups(state: &mut ReviewState, groups: Vec<Group>) {
    state.groups = Some(groups);
    state
        .collapsed
        .retain(|row| matches!(row, Row::Folder { group: None, .. }));
    state.selected = 0;
    state.diff_scroll = 0;
    state.diff_hscroll = 0;
}

#[cfg(test)]
mod tests;
