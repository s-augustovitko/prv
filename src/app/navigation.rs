use crate::review::{ReviewState, Row, Tab};

use super::Focus;

/// Keeps what the reviewer was looking at when a PR is refreshed: the tab, the selected file,
/// the scroll, the search and a running grouping. Removed groups stay removed; groups shown
/// stay shown, with their and their folders' collapsed state while the groups are the same.
/// Folders collapsed outside groups stay collapsed.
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
    new.diff_hscroll = old.diff_hscroll;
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
        Focus::Diff => {
            state.diff_scroll = moved(state.diff_scroll, step, state.diff_line_count());
        }
    }
}

/// Selects row `index`; the diff scroll resets when another row gets selected.
pub(super) fn select_row(state: &mut ReviewState, index: usize) {
    if index != state.selected {
        state.selected = index;
        state.diff_scroll = 0;
        state.diff_hscroll = 0;
    }
}

pub(super) fn selected_row(state: &ReviewState) -> Option<Row> {
    state.rows().get(state.selected).cloned()
}

/// Selects `before` again after the rows changed, or the nearest row when it is gone; the diff
/// scroll resets only when another file ends up selected.
pub(super) fn keep_selection(state: &mut ReviewState, before: Option<&Row>) {
    let rows = state.rows();
    state.selected = before
        .and_then(|row| rows.iter().position(|other| other == row))
        .unwrap_or_else(|| state.selected.min(rows.len().saturating_sub(1)));
    if rows.get(state.selected) != before {
        state.diff_scroll = 0;
        state.diff_hscroll = 0;
    }
}

pub(super) fn show_tab(state: &mut ReviewState, tab: Tab) {
    state.tab = tab;
    state.selected = 0;
    state.diff_scroll = 0;
    state.diff_hscroll = 0;
}

pub(super) fn next_tab(tab: Tab, step: isize) -> Tab {
    let index = Tab::ALL.iter().position(|&t| t == tab).unwrap_or(0);
    let len = Tab::ALL.len();
    Tab::ALL[(index + len).saturating_add_signed(step) % len]
}

#[cfg(test)]
mod tests;
