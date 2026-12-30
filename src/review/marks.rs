use std::collections::HashSet;

use crate::diff::{FileContent, FileDiff, Hunk};
use crate::hashing::sha256_hex;
use crate::store::FileMarks;

use super::{MarkKind, ReviewState, Row, Tab, file_hunks};

/// How much of a row's files are reviewed, or staged in local changes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ReviewProgress {
    Unreviewed,
    Partly,
    Reviewed,
}

impl ReviewState {
    /// The tab bar texts, like "Changes 2/5".
    pub fn tab_titles(&self) -> [String; 5] {
        Tab::ALL.map(|tab| {
            let (reviewed, total) = self.tab_counts(tab);
            format!("{} {reviewed}/{total}", tab.title())
        })
    }

    /// `(reviewed, total)` files in `tab`.
    fn tab_counts(&self, tab: Tab) -> (usize, usize) {
        let files = self.files_in_tab(tab);
        let kind = MarkKind::for_tab(tab);
        let reviewed = files
            .iter()
            .filter(|&&file| self.is_reviewed(file, kind))
            .count();
        (reviewed, files.len())
    }

    /// In local changes, reviewed means fully staged, whatever the kind.
    pub fn is_reviewed(&self, file: usize, kind: MarkKind) -> bool {
        if let Some(staged) = &self.pr.staged {
            return staged.contains(&self.pr.files[file].path);
        }
        let Some(marks) = self.marks.get(&self.pr.files[file].path) else {
            return false;
        };
        let mark = match kind {
            MarkKind::Real => &marks.real,
            MarkKind::NoOp => &marks.noop,
        };
        mark.as_deref() == Some(self.file_hashes[file].as_str())
    }

    /// Local changes only: some of the file's changes are staged and some not.
    pub(super) fn is_partly_staged(&self, file: usize) -> bool {
        self.pr.partly_staged.contains(&self.pr.files[file].path)
    }

    /// Every file of `row` reviewed, some of them (or part of one, when partly staged), or none.
    pub fn review_progress(&self, row: &Row) -> ReviewProgress {
        let kind = MarkKind::for_tab(self.tab);
        let files = self.row_files(row);
        let reviewed = files
            .iter()
            .filter(|&&file| self.is_reviewed(file, kind))
            .count();
        if reviewed == files.len() {
            ReviewProgress::Reviewed
        } else if reviewed > 0 || files.iter().any(|&file| self.is_partly_staged(file)) {
            ReviewProgress::Partly
        } else {
            ReviewProgress::Unreviewed
        }
    }

    /// Local changes only: git has the file in conflict.
    pub fn is_conflicted(&self, file: usize) -> bool {
        self.pr.conflicted.contains(&self.pr.files[file].path)
    }

    /// How many files a commit takes: the fully and the partly staged ones.
    pub fn staged_file_count(&self) -> usize {
        let fully = self.pr.staged.as_ref().map_or(0, HashSet::len);
        fully + self.pr.partly_staged.len()
    }

    /// Marks or unmarks the selected file, or every file of the selected group shown in this tab.
    pub fn toggle_selected(&mut self) {
        let (files, reviewed) = self.toggle_target();
        let kind = MarkKind::for_tab(self.tab);
        for file in files {
            self.set_reviewed(file, kind, reviewed);
        }
    }

    /// The selected files, and whether toggling marks them reviewed (`true`) or unreviewed.
    pub fn toggle_target(&self) -> (Vec<usize>, bool) {
        let files = self.selected_files();
        let kind = MarkKind::for_tab(self.tab);
        let reviewed = !files.iter().all(|&file| self.is_reviewed(file, kind));
        (files, reviewed)
    }

    /// Each file's path, followed by its old path when it was renamed.
    pub fn file_paths(&self, files: &[usize]) -> Vec<String> {
        let mut paths = Vec::new();
        for &file in files {
            let file = &self.pr.files[file];
            paths.push(file.path.clone());
            paths.extend(file.old_path.clone());
        }
        paths
    }

    fn set_reviewed(&mut self, file: usize, kind: MarkKind, reviewed: bool) {
        let hash = reviewed.then(|| self.file_hashes[file].clone());
        let marks: &mut FileMarks = self
            .marks
            .entry(self.pr.files[file].path.clone())
            .or_default();
        match kind {
            MarkKind::Real => marks.real = hash,
            MarkKind::NoOp => marks.noop = hash,
        }
    }
}

/// The hash a review mark of `file` stores: its path and hunks, without line numbers so a file
/// whose hunks only moved stays reviewed.
pub(super) fn file_hash(file: &FileDiff) -> String {
    let contents: Vec<String> = file_hunks(file)
        .iter()
        .map(Hunk::content_without_line_numbers)
        .collect();
    let mut parts = vec![file.path.as_str()];
    parts.extend(file.old_path.as_deref());
    parts.extend(content_tag(&file.content));
    parts.extend(file.content_id.as_deref());
    parts.extend(contents.iter().map(String::as_str));
    sha256_hex(&parts)
}

/// Tags a file without hunks by its kind. Binary and too large files share a tag because
/// GitHub's files API cannot tell them apart, so a mark survives either source.
fn content_tag(content: &FileContent) -> Option<&'static str> {
    match content {
        FileContent::Hunks(_) => None,
        FileContent::Binary | FileContent::TooLarge => Some("no text diff"),
        FileContent::NoTextChanges => Some("no text changes"),
        FileContent::NotRead => Some("not read"),
    }
}

#[cfg(test)]
mod tests;
