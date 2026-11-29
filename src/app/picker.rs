use ratatui::crossterm::event::KeyCode;

use crate::github::{PrArg, PrSummary};

use super::App;
use super::navigation::{Move, moved};
use super::screen::{Effect, Screen};

impl App {
    pub(super) fn picker_key(&mut self, code: KeyCode) -> Vec<Effect> {
        let Screen::Picker(picker) = &mut self.screen else {
            return Vec::new();
        };
        if picker.filtering {
            match code {
                KeyCode::Char(c) => picker.filter.push(c),
                KeyCode::Backspace => {
                    picker.filter.pop();
                }
                KeyCode::Esc => {
                    picker.filter.clear();
                    picker.filtering = false;
                }
                KeyCode::Enter | KeyCode::Down | KeyCode::Up => {}
                _ => return Vec::new(),
            }
            if !matches!(code, KeyCode::Enter | KeyCode::Down | KeyCode::Up) {
                picker.selected = 0;
                return Vec::new();
            }
        }
        let step = match code {
            KeyCode::Char('/') => {
                picker.filtering = true;
                return Vec::new();
            }
            KeyCode::Esc => {
                picker.filter.clear();
                picker.selected = 0;
                return Vec::new();
            }
            KeyCode::Char('j') | KeyCode::Down => Move::By(1),
            KeyCode::Char('k') | KeyCode::Up => Move::By(-1),
            KeyCode::Enter => {
                let Some(&index) = picker.visible().get(picker.selected) else {
                    return Vec::new();
                };
                let pr = picker.prs[index].pr.clone();
                return self.start(Some(PrArg::Url(pr)));
            }
            _ => return Vec::new(),
        };
        picker.selected = moved(picker.selected, step, picker.visible().len());
        Vec::new()
    }
}

pub struct PickerState {
    pub prs: Vec<PrSummary>,
    /// Index into `visible()`.
    pub selected: usize,
    /// Text typed after `/`; only PRs containing it are listed.
    pub filter: String,
    /// Whether keys type into the filter.
    pub filtering: bool,
    /// First visible row.
    pub list_offset: usize,
}

impl PickerState {
    pub fn new(prs: Vec<PrSummary>) -> PickerState {
        PickerState {
            prs,
            selected: 0,
            filter: String::new(),
            filtering: false,
            list_offset: 0,
        }
    }

    /// Indexes of the PRs whose repo, number, title or author contain the filter, ignoring case.
    pub fn visible(&self) -> Vec<usize> {
        let filter = self.filter.to_lowercase();
        self.prs
            .iter()
            .enumerate()
            .filter(|(_, summary)| summary.label().to_lowercase().contains(&filter))
            .map(|(index, _)| index)
            .collect()
    }
}

#[cfg(test)]
mod tests;
