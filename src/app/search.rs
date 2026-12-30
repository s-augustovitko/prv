use ratatui::crossterm::event::KeyCode;

use crate::review::ReviewState;

use super::navigation::focused_box;
use super::screen::Screen;
use super::{App, DIFF_FOCUS, Focus};

impl App {
    pub(super) fn search_key(&mut self, code: KeyCode) {
        let Screen::Review(state) = &mut self.screen else {
            self.searching = false;
            return;
        };
        match code {
            KeyCode::Char(c) => state.search.push(c),
            KeyCode::Backspace => {
                state.search.pop();
            }
            KeyCode::Esc => {
                state.search.clear();
                self.searching = false;
            }
            KeyCode::Enter => {
                self.searching = false;
                self.find(Jump::FromHere);
            }
            _ => {}
        }
    }

    /// Scrolls the diff to a search match and focuses it, or says nothing matches.
    pub(super) fn find(&mut self, jump: Jump) {
        let Screen::Review(state) = &mut self.screen else {
            return;
        };
        if state.search.is_empty() {
            return;
        }
        if let Some(focus) = jump_to_match(state, self.focus, jump) {
            self.focus = focus;
        } else {
            self.status = format!("No matches for \"{}\"", state.search);
        }
    }
}

#[derive(Copy, Clone)]
pub(super) enum Jump {
    /// The first match at or after the top of the diff.
    FromHere,
    Next,
    Previous,
}

/// Scrolls the diff box of a search match so the match is its first line, and returns the focus of
/// that box; none when nothing matches.
fn jump_to_match(state: &mut ReviewState, focus: Focus, jump: Jump) -> Option<Focus> {
    let matches = state.search_matches();
    let panes = state.diff_panes();
    let current = focused_box(focus);
    let here = (current, state.scroll(panes.get(current)?.stage).line);
    let target = match jump {
        Jump::FromHere => matches.iter().find(|&&m| m >= here).or(matches.first()),
        Jump::Next => matches.iter().find(|&&m| m > here).or(matches.first()),
        Jump::Previous => matches.iter().rev().find(|&&m| m < here).or(matches.last()),
    };
    let &(pane, line) = target?;
    state.scroll_mut(panes[pane].stage).line = line;
    Some(DIFF_FOCUS[pane])
}

#[cfg(test)]
mod tests;
