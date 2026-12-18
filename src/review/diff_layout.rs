use crate::diff::{FileContent, Hunk, expand_tabs};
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

    /// Whether the root, a group or a folder is selected, so the diff starts each file with a separator line.
    fn group_or_folder_selected(&self) -> bool {
        matches!(
            self.rows().get(self.selected),
            Some(Row::Root | Row::GroupHeading(_) | Row::Folder { .. })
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
            if self.pr.split_hunks.contains_key(&self.pr.files[file].path) {
                layout.extend(self.stage_lines(file, Stage::Unstaged));
                layout.extend(self.stage_lines(file, Stage::Staged));
                continue;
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

    /// A section of a partly staged file: its title, then the hunks of this tab, each with the
    /// notes of the hunks it belongs to. A hunk that belongs to none counts as a real change.
    fn stage_lines(&self, file: usize, side: Stage) -> Vec<DiffLine> {
        let in_tab = self.hunks_in_tab(file, self.tab);
        let mut lines = vec![DiffLine::StageTitle(file, side)];
        for (stage_hunk, hunk_lines) in self.stage_hunks(file, side).iter().enumerate() {
            let combined = self.combined_hunks_of(file, side, hunk_lines);
            let shown = if combined.is_empty() {
                self.tab != Tab::NoOps
            } else {
                combined.iter().any(|hunk| in_tab.contains(hunk))
            };
            if !shown {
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

    pub fn diff_line_count(&self) -> usize {
        self.diff_layout().len()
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
            | DiffLine::Marker(..)
            | DiffLine::StageTitle(..)
            | DiffLine::StageMarker(..) => None,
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
    /// The title of a partly staged file's staged or unstaged section.
    StageTitle(usize, Stage),
    StageHeader(usize, Stage, usize),
    StageBody(usize, Stage, usize, usize),
    /// The note of a hunk under the staged or unstaged hunk it overlaps, as the last index.
    StageMarker(usize, Stage, usize, usize),
}

/// The staged or the unstaged changes of a partly staged file.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Staged,
    Unstaged,
}

#[cfg(test)]
mod tests;
