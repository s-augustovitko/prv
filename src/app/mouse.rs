use ratatui::layout::Position;

use crate::github::PrArg;
use crate::layout::{inside_border, review_areas, screen_areas};
use crate::review::Tab;

use super::navigation::{Move, move_in_review, moved, select_row, show_tab};
use super::screen::{Effect, Screen};
use super::{App, Focus};

const WHEEL_LINES: isize = 3;

impl App {
    /// A left click: opens a PR in the picker; in a review it switches tab, focuses the file list
    /// (selecting the clicked row, or collapsing it when already selected) or focuses the diff.
    pub(super) fn click(&mut self, column: u16, row: u16) -> Vec<Effect> {
        self.status.clear();
        if self.help_open {
            return Vec::new();
        }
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
                let list_rows = inside_border(areas.list);
                if let Some(tab) = areas
                    .tab_titles
                    .iter()
                    .position(|area| area.contains(click))
                {
                    show_tab(state, Tab::ALL[tab]);
                } else if areas.list.contains(click) {
                    self.focus = Focus::Files;
                    if list_rows.contains(click) {
                        let clicked = state.list_offset + usize::from(row - list_rows.y);
                        if clicked == state.selected {
                            state.toggle_collapsed();
                        } else if clicked < state.rows().len() {
                            select_row(state, clicked);
                        }
                    }
                } else if areas.diff.contains(click) {
                    self.focus = Focus::Diff;
                }
            }
            Screen::Loading(_) | Screen::Failed(_) => {}
        }
        Vec::new()
    }

    /// The mouse wheel: moves the selection over a list, or scrolls the diff `WHEEL_LINES` at a
    /// time. `delta` is 1 for down and -1 for up.
    pub(super) fn wheel(&mut self, column: u16, row: u16, delta: isize) {
        if self.help_open {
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
                } else if areas.diff.contains(wheel) {
                    move_in_review(state, Focus::Diff, Move::By(delta * WHEEL_LINES));
                }
            }
            Screen::Loading(_) | Screen::Failed(_) => {}
        }
    }
}

#[cfg(test)]
mod tests;
