use std::collections::HashSet;

use crate::grouping::{Group, NO_MATCHING_GROUPS, groups_match_files, normalize_groups};
use crate::review::groups::ShownGroups;
use crate::review::{ReviewState, Tab};

use super::App;
use super::navigation::{keep_selection, selected_row};
use super::screen::{Effect, Screen};

const GROUPING_RUNNING: &str = "Grouping is already running";

const NO_GROUPS_IN_NOOPS: &str = "Groups are not shown in the No-ops tab";

const NOTHING_TO_GROUP: &str = "Nothing to group here: no file has real changes";

impl App {
    /// Shows the groups of the current tab, asking the AI when none are saved, or removes them
    /// when they are shown.
    pub(super) fn toggle_groups(&mut self) -> Vec<Effect> {
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        let tab = state.tab;
        if tab == Tab::NoOps {
            self.status = NO_GROUPS_IN_NOOPS.into();
            return Vec::new();
        }
        if state.groups().is_some() {
            self.ungroup();
            return Vec::new();
        }
        if !state.answered_groups.tabs.contains_key(&tab) {
            // Read only now: another prv window may have saved them after this one opened the PR.
            let mut saved = self.store.load_groups(&state.pr().source.key());
            if let Some(groups) = saved.tabs.remove(&tab) {
                state.answered_groups.tabs.insert(tab, groups);
            }
        }
        if let Some(groups) = answered_groups(state, tab) {
            state.show_groups(tab, groups);
            return Vec::new();
        }
        self.request_grouping()
    }

    /// Asks the AI for new groups for the current tab, even when groups are saved or shown.
    pub(super) fn regroup(&mut self) -> Vec<Effect> {
        let Screen::Review(state) = &self.screen else {
            return Vec::new();
        };
        if state.tab == Tab::NoOps {
            self.status = NO_GROUPS_IN_NOOPS.into();
            return Vec::new();
        }
        self.request_grouping()
    }

    fn ungroup(&mut self) {
        let Screen::Review(state) = &mut self.screen else {
            return;
        };
        let selected = selected_row(state);
        state.shown_groups.remove(&state.tab);
        keep_selection(state, selected.as_ref());
        let tab = state.tab;
        if state.running_grouping == Some(tab) {
            // Ungrouping cancels a running regrouping: its answer is dropped.
            state.running_grouping = None;
            let pr_key = state.pr().source.key();
            self.next_group_request(&pr_key, tab);
        }
    }

    /// A new request number for `tab` of a PR; answers to its earlier ones will be dropped.
    fn next_group_request(&mut self, pr_key: &str, tab: Tab) -> u64 {
        self.group_request += 1;
        self.latest_group_requests
            .insert((pr_key.to_string(), tab), self.group_request);
        self.group_request
    }

    /// Whether a newer grouping was asked for, or this one cancelled, for the same PR and tab.
    pub(super) fn is_old_grouping(&self, request: u64, pr_key: &str, tab: Tab) -> bool {
        self.latest_group_requests
            .get(&(pr_key.to_string(), tab))
            .is_some_and(|&latest| request < latest)
    }

    /// Asks the AI to group the files of the current tab, unless a grouping is running; the
    /// answer to any earlier request for it will be dropped.
    fn request_grouping(&mut self) -> Vec<Effect> {
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        if state.running_grouping.is_some() {
            self.status = GROUPING_RUNNING.into();
            return Vec::new();
        }
        let tab = state.tab;
        let files = state.real_hunks_for_grouping(tab);
        if files.is_empty() {
            self.status = NOTHING_TO_GROUP.into();
            return Vec::new();
        }
        state.running_grouping = Some(tab);
        let pr_key = state.pr().source.key();
        vec![Effect::Group {
            request: self.next_group_request(&pr_key, tab),
            pr_key,
            tab,
            files,
        }]
    }

    /// Shows and saves the groups, unless they were not asked for, or were asked for another PR.
    pub(super) fn apply_groups(
        &mut self,
        pr_key: &str,
        tab: Tab,
        result: Result<Vec<Group>, String>,
    ) {
        // Saved even when nothing waits for them any more, so opening that PR again does not
        // ask the AI again.
        if let Ok(groups) = &result
            && self.groups_worth_saving(pr_key, tab, groups)
        {
            self.save_answer(pr_key, tab, groups);
        }
        let Screen::Review(state) = &mut self.screen else {
            return;
        };
        if state.running_grouping != Some(tab) || state.pr().source.key() != pr_key {
            return;
        }
        state.running_grouping = None;
        match result {
            Ok(groups) => {
                let groups = normalized(groups, state, tab);
                if groups_match_files(&groups) {
                    state.show_groups(tab, groups);
                } else {
                    self.status = NO_MATCHING_GROUPS.into();
                }
            }
            Err(e) => self.status = e,
        }
    }

    fn save_answer(&mut self, pr_key: &str, tab: Tab, groups: &[Group]) {
        if let Screen::Review(state) = &mut self.screen
            && state.pr().source.key() == pr_key
        {
            state.answered_groups.tabs.insert(tab, groups.to_vec());
        }
        if let Err(e) = self.store.save_groups(pr_key, tab, groups) {
            self.status = e;
        }
    }

    /// Whether the AI's groups still match a file of the PR, when it is on screen to check.
    fn groups_worth_saving(&self, pr_key: &str, tab: Tab, groups: &[Group]) -> bool {
        match &self.screen {
            Screen::Review(state) if state.pr().source.key() == pr_key => {
                groups_match_files(&normalized(groups.to_vec(), state, tab))
            }
            _ => true,
        }
    }
}

/// The AI's last groups for `tab`, with new files in "Ungrouped"; none when they put no file
/// in a group of its own.
fn answered_groups(state: &ReviewState, tab: Tab) -> Option<Vec<Group>> {
    state
        .answered_groups
        .tabs
        .get(&tab)
        .map(|groups| normalized(groups.clone(), state, tab))
        .filter(|groups| groups_match_files(groups))
}

/// The AI's groups made to fit the PR: every file of `tab` in exactly one group.
fn normalized(groups: Vec<Group>, state: &ReviewState, tab: Tab) -> Vec<Group> {
    normalize_groups(groups, &state.category_paths(tab))
}

/// Shows in `new` the groups each tab of `old` shows, fitted to the refreshed files.
pub(super) fn keep_groups(old: &ReviewState, new: &mut ReviewState) {
    new.answered_groups.clone_from(&old.answered_groups);
    for (&tab, shown) in &old.shown_groups {
        let Some(groups) = answered_groups(new, tab) else {
            continue;
        };
        let collapsed = if groups == shown.groups {
            shown.collapsed.clone()
        } else {
            HashSet::new()
        };
        let kept = ShownGroups { groups, collapsed };
        new.shown_groups.insert(tab, kept);
    }
}

#[cfg(test)]
mod tests;
