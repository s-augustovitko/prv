use ratatui::crossterm::event::KeyCode;

use crate::review::ReviewState;

use super::screen::Screen;
use super::{App, Focus};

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
        if jump_to_match(state, jump) {
            self.focus = Focus::Diff;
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

/// Scrolls the diff so a search match is its first line; false when nothing matches.
fn jump_to_match(state: &mut ReviewState, jump: Jump) -> bool {
    let matches = state.search_matches();
    let here = state.diff_scroll;
    let target = match jump {
        Jump::FromHere => matches.iter().find(|&&m| m >= here).or(matches.first()),
        Jump::Next => matches.iter().find(|&&m| m > here).or(matches.first()),
        Jump::Previous => matches.iter().rev().find(|&&m| m < here).or(matches.last()),
    };
    let Some(&target) = target else {
        return false;
    };
    state.diff_scroll = target;
    true
}

#[cfg(test)]
mod tests;
