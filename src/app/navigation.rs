use crate::layout::{inside_border, review_areas, screen_areas, window_start};
use crate::review::diff_panes::DiffPane;
use crate::review::{ReviewState, Row, Tab};

use super::screen::Screen;
use super::{App, Focus};

impl App {
    /// Scrolls the list so the selected row stays on screen, and moves the focus up when the
    /// bottom box of the diff is gone.
    pub(super) fn follow_selection(&mut self) {
        let body = screen_areas(self.size).body;
        match &mut self.screen {
            Screen::Picker(picker) => {
                let height = usize::from(inside_border(body).height);
                let rows = picker.visible().len();
                picker.list_offset =
                    window_start(picker.list_offset, picker.selected, height, rows);
            }
            Screen::Review(state) => {
                let list = review_areas(body, &state.tab_titles()).list;
                let height = usize::from(inside_border(list).height);
                let rows = state.rows().len();
                state.list_offset = window_start(state.list_offset, state.selected, height, rows);
                if self.focus == Focus::StagedDiff && state.diff_panes().len() == 1 {
                    self.focus = Focus::Diff;
                }
            }
            Screen::Loading(_) | Screen::Failed(_) => {}
        }
    }
}

/// Keeps what the reviewer was looking at when a PR is refreshed: tab, selection, scroll,
/// search, running grouping, shown or removed groups, and collapsed groups and folders.
pub(super) fn keep_view(old: &ReviewState, new: &mut ReviewState) {
    new.tab = old.tab;
    new.search.clone_from(&old.search);
    new.grouping_running = old.grouping_running;
    if old.groups.is_none() {
        new.groups = None;
    }
    if new.groups == old.groups {
        new.collapsed.clone_from(&old.collapsed);
    } else {
        new.collapsed = old
            .collapsed
            .iter()
            .filter(|row| row.is_ungrouped_folder())
            .cloned()
            .collect();
    }
    let selected = match selected_row(old) {
        Some(Row::File(file)) => {
            let path = &old.pr().files[file].path;
            new.pr()
                .files
                .iter()
                .position(|diff| &diff.path == path)
                .map(Row::File)
        }
        row => row,
    };
    new.selected = old.selected;
    new.list_offset = old.list_offset;
    new.diff_scroll = old.diff_scroll;
    new.staged_scroll = old.staged_scroll;
    keep_selection(new, selected.as_ref());
}

#[derive(Copy, Clone)]
pub(super) enum Move {
    By(isize),
    Start,
    End,
}

pub(super) fn moved(current: usize, step: Move, len: usize) -> usize {
    let last = len.saturating_sub(1);
    match step {
        Move::By(delta) => current.saturating_add_signed(delta).min(last),
        Move::Start => 0,
        Move::End => last,
    }
}

pub(super) fn move_in_review(state: &mut ReviewState, focus: Focus, step: Move) {
    match focus {
        Focus::Files => select_row(state, moved(state.selected, step, state.rows().len())),
        Focus::Diff | Focus::StagedDiff => {
            let pane = focused_pane(state, focus);
            let scroll = state.scroll_mut(pane.stage);
            scroll.line = moved(scroll.line, step, pane.lines.len());
        }
    }
}

/// Scrolls the focused box of the diff, or the top one, sideways up to its longest line.
pub(super) fn scroll_sideways(state: &mut ReviewState, focus: Focus, columns: isize) {
    let pane = focused_pane(state, focus);
    let width = state.diff_width(&pane.lines);
    let scroll = state.scroll_mut(pane.stage);
    scroll.column = moved(scroll.column, Move::By(columns), width);
}

/// The box of the diff that has the focus, or the top one.
fn focused_pane(state: &ReviewState, focus: Focus) -> DiffPane {
    let mut panes = state.diff_panes();
    let bottom = panes.len() - 1;
    panes.swap_remove(focused_box(focus).min(bottom))
}

/// The index of the diff box that has the focus; the top one while the file list has it.
pub(super) fn focused_box(focus: Focus) -> usize {
    usize::from(focus == Focus::StagedDiff)
}

/// `follow_selection` corrects the focus when the diff has only one box.
pub(super) fn next_focus(focus: Focus) -> Focus {
    match focus {
        Focus::Files => Focus::Diff,
        Focus::Diff | Focus::StagedDiff => Focus::StagedDiff,
    }
}

pub(super) fn previous_focus(focus: Focus) -> Focus {
    match focus {
        Focus::StagedDiff => Focus::Diff,
        Focus::Diff | Focus::Files => Focus::Files,
    }
}

/// Selects row `index`; the diff scroll resets when another row gets selected.
pub(super) fn select_row(state: &mut ReviewState, index: usize) {
    if index != state.selected {
        state.selected = index;
        state.reset_scroll();
    }
}

pub(super) fn selected_row(state: &ReviewState) -> Option<Row> {
    state.rows().get(state.selected).cloned()
}

/// The row of the folder or group the selected row is in; none at the top of the list.
pub(super) fn parent_row(state: &ReviewState) -> Option<usize> {
    let rows = state.tree_rows();
    let depth = rows.get(state.selected)?.depth;
    rows[..state.selected]
        .iter()
        .rposition(|row| row.depth < depth)
}

/// Selects `before` again after the rows changed, or the nearest row when it is gone; the diff
/// scroll resets only when another file ends up selected.
pub(super) fn keep_selection(state: &mut ReviewState, before: Option<&Row>) {
    let rows = state.rows();
    state.selected = before
        .and_then(|row| rows.iter().position(|other| other == row))
        .unwrap_or_else(|| state.selected.min(rows.len().saturating_sub(1)));
    if rows.get(state.selected) != before {
        state.reset_scroll();
    }
}

pub(super) fn show_tab(state: &mut ReviewState, tab: Tab) {
    state.tab = tab;
    state.selected = 0;
    state.reset_scroll();
}

pub(super) fn next_tab(tab: Tab, step: isize) -> Tab {
    let index = Tab::ALL.iter().position(|&t| t == tab).unwrap_or(0);
    let len = Tab::ALL.len();
    Tab::ALL[(index + len).saturating_add_signed(step) % len]
}

#[cfg(test)]
mod tests;
