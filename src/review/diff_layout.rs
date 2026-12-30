use crate::diff::{FileContent, Hunk, expand_tabs};
use crate::layout::text_width;
use crate::verdict::Verdict;

use super::{MarkKind, ReviewState, Row, Tab};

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

    /// Whether the root, a group or a folder is selected, so the diff starts each file with a separator line.
    pub(super) fn group_or_folder_selected(&self) -> bool {
        matches!(
            self.rows().get(self.selected),
            Some(Row::Root | Row::GroupHeading(_) | Row::Folder { .. })
        )
    }

    /// Every line of `file` in this tab.
    pub(super) fn file_lines(&self, file: usize) -> Vec<DiffLine> {
        if !matches!(self.pr.files[file].content, FileContent::Hunks(_)) {
            return vec![DiffLine::Description(file)];
        }
        let mut lines = Vec::new();
        let hidden = self.hidden_noop_hunks(file);
        if hidden > 0 {
            lines.push(DiffLine::HiddenNote(hidden));
        }
        for hunk in self.hunks_in_tab(file, self.tab) {
            lines.push(DiffLine::Header(file, hunk));
            let count = self.hunks(file)[hunk].lines.len();
            lines.extend((0..count).map(|line| DiffLine::Body(file, hunk, line)));
            if self.verdict(file, hunk).is_some_and(Verdict::has_marker) {
                lines.push(DiffLine::Marker(file, hunk));
            }
        }
        lines
    }

    /// The staged or unstaged lines of `file`; none when it has no changes on that side.
    pub(super) fn stage_lines(&self, file: usize, side: Stage) -> Vec<DiffLine> {
        if self.pr.split_hunks.contains_key(&self.pr.files[file].path) {
            return self.split_lines(file, side);
        }
        // Without hunks there is nothing to split, so both sides describe the file.
        let without_hunks = !matches!(self.pr.files[file].content, FileContent::Hunks(_));
        let on_both_sides = self.is_partly_staged(file) && without_hunks;
        let file_side = if self.is_reviewed(file, MarkKind::Real) {
            Stage::Staged
        } else {
            Stage::Unstaged
        };
        if on_both_sides || file_side == side {
            return self.file_lines(file);
        }
        Vec::new()
    }

    /// One side of a partly staged file: the hunks of this tab, each with the notes of the hunks
    /// it belongs to. A hunk that belongs to none counts as a real change.
    fn split_lines(&self, file: usize, side: Stage) -> Vec<DiffLine> {
        let stage_hunks = self.stage_hunks(file, side);
        if stage_hunks.is_empty() && self.tab != Tab::NoOps {
            return vec![DiffLine::StageDescription(file, side)];
        }
        let in_tab = self.hunks_in_tab(file, self.tab);
        let mut hidden = 0;
        let mut lines = Vec::new();
        for (stage_hunk, hunk_lines) in stage_hunks.iter().enumerate() {
            let combined = self.combined_hunks_of(file, side, hunk_lines);
            let shown = if combined.is_empty() {
                self.tab != Tab::NoOps
            } else {
                combined.iter().any(|hunk| in_tab.contains(hunk))
            };
            if !shown {
                hidden += 1;
                continue;
            }
            lines.push(DiffLine::StageHeader(file, side, stage_hunk));
            let count = hunk_lines.lines.len();
            lines.extend((0..count).map(|line| DiffLine::StageBody(file, side, stage_hunk, line)));
            for hunk in combined {
                if self.verdict(file, hunk).is_some_and(Verdict::has_marker) {
                    lines.push(DiffLine::StageMarker(file, side, stage_hunk, hunk));
                }
            }
        }
        if hidden > 0 && self.tab != Tab::NoOps {
            lines.insert(0, DiffLine::HiddenNote(hidden));
        }
        lines
    }

    /// The hunks of `file` that a staged or unstaged `hunk` overlaps: staged hunks start from the
    /// same old lines, unstaged ones end in the same new lines.
    fn combined_hunks_of(&self, file: usize, side: Stage, hunk: &Hunk) -> Vec<usize> {
        let lines = |hunk: &Hunk| {
            let (old, new) = hunk.line_ranges()?;
            Some(match side {
                Stage::Staged => old,
                Stage::Unstaged => new,
            })
        };
        let Some(target) = lines(hunk) else {
            return Vec::new();
        };
        let hunks = self.hunks(file);
        (0..hunks.len())
            .filter(|&combined| {
                lines(&hunks[combined])
                    .is_some_and(|range| range.start < target.end && target.start < range.end)
            })
            .collect()
    }

    /// The staged or unstaged hunks of a partly staged file; none for any other file.
    pub fn stage_hunks(&self, file: usize, side: Stage) -> &[Hunk] {
        let Some(split) = self.pr.split_hunks.get(&self.pr.files[file].path) else {
            return &[];
        };
        match side {
            Stage::Staged => &split.staged,
            Stage::Unstaged => &split.unstaged,
        }
    }

    /// The searchable text of a diff line: file paths, hunk headers and hunk lines.
    fn diff_line_text(&self, line: DiffLine) -> Option<&str> {
        match line {
            DiffLine::Separator(file) => Some(&self.pr.files[file].path),
            DiffLine::Header(file, hunk) => Some(&self.hunks(file)[hunk].header),
            DiffLine::Body(file, hunk, line) => Some(&self.hunks(file)[hunk].lines[line]),
            DiffLine::StageHeader(file, side, hunk) => {
                Some(&self.stage_hunks(file, side)[hunk].header)
            }
            DiffLine::StageBody(file, side, hunk, line) => {
                Some(&self.stage_hunks(file, side)[hunk].lines[line])
            }
            DiffLine::HiddenNote(_)
            | DiffLine::Description(_)
            | DiffLine::StageDescription(..)
            | DiffLine::Marker(..)
            | DiffLine::StageMarker(..) => None,
        }
    }

    /// `(box, line)` indexes of the diff lines whose text contains `search`, ignoring case; none
    /// for an empty search.
    pub fn search_matches(&self) -> Vec<(usize, usize)> {
        if self.search.is_empty() {
            return Vec::new();
        }
        let search = self.search.to_lowercase();
        let is_match = |line: DiffLine| {
            self.diff_line_text(line)
                .is_some_and(|text| expand_tabs(text).to_lowercase().contains(&search))
        };
        let mut matches = Vec::new();
        for (pane_index, pane) in self.diff_panes().iter().enumerate() {
            for (line_index, &line) in pane.lines.iter().enumerate() {
                if is_match(line) {
                    matches.push((pane_index, line_index));
                }
            }
        }
        matches
    }

    /// The widest searchable line of `lines` in drawn columns, to stop scrolling sideways past it.
    pub fn diff_width(&self, lines: &[DiffLine]) -> usize {
        lines
            .iter()
            // File bars are not scrolled sideways, so they do not count.
            .filter(|line| !matches!(line, DiffLine::Separator(_)))
            .filter_map(|line| self.diff_line_text(*line))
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
    /// What changed on one side of a partly staged file without hunks there, like a staged rename.
    StageDescription(usize, Stage),
    Header(usize, usize),
    Body(usize, usize, usize),
    /// The warned, unchecked or checking note under a hunk.
    Marker(usize, usize),
    StageHeader(usize, Stage, usize),
    StageBody(usize, Stage, usize, usize),
    /// The note of a hunk under the staged or unstaged hunk it overlaps, as the last index.
    StageMarker(usize, Stage, usize, usize),
}

/// The staged or the unstaged local changes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Staged,
    Unstaged,
}

#[cfg(test)]
mod tests;
