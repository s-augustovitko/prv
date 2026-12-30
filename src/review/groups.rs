use std::collections::HashSet;

use crate::grouping::Group;

use super::{ReviewState, Row, Tab};

/// The groups a tab shows.
pub struct ShownGroups {
    pub groups: Vec<Group>,
    /// The group and folder rows whose files are hidden in the file list.
    pub collapsed: HashSet<Row>,
}

impl ReviewState {
    /// The groups shown in the current tab.
    pub fn groups(&self) -> Option<&[Group]> {
        self.shown_groups
            .get(&self.tab)
            .map(|shown| shown.groups.as_slice())
    }

    /// Shows `groups` expanded in `tab`; the view stays when it is not the current tab.
    pub fn show_groups(&mut self, tab: Tab, groups: Vec<Group>) {
        let shown = ShownGroups {
            groups,
            collapsed: HashSet::new(),
        };
        self.shown_groups.insert(tab, shown);
        if tab == self.tab {
            self.selected = 0;
            self.reset_scroll();
        }
    }

    /// The collapsed rows of the current tab's list, with or without groups.
    pub fn collapsed_rows(&self) -> &HashSet<Row> {
        match self.shown_groups.get(&self.tab) {
            Some(shown) => &shown.collapsed,
            None => &self.collapsed,
        }
    }

    pub fn collapsed_rows_mut(&mut self) -> &mut HashSet<Row> {
        match self.shown_groups.get_mut(&self.tab) {
            Some(shown) => &mut shown.collapsed,
            None => &mut self.collapsed,
        }
    }

    /// The paths of every file of the category `tab`, also those with only no-ops now: they may
    /// turn real.
    pub fn category_paths(&self, tab: Tab) -> Vec<String> {
        (0..self.pr.files.len())
            .filter(|&file| self.category_tab(file) == tab)
            .map(|file| self.pr.files[file].path.clone())
            .collect()
    }

    /// `(path, real hunk texts)` of every file shown in the category `tab`.
    pub fn real_hunks_for_grouping(&self, tab: Tab) -> Vec<(String, String)> {
        self.files_in_tab(tab)
            .into_iter()
            .map(|file| {
                let hunks = self.hunks(file);
                let texts: Vec<String> = self
                    .hunks_in_tab(file, tab)
                    .into_iter()
                    .map(|hunk| hunks[hunk].text())
                    .collect();
                (self.pr.files[file].path.clone(), texts.join("\n"))
            })
            .collect()
    }

    /// Files of `group` shown in the current tab, even when the group is collapsed.
    pub fn group_files_in_tab(&self, group: usize) -> Vec<usize> {
        let Some(group) = self.groups().and_then(|groups| groups.get(group)) else {
            return Vec::new();
        };
        group
            .files
            .iter()
            .filter_map(|path| self.file_index.get(path).copied())
            .filter(|&file| self.is_in_tab(file, self.tab))
            .collect()
    }
}

#[cfg(test)]
mod tests;
