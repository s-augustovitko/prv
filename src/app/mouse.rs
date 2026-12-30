use std::time::{Duration, Instant};

use ratatui::layout::{Position, Rect};

use crate::github::source::PrArg;
use crate::layout::{diff_areas, inside_border, review_areas, screen_areas};
use crate::review::{ReviewState, Row, Tab};

use super::navigation::{Move, move_in_review, moved, select_row, show_tab};
use super::screen::{Effect, Screen};
use super::{App, DIFF_FOCUS, Focus};

const WHEEL_LINES: isize = 3;

/// Two clicks on the same file row within this time toggle the file, like space.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

impl App {
    /// Whether help, the commit popup or the approve confirm covers the screen.
    fn popup_open(&self) -> bool {
        self.help_open || self.commit_message.is_some() || self.approve_prompt.is_some()
    }

    /// A left click at `now`: opens a PR in the picker; in a review it switches tab, or selects a
    /// row (collapsing it if already selected, toggling a file on a double click) or the diff.
    pub(super) fn click(&mut self, column: u16, row: u16, now: Instant) -> Vec<Effect> {
        if self.popup_open() {
            return Vec::new();
        }
        self.status.clear();
        let last_click = self.last_click.take();
        let click = Position::new(column, row);
        let body = screen_areas(self.size).body;
        match &mut self.screen {
            Screen::Picker(picker) => {
                let rows = inside_border(body);
                if !rows.contains(click) {
                    return Vec::new();
                }
                let clicked = picker.list_offset + usize::from(row - rows.y);
                if let Some(&index) = picker.visible().get(clicked) {
                    let pr = picker.prs[index].pr.clone();
                    return self.start(Some(PrArg::Url(pr)));
                }
            }
            Screen::Review(state) => {
                let areas = review_areas(body, &state.tab_titles());
                if let Some(tab) = areas
                    .tab_titles
                    .iter()
                    .position(|area| area.contains(click))
                {
                    show_tab(state, Tab::ALL[tab]);
                } else if areas.list.contains(click) {
                    return self.click_list(inside_border(areas.list), click, now, last_click);
                } else if let Some(focus) = diff_box_at(state, areas.diff, click) {
                    self.focus = focus;
                }
            }
            Screen::Loading(_) | Screen::Failed(_) => {}
        }
        Vec::new()
    }

    /// A click on the file list: selects the clicked row, collapses it when already selected, or
    /// toggles a file clicked twice within `DOUBLE_CLICK`.
    fn click_list(
        &mut self,
        list_rows: Rect,
        click: Position,
        now: Instant,
        last_click: Option<(Instant, Row)>,
    ) -> Vec<Effect> {
        self.focus = Focus::Files;
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        let rows = state.rows();
        let clicked = state.list_offset + usize::from(click.y.saturating_sub(list_rows.y));
        if !list_rows.contains(click) || clicked >= rows.len() {
            return Vec::new();
        }
        let clicked_row = rows[clicked].clone();
        let double_click = last_click.is_some_and(|(time, last_row)| {
            last_row == clicked_row && now.duration_since(time) <= DOUBLE_CLICK
        });
        let on_file = matches!(clicked_row, Row::File(_));
        if clicked == state.selected && on_file && double_click {
            return self.toggle_mark();
        }
        if clicked == state.selected {
            state.toggle_collapsed();
        } else {
            select_row(state, clicked);
        }
        self.last_click = Some((now, clicked_row));
        Vec::new()
    }

    /// The mouse wheel: moves the selection over a list, or scrolls the diff `WHEEL_LINES` at a
    /// time. `delta` is 1 for down and -1 for up.
    pub(super) fn wheel(&mut self, column: u16, row: u16, delta: isize) {
        if self.popup_open() {
            return;
        }
        let wheel = Position::new(column, row);
        let body = screen_areas(self.size).body;
        match &mut self.screen {
            Screen::Picker(picker) => {
                picker.selected = moved(picker.selected, Move::By(delta), picker.visible().len());
            }
            Screen::Review(state) => {
                let areas = review_areas(body, &state.tab_titles());
                if areas.list.contains(wheel) {
                    move_in_review(state, Focus::Files, Move::By(delta));
                } else if let Some(focus) = diff_box_at(state, areas.diff, wheel) {
                    move_in_review(state, focus, Move::By(delta * WHEEL_LINES));
                }
            }
            Screen::Loading(_) | Screen::Failed(_) => {}
        }
    }
}

/// The focus of the diff box under the mouse, inside the `diff` panel.
fn diff_box_at(state: &ReviewState, diff: Rect, mouse: Position) -> Option<Focus> {
    diff_areas(diff, state.diff_panes().len())
        .into_iter()
        .zip(DIFF_FOCUS)
        .find_map(|(area, focus)| area.contains(mouse).then_some(focus))
}

#[cfg(test)]
mod tests;
