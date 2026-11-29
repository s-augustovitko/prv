use std::collections::{HashMap, HashSet};

use crate::category::{Category, categorize};
use crate::diff::{FileContent, FileDiff, Hunk};
use crate::github::PullRequest;
use crate::grouping::Group;
use crate::store::Marks;
use crate::verdict::Verdict;

mod diff_layout;
mod marks;
#[cfg(test)]
mod test_helpers;

pub use diff_layout::DiffLine;

use marks::{file_hash, hash_files};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    Changes,
    Unit,
    Functional,
    Blackbox,
    NoOps,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Changes,
        Tab::Unit,
        Tab::Functional,
        Tab::Blackbox,
        Tab::NoOps,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Changes => "Changes",
            Tab::Unit => "Unit",
            Tab::Functional => "Functional",
            Tab::Blackbox => "Blackbox",
            Tab::NoOps => "No-ops",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Real,
    NoOp,
}

impl MarkKind {
    pub fn for_tab(tab: Tab) -> MarkKind {
        match tab {
            Tab::NoOps => MarkKind::NoOp,
            _ => MarkKind::Real,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Row {
    GroupHeading(usize),
    File(usize),
}

pub struct ReviewState {
    /// Never changes, so the hashes below are computed once.
    pr: PullRequest,
    /// `[file][hunk]`
    pub verdicts: Vec<Vec<Verdict>>,
    pub marks: Marks,
    pub groups: Option<Vec<Group>>,
    /// Indexes of the groups whose files are hidden in the file list.
    pub collapsed: HashSet<usize>,
    pub grouping_running: bool,
    pub tab: Tab,
    pub selected: usize,
    pub diff_scroll: usize,
    pub diff_hscroll: usize,
    /// Text searched for in the diff with `/`.
    pub search: String,
    /// First visible row of the file list.
    pub list_offset: usize,
    /// Per file, the hash a review mark must match: it changes only when the file's diff does.
    file_hashes: Vec<String>,
    content_hash: String,
    file_index: HashMap<String, usize>,
}

impl ReviewState {
    pub fn new(pr: PullRequest, verdicts: Vec<Vec<Verdict>>, marks: Marks) -> ReviewState {
        let file_hashes = pr.files.iter().map(file_hash).collect();
        let content_hash = hash_files(&pr.files);
        let file_index = pr
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| (file.path.clone(), index))
            .collect();
        ReviewState {
            file_hashes,
            content_hash,
            file_index,
            pr,
            verdicts,
            marks,
            groups: None,
            collapsed: HashSet::new(),
            grouping_running: false,
            tab: Tab::Changes,
            selected: 0,
            diff_scroll: 0,
            diff_hscroll: 0,
            search: String::new(),
            list_offset: 0,
        }
    }

    pub fn pr(&self) -> &PullRequest {
        &self.pr
    }

    fn files_in_tab(&self, tab: Tab) -> Vec<usize> {
        (0..self.pr.files.len())
            .filter(|&file| self.is_in_tab(file, tab))
            .collect()
    }

    pub fn hunks_in_tab(&self, file: usize, tab: Tab) -> Vec<usize> {
        let want_noop = tab == Tab::NoOps;
        let verdicts = self.verdicts.get(file).map_or(&[][..], Vec::as_slice);
        (0..self.hunks(file).len())
            .filter(|&hunk| verdicts.get(hunk).is_some_and(Verdict::is_noop) == want_noop)
            .collect()
    }

    pub fn rows(&self) -> Vec<Row> {
        self.list_rows(true)
    }

    /// The file list, with or without the files of collapsed groups.
    fn list_rows(&self, hide_collapsed: bool) -> Vec<Row> {
        match &self.groups {
            Some(groups) if self.tab != Tab::NoOps => (0..groups.len())
                .flat_map(|group| {
                    let files = self.group_files_in_tab(group);
                    let heading = (!files.is_empty()).then_some(Row::GroupHeading(group));
                    let shown = if hide_collapsed && self.collapsed.contains(&group) {
                        Vec::new()
                    } else {
                        files
                    };
                    heading.into_iter().chain(shown.into_iter().map(Row::File))
                })
                .collect(),
            _ => self
                .files_in_tab(self.tab)
                .into_iter()
                .map(Row::File)
                .collect(),
        }
    }

    /// Hash of every file and hunk of the PR, so saved groups are reused only for the same changes.
    pub fn content_hash(&self) -> &str {
        &self.content_hash
    }

    /// Collapses or expands the selected group; does nothing when a file is selected.
    pub fn toggle_collapsed(&mut self) {
        let Some(Row::GroupHeading(group)) = self.rows().get(self.selected).copied() else {
            return;
        };
        if !self.collapsed.remove(&group) {
            self.collapsed.insert(group);
        }
    }

    /// `(path, real hunk texts)` of every file shown in a category tab.
    pub fn real_hunks_for_grouping(&self) -> Vec<(String, String)> {
        (0..self.pr.files.len())
            .filter(|&file| self.is_in_tab(file, self.category_tab(file)))
            .map(|file| {
                let hunks = self.hunks(file);
                let texts: Vec<String> = self
                    .hunks_in_tab(file, Tab::Changes)
                    .into_iter()
                    .map(|hunk| hunks[hunk].text())
                    .collect();
                (self.pr.files[file].path.clone(), texts.join("\n"))
            })
            .collect()
    }

    /// `(done, total)` hunks.
    pub fn checking_progress(&self) -> (usize, usize) {
        let all = self.verdicts.iter().flatten();
        let done = all
            .clone()
            .filter(|v| !matches!(v, Verdict::Checking))
            .count();
        (done, all.count())
    }

    pub fn verdict(&self, file: usize, hunk: usize) -> Option<&Verdict> {
        self.verdicts
            .get(file)
            .and_then(|verdicts| verdicts.get(hunk))
    }

    /// The next unreviewed file after the selection in list order, wrapping around. Files inside
    /// collapsed groups count too.
    pub fn next_unreviewed_file(&self) -> Option<usize> {
        let order = self.list_rows(false);
        let kind = MarkKind::for_tab(self.tab);
        let here = self
            .rows()
            .get(self.selected)
            .and_then(|row| order.iter().position(|other| other == row))
            .unwrap_or(0);
        (1..=order.len())
            .map(|step| order[(here + step) % order.len()])
            .find_map(|row| match row {
                Row::File(file) if !self.is_reviewed(file, kind) => Some(file),
                _ => None,
            })
    }

    /// Expands every group that hides `file` and returns its row.
    pub fn reveal(&mut self, file: usize) -> Option<usize> {
        let path = &self.pr.files[file].path;
        for (group, members) in self.groups.iter().flatten().enumerate() {
            if members.files.contains(path) {
                self.collapsed.remove(&group);
            }
        }
        self.rows().iter().position(|&row| row == Row::File(file))
    }

    pub fn hunks(&self, file: usize) -> &[Hunk] {
        file_hunks(&self.pr.files[file])
    }

    fn category_tab(&self, file: usize) -> Tab {
        match categorize(&self.pr.files[file].path) {
            Category::Changes => Tab::Changes,
            Category::Unit => Tab::Unit,
            Category::Functional => Tab::Functional,
            Category::Blackbox => Tab::Blackbox,
        }
    }

    fn is_in_tab(&self, file: usize, tab: Tab) -> bool {
        let has_hunks_here = !self.hunks_in_tab(file, tab).is_empty();
        if tab == Tab::NoOps {
            return has_hunks_here;
        }
        let without_hunks = !matches!(self.pr.files[file].content, FileContent::Hunks(_));
        self.category_tab(file) == tab && (has_hunks_here || without_hunks)
    }

    /// Files of `group` shown in the current tab, even when the group is collapsed.
    pub fn group_files_in_tab(&self, group: usize) -> Vec<usize> {
        let Some(group) = self.groups.as_ref().and_then(|groups| groups.get(group)) else {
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

fn file_hunks(file: &FileDiff) -> &[Hunk] {
    match &file.content {
        FileContent::Hunks(hunks) => hunks,
        _ => &[],
    }
}
#[cfg(test)]
mod tests;
