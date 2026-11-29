use crate::grouping::{Group, groups_match_files, normalize_groups};
use crate::review::{ReviewState, Tab};
use crate::store::{SavedGroups, Store};

use super::App;
use super::navigation::{keep_selection, selected_row};
use super::screen::{Effect, Screen};

const GROUPING_RUNNING: &str = "Grouping is already running";

const NO_GROUPS_IN_NOOPS: &str = "Groups are not shown in the No-ops tab";

const NOTHING_TO_GROUP: &str = "Nothing to group: every changed file is a no-op";

const NO_MATCHING_GROUPS: &str = "The AI's groups did not match any file, press g to try again";

const PR_CHANGED_WHILE_GROUPING: &str = "The changes moved on while grouping, press g again";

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
            keep_selection(state, selected);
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
        let files = state.real_hunks_for_grouping();
        if files.is_empty() {
            self.status = NOTHING_TO_GROUP.into();
            return Vec::new();
        }
        state.grouping_running = true;
        vec![Effect::Group {
            pr_key: state.pr().source.key(),
            content_hash: state.content_hash().to_string(),
            files,
        }]
    }

    /// Shows and saves the groups, unless they were not asked for, or were asked for another PR or
    /// for content the PR no longer has.
    pub(super) fn apply_groups(
        &mut self,
        pr_key: &str,
        content_hash: &str,
        result: Result<Vec<Group>, String>,
    ) {
        // Saved for the content they were made for even when nothing waits for them any more,
        // so opening that PR again does not ask the AI again.
        if let Ok(groups) = &result
            && self.groups_worth_saving(pr_key, content_hash, groups)
        {
            let saved = SavedGroups {
                content_hash: content_hash.to_string(),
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
        if content_hash != state.content_hash() {
            self.status = PR_CHANGED_WHILE_GROUPING.into();
            return;
        }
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

    /// Whether the AI's groups are worth keeping: never over groups made for newer content of
    /// the PR on screen, and never when none of them matches a file.
    fn groups_worth_saving(&self, pr_key: &str, content_hash: &str, groups: &[Group]) -> bool {
        match &self.screen {
            Screen::Review(state) if state.pr().source.key() == pr_key => {
                state.content_hash() == content_hash
                    && groups_match_files(&normalized(groups.to_vec(), state))
            }
            _ => groups.iter().any(|group| !group.files.is_empty()),
        }
    }
}

/// The groups saved for this PR, if they were made for its current content and put at least one
/// file in a group of its own.
pub(super) fn saved_groups(store: &Store, state: &ReviewState) -> Option<Vec<Group>> {
    store
        .load_groups(&state.pr().source.key())
        .filter(|saved| saved.content_hash == state.content_hash())
        .map(|saved| normalized(saved.groups, state))
        .filter(|groups| groups_match_files(groups))
}

/// The AI's groups made to fit the PR: every file in exactly one group, using all paths so a file
/// that turns real later still lands in a group.
fn normalized(groups: Vec<Group>, state: &ReviewState) -> Vec<Group> {
    let paths: Vec<String> = state.pr().files.iter().map(|f| f.path.clone()).collect();
    normalize_groups(groups, &paths)
}

fn show_groups(state: &mut ReviewState, groups: Vec<Group>) {
    state.groups = Some(groups);
    state.collapsed.clear();
    state.selected = 0;
    state.diff_scroll = 0;
    state.diff_hscroll = 0;
}

#[cfg(test)]
mod tests;
