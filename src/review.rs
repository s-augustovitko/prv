use std::collections::{HashMap, HashSet};

use crate::category::{Category, TestFolders, categorize};
use crate::diff::{FileContent, FileDiff, Hunk};
use crate::github::PullRequest;
use crate::grouping::Group;
use crate::store::Marks;
use crate::verdict::Verdict;

pub mod diff_layout;
pub mod diff_panes;
pub mod file_tree;
pub mod marks;
#[cfg(test)]
mod test_helpers;

use diff_panes::Scroll;
use marks::file_hash;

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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    /// "/", above every file of the tab in the list without groups.
    Root,
    GroupHeading(usize),
    /// A folder of the file tree, inside a group or not.
    Folder {
        group: Option<usize>,
        path: String,
    },
    File(usize),
}

impl Row {
    /// Whether the row is "/" or a folder of the list without groups, which the No-ops tab also
    /// shows.
    pub fn is_ungrouped_folder(&self) -> bool {
        matches!(self, Row::Root | Row::Folder { group: None, .. })
    }
}

pub struct ReviewState {
    /// Never changes, so the hashes below are computed once.
    pr: PullRequest,
    /// `[file][hunk]`
    pub verdicts: Vec<Vec<Verdict>>,
    pub marks: Marks,
    pub groups: Option<Vec<Group>>,
    /// The group and folder rows whose files are hidden in the file list.
    pub collapsed: HashSet<Row>,
    pub grouping_running: bool,
    pub tab: Tab,
    pub selected: usize,
    /// The scroll of the PR's diff, or of the unstaged local changes.
    pub diff_scroll: Scroll,
    pub staged_scroll: Scroll,
    /// Text searched for in the diff with `/`.
    pub search: String,
    /// First visible row of the file list.
    pub list_offset: usize,
    /// Per file, the hash a review mark must match: it changes only when the file's diff does.
    file_hashes: Vec<String>,
    file_index: HashMap<String, usize>,
    /// Per file, the kind of change its path says it is.
    categories: Vec<Category>,
}

impl ReviewState {
    pub fn new(
        pr: PullRequest,
        verdicts: Vec<Vec<Verdict>>,
        marks: Marks,
        test_folders: &TestFolders,
    ) -> ReviewState {
        let file_hashes = pr.files.iter().map(file_hash).collect();
        let categories = pr
            .files
            .iter()
            .map(|file| categorize(&file.path, test_folders))
            .collect();
        let file_index = pr
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| (file.path.clone(), index))
            .collect();
        ReviewState {
            file_hashes,
            file_index,
            categories,
            pr,
            verdicts,
            marks,
            groups: None,
            collapsed: HashSet::new(),
            grouping_running: false,
            tab: Tab::Changes,
            selected: 0,
            diff_scroll: Scroll::default(),
            staged_scroll: Scroll::default(),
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

    pub fn hunks(&self, file: usize) -> &[Hunk] {
        file_hunks(&self.pr.files[file])
    }

    fn category_tab(&self, file: usize) -> Tab {
        match self.categories[file] {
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
