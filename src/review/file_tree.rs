use std::collections::{BTreeMap, HashSet};

use super::{MarkKind, ReviewState, Row, Tab};

/// A row of the file list as drawn: how deep it sits in the tree and the name it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub row: Row,
    pub depth: usize,
    /// The group's name, the folder's path below its parent folder, or the file's name.
    pub name: String,
    /// Whether the files inside this group or folder are hidden.
    pub collapsed: bool,
}

impl ReviewState {
    pub fn rows(&self) -> Vec<Row> {
        self.tree_rows()
            .into_iter()
            .map(|tree_row| tree_row.row)
            .collect()
    }

    /// The file list as drawn, without what is inside collapsed groups and folders.
    pub fn tree_rows(&self) -> Vec<TreeRow> {
        self.list_rows(Some(&self.collapsed))
    }

    /// One file tree per group, or one under "/" for the whole tab, hiding what is inside
    /// `collapsed` rows.
    fn list_rows(&self, collapsed: Option<&HashSet<Row>>) -> Vec<TreeRow> {
        let Some(groups) = self.groups.as_ref().filter(|_| self.tab != Tab::NoOps) else {
            return self.root_rows(collapsed);
        };
        let mut rows = Vec::new();
        for (index, group) in groups.iter().enumerate() {
            let files = self.group_files_in_tab(index);
            if files.is_empty() {
                continue;
            }
            let heading = Row::GroupHeading(index);
            let hidden = collapsed.is_some_and(|collapsed| collapsed.contains(&heading));
            rows.push(TreeRow {
                row: heading,
                depth: 0,
                name: group.name.clone(),
                collapsed: hidden,
            });
            if !hidden {
                rows.extend(file_tree(&self.paths(&files), Some(index), 1, collapsed));
            }
        }
        rows
    }

    /// The "/" row with the tree of every file of the tab inside; nothing when the tab is empty.
    fn root_rows(&self, collapsed: Option<&HashSet<Row>>) -> Vec<TreeRow> {
        let files = self.files_in_tab(self.tab);
        if files.is_empty() {
            return Vec::new();
        }
        let hidden = collapsed.is_some_and(|collapsed| collapsed.contains(&Row::Root));
        let mut rows = vec![TreeRow {
            row: Row::Root,
            depth: 0,
            name: "/".to_string(),
            collapsed: hidden,
        }];
        if !hidden {
            rows.extend(file_tree(&self.paths(&files), None, 1, collapsed));
        }
        rows
    }

    /// The files a row stands for in this tab: its own file, or every file inside "/", a group
    /// or a folder.
    pub fn row_files(&self, row: &Row) -> Vec<usize> {
        match row {
            Row::Root => self.files_in_tab(self.tab),
            Row::File(file) => vec![*file],
            Row::GroupHeading(group) => self.group_files_in_tab(*group),
            Row::Folder { group, path } => {
                let files = match group {
                    Some(group) => self.group_files_in_tab(*group),
                    None => self.files_in_tab(self.tab),
                };
                files
                    .into_iter()
                    .filter(|&file| is_inside(&self.pr.files[file].path, path))
                    .collect()
            }
        }
    }

    /// `files` in the order the file list shows them.
    pub fn in_list_order(&self, files: &[usize]) -> Vec<usize> {
        file_tree(&self.paths(files), None, 0, None)
            .into_iter()
            .filter_map(|tree_row| match tree_row.row {
                Row::File(file) => Some(file),
                _ => None,
            })
            .collect()
    }

    /// Collapses or expands the selected group or folder; does nothing when a file is selected.
    pub fn toggle_collapsed(&mut self) {
        let Some(tree_row) = self.tree_rows().into_iter().nth(self.selected) else {
            return;
        };
        if matches!(tree_row.row, Row::File(_)) {
            return;
        }
        if tree_row.collapsed {
            for row in collapse_keys(&tree_row) {
                self.collapsed.remove(&row);
            }
        } else {
            self.collapsed.insert(tree_row.row);
        }
    }

    /// The next unreviewed file after the selection in list order, wrapping around. Files inside
    /// collapsed groups and folders count too.
    pub fn next_unreviewed_file(&self) -> Option<usize> {
        let order: Vec<Row> = self
            .list_rows(None)
            .into_iter()
            .map(|tree_row| tree_row.row)
            .collect();
        let kind = MarkKind::for_tab(self.tab);
        let here = self
            .rows()
            .get(self.selected)
            .and_then(|row| order.iter().position(|other| other == row))
            .unwrap_or(0);
        (1..=order.len())
            .map(|step| &order[(here + step) % order.len()])
            .find_map(|row| match *row {
                Row::File(file) if !self.is_reviewed(file, kind) => Some(file),
                _ => None,
            })
    }

    /// Expands every group and folder that hides `file` and returns its row.
    pub fn reveal(&mut self, file: usize) -> Option<usize> {
        let hiding: Vec<Row> = self
            .collapsed
            .iter()
            .filter(|row| self.row_files(row).contains(&file))
            .cloned()
            .collect();
        for row in hiding {
            self.collapsed.remove(&row);
        }
        self.rows().iter().position(|row| *row == Row::File(file))
    }

    /// `(file, path)` of each of `files`.
    fn paths(&self, files: &[usize]) -> Vec<(usize, &str)> {
        files
            .iter()
            .map(|&file| (file, self.pr.files[file].path.as_str()))
            .collect()
    }
}

/// The rows of a tree of `files` (index and path) from `depth`: folders, then files, each sorted
/// by name. A folder whose only child is a folder shares its row, like `src/app`.
fn file_tree(
    files: &[(usize, &str)],
    group: Option<usize>,
    depth: usize,
    collapsed: Option<&HashSet<Row>>,
) -> Vec<TreeRow> {
    let mut tree = Tree {
        group,
        collapsed,
        rows: Vec::new(),
    };
    tree.push_folder_contents(files, "", depth);
    tree.rows
}

struct Tree<'a> {
    group: Option<usize>,
    collapsed: Option<&'a HashSet<Row>>,
    rows: Vec<TreeRow>,
}

impl Tree<'_> {
    /// Adds the rows of `entries` (file index, path below `folder`) inside `folder`.
    fn push_folder_contents(&mut self, entries: &[(usize, &str)], folder: &str, depth: usize) {
        let mut folders: BTreeMap<&str, Vec<(usize, &str)>> = BTreeMap::new();
        let mut files = Vec::new();
        for &(file, rest) in entries {
            match rest.split_once('/') {
                Some((child, inner)) => folders.entry(child).or_default().push((file, inner)),
                None => files.push((file, rest)),
            }
        }
        for (child, mut inner) in folders {
            let mut name = child.to_string();
            while let Some(only) = only_subfolder(&inner) {
                name = format!("{name}/{only}");
                inner = inner
                    .iter()
                    .map(|&(file, rest)| (file, &rest[only.len() + 1..]))
                    .collect();
            }
            let path = if folder.is_empty() {
                name.clone()
            } else {
                format!("{folder}/{name}")
            };
            let mut tree_row = TreeRow {
                row: Row::Folder {
                    group: self.group,
                    path: path.clone(),
                },
                depth,
                name,
                collapsed: false,
            };
            tree_row.collapsed = self.collapsed.is_some_and(|collapsed| {
                collapse_keys(&tree_row)
                    .iter()
                    .any(|row| collapsed.contains(row))
            });
            let hidden = tree_row.collapsed;
            self.rows.push(tree_row);
            if !hidden {
                self.push_folder_contents(&inner, &path, depth + 1);
            }
        }
        files.sort_by_key(|&(_, name)| name);
        for (file, name) in files {
            self.rows.push(TreeRow {
                row: Row::File(file),
                depth,
                name: name.to_string(),
                collapsed: false,
            });
        }
    }
}

/// The rows whose collapsing hides `tree_row`'s files: its own, and every folder a merged row
/// stands for (`src` and `src/app` for `src/app`), so it stays collapsed when merging changes.
fn collapse_keys(tree_row: &TreeRow) -> Vec<Row> {
    let Row::Folder { group, path } = &tree_row.row else {
        return vec![tree_row.row.clone()];
    };
    let name = tree_row.name.as_str();
    let parent = path.strip_suffix(name).unwrap_or_default();
    name.match_indices('/')
        .map(|(end, _)| &name[..end])
        .chain([name])
        .map(|merged| Row::Folder {
            group: *group,
            path: format!("{parent}{merged}"),
        })
        .collect()
}

/// The folder every entry is inside, when the entries are all in that one folder.
fn only_subfolder<'a>(entries: &[(usize, &'a str)]) -> Option<&'a str> {
    let (_, first) = entries.first()?;
    let (folder, _) = first.split_once('/')?;
    entries
        .iter()
        .all(|(_, rest)| {
            rest.split_once('/')
                .is_some_and(|(other, _)| other == folder)
        })
        .then_some(folder)
}

/// Whether `path` is somewhere inside the folder `folder`.
fn is_inside(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests;
