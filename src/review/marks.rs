use crate::diff::{FileContent, FileDiff, Hunk};
use crate::hashing::sha256_hex;
use crate::store::FileMarks;

use super::{MarkKind, ReviewState, Tab, file_hunks};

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

    pub fn is_reviewed(&self, file: usize, kind: MarkKind) -> bool {
        let Some(marks) = self.marks.get(&self.pr.files[file].path) else {
            return false;
        };
        let mark = match kind {
            MarkKind::Real => &marks.real,
            MarkKind::NoOp => &marks.noop,
        };
        mark.as_deref() == Some(self.file_hashes[file].as_str())
    }

    /// Marks or unmarks the selected file, or every file of the selected group shown in this tab.
    pub fn toggle_selected(&mut self) {
        let files = self.selected_files();
        let kind = MarkKind::for_tab(self.tab);
        let reviewed = !files.iter().all(|&file| self.is_reviewed(file, kind));
        for file in files {
            self.set_reviewed(file, kind, reviewed);
        }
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

pub(super) fn hash_files(files: &[FileDiff]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for file in files {
        parts.push(file.path.clone());
        parts.extend(file.old_path.clone());
        parts.extend(content_tag(&file.content).map(str::to_string));
        parts.extend(file.content_id.clone());
        parts.extend(file_hunks(file).iter().map(Hunk::text));
    }
    sha256_hex(&parts.iter().map(String::as_str).collect::<Vec<&str>>())
}

/// Marks a file without hunks, so its hashes differ by what kind of file it is.
/// Binary and too large files share a tag: GitHub's files API reports both without a patch, so
/// a file keeps its mark whichever source loaded it.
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
