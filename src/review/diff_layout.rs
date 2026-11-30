use crate::diff::{FileContent, expand_tabs};
use crate::layout::text_width;
use crate::verdict::Verdict;

use super::{ReviewState, Row, Tab};

impl ReviewState {
    /// No-op hunks of `file` hidden by the current tab; the No-ops tab hides none.
    fn hidden_noop_hunks(&self, file: usize) -> usize {
        if self.tab == Tab::NoOps {
            return 0;
        }
        self.hunks_in_tab(file, Tab::NoOps).len()
    }

    /// Files shown in the diff: the selected file, or every file of the selected group or folder
    /// in this tab.
    pub fn selected_files(&self) -> Vec<usize> {
        self.rows()
            .get(self.selected)
            .map_or_else(Vec::new, |row| self.in_list_order(&self.row_files(row)))
    }

    /// Whether a group or folder is selected, so the diff starts each file with a separator line.
    fn group_or_folder_selected(&self) -> bool {
        matches!(
            self.rows().get(self.selected),
            Some(Row::GroupHeading(_) | Row::Folder { .. })
        )
    }

    /// Every line the diff panel shows for the selected files, in order.
    pub fn diff_layout(&self) -> Vec<DiffLine> {
        let separators = self.group_or_folder_selected();
        let mut layout = Vec::new();
        for file in self.selected_files() {
            if separators {
                layout.push(DiffLine::Separator(file));
            }
            if !matches!(self.pr.files[file].content, FileContent::Hunks(_)) {
                layout.push(DiffLine::Description(file));
                continue;
            }
            let hidden = self.hidden_noop_hunks(file);
            if hidden > 0 {
                layout.push(DiffLine::HiddenNote(hidden));
            }
            for hunk in self.hunks_in_tab(file, self.tab) {
                layout.push(DiffLine::Header(file, hunk));
                let lines = self.hunks(file)[hunk].lines.len();
                layout.extend((0..lines).map(|line| DiffLine::Body(file, hunk, line)));
                if self.verdict(file, hunk).is_some_and(Verdict::has_marker) {
                    layout.push(DiffLine::Marker(file, hunk));
                }
            }
        }
        layout
    }

    pub fn diff_line_count(&self) -> usize {
        self.diff_layout().len()
    }

    /// The searchable text of a diff line: file paths, hunk headers and hunk lines.
    fn diff_line_text(&self, line: DiffLine) -> Option<&str> {
        match line {
            DiffLine::Separator(file) => Some(&self.pr.files[file].path),
            DiffLine::Header(file, hunk) => Some(&self.hunks(file)[hunk].header),
            DiffLine::Body(file, hunk, line) => Some(&self.hunks(file)[hunk].lines[line]),
            DiffLine::HiddenNote(_) | DiffLine::Description(_) | DiffLine::Marker(..) => None,
        }
    }

    /// Diff line indexes whose text contains `search`, ignoring case; none for an empty search.
    pub fn search_matches(&self) -> Vec<usize> {
        if self.search.is_empty() {
            return Vec::new();
        }
        let search = self.search.to_lowercase();
        self.diff_layout()
            .into_iter()
            .enumerate()
            .filter(|(_, line)| {
                self.diff_line_text(*line)
                    .is_some_and(|text| expand_tabs(text).to_lowercase().contains(&search))
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The widest searchable diff line in drawn columns, to stop scrolling sideways past it.
    pub fn diff_width(&self) -> usize {
        self.diff_layout()
            .into_iter()
            // File bars are not scrolled sideways, so they do not count.
            .filter(|line| !matches!(line, DiffLine::Separator(_)))
            .filter_map(|line| self.diff_line_text(line))
            .map(|text| text_width(&expand_tabs(text)))
            .max()
            .unwrap_or(0)
    }
}

/// One line of the diff panel; indexes point into `pr.files`, its hunks and their lines.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DiffLine {
    /// The bar that starts each file when a whole group or folder is shown.
    Separator(usize),
    /// How many no-op hunks of the file this tab hides.
    HiddenNote(usize),
    /// What changed in a file without hunks, like "binary file changed".
    Description(usize),
    Header(usize, usize),
    Body(usize, usize, usize),
    /// The warned, unchecked or checking note under a hunk.
    Marker(usize, usize),
}

#[cfg(test)]
mod tests;
