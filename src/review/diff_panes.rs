use super::ReviewState;
use super::diff_layout::{DiffLine, Stage};

impl ReviewState {
    /// The boxes of the diff panel, from top to bottom; always at least one.
    pub fn diff_panes(&self) -> Vec<DiffPane> {
        if self.pr.staged.is_none() {
            return vec![self.diff_pane(None)];
        }
        let mut panes: Vec<DiffPane> = [Stage::Unstaged, Stage::Staged]
            .into_iter()
            .map(|stage| self.diff_pane(Some(stage)))
            .filter(|pane| !pane.files.is_empty())
            .collect();
        if panes.is_empty() {
            panes.push(self.diff_pane(None));
        }
        panes
    }

    pub fn scroll(&self, stage: Option<Stage>) -> Scroll {
        match stage {
            Some(Stage::Staged) => self.staged_scroll,
            Some(Stage::Unstaged) | None => self.diff_scroll,
        }
    }

    pub fn scroll_mut(&mut self, stage: Option<Stage>) -> &mut Scroll {
        match stage {
            Some(Stage::Staged) => &mut self.staged_scroll,
            Some(Stage::Unstaged) | None => &mut self.diff_scroll,
        }
    }

    pub fn reset_scroll(&mut self) {
        self.diff_scroll = Scroll::default();
        self.staged_scroll = Scroll::default();
    }

    /// The box with every line of the selected files, or only their staged or unstaged ones.
    fn diff_pane(&self, stage: Option<Stage>) -> DiffPane {
        let separators = self.group_or_folder_selected();
        let mut files = Vec::new();
        let mut lines = Vec::new();
        for file in self.selected_files() {
            let file_lines = match stage {
                Some(side) => self.stage_lines(file, side),
                None => self.file_lines(file),
            };
            if file_lines.is_empty() {
                continue;
            }
            files.push(file);
            if separators {
                lines.push(DiffLine::Separator(file));
            }
            lines.extend(file_lines);
        }
        DiffPane {
            stage,
            files,
            lines,
        }
    }
}

/// A box of the diff panel. Local changes have one per stage with changes, a PR has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffPane {
    pub stage: Option<Stage>,
    /// The files with lines in this box.
    pub files: Vec<usize>,
    pub lines: Vec<DiffLine>,
}

/// The first line and column a box of the diff panel shows.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    pub line: usize,
    pub column: usize,
}

#[cfg(test)]
mod tests;
