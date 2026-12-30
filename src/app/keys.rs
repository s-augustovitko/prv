use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::github::source::Source;
use crate::local::actions::GitAction;
use crate::review::Tab;

use super::navigation::{
    Move, move_in_review, next_focus, next_tab, parent_row, previous_focus, scroll_sideways,
    select_row, show_tab,
};
use super::screen::{Effect, Loading, Screen};
use super::search::Jump;
use super::{App, Focus, REFRESHING};

const ALL_REVIEWED: &str = "Every file in this tab is reviewed";
const ALL_STAGED: &str = "Every file in this tab is staged";
const NO_PAGE_TO_OPEN: &str = "Local changes have no page to open";

const PAGE: isize = 10;

const HSCROLL_STEP: isize = 8;

impl App {
    pub(super) fn key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if key.kind != KeyEventKind::Press {
            return Vec::new();
        }
        self.status.clear();
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return self.quit();
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Vec::new();
        }
        if self.help_open {
            if matches!(key.code, KeyCode::Char('?') | KeyCode::Esc) {
                self.help_open = false;
            }
            return Vec::new();
        }
        if let Some(pr) = self.approve_prompt.take() {
            return self.answer_approval(pr, key.code);
        }
        if self.commit_message.is_some() {
            return self.commit_key(key.code);
        }
        if self.typing() {
            return self.type_key(key.code);
        }
        match key.code {
            KeyCode::Char('?') => {
                self.help_open = true;
                Vec::new()
            }
            KeyCode::Char('q') => self.quit(),
            _ => match self.screen {
                Screen::Picker(_) => self.picker_key(key.code),
                Screen::Review(_) => self.review_key(key),
                Screen::Failed(_) | Screen::Loading(Loading::Pr | Loading::Local)
                    if key.code == KeyCode::Esc =>
                {
                    self.back_to_list()
                }
                Screen::Loading(_) | Screen::Failed(_) => Vec::new(),
            },
        }
    }

    /// Whether keys type text: into the picker filter or the diff search.
    fn typing(&self) -> bool {
        self.searching || matches!(&self.screen, Screen::Picker(picker) if picker.filtering)
    }

    fn type_key(&mut self, code: KeyCode) -> Vec<Effect> {
        if matches!(self.screen, Screen::Picker(_)) {
            return self.picker_key(code);
        }
        self.search_key(code);
        Vec::new()
    }

    fn review_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let focus = self.focus;
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        let shift_tab = key.code == KeyCode::BackTab
            || (key.code == KeyCode::Tab && key.modifiers.contains(KeyModifiers::SHIFT));
        match key.code {
            _ if shift_tab => show_tab(state, next_tab(state.tab, -1)),
            KeyCode::Tab => show_tab(state, next_tab(state.tab, 1)),
            KeyCode::Char(c @ '1'..='5') => show_tab(state, Tab::ALL[c as usize - '1' as usize]),
            KeyCode::Char('h') | KeyCode::Left => self.focus = previous_focus(focus),
            KeyCode::Char('l') | KeyCode::Right => self.focus = next_focus(focus),
            KeyCode::Char('j') | KeyCode::Down => move_in_review(state, focus, Move::By(1)),
            KeyCode::Char('k') | KeyCode::Up => move_in_review(state, focus, Move::By(-1)),
            KeyCode::PageDown => move_in_review(state, focus, Move::By(PAGE)),
            KeyCode::PageUp => move_in_review(state, focus, Move::By(-PAGE)),
            KeyCode::Home => move_in_review(state, focus, Move::Start),
            KeyCode::End => move_in_review(state, focus, Move::End),
            KeyCode::Char('>') => scroll_sideways(state, focus, HSCROLL_STEP),
            KeyCode::Char('<') => scroll_sideways(state, focus, -HSCROLL_STEP),
            KeyCode::Char(' ') => return self.toggle_mark(),
            KeyCode::Char('C') => self.open_commit_popup(),
            KeyCode::Char('p') => return self.run_git(GitAction::Pull),
            KeyCode::Char('P') => return self.run_git(GitAction::Push),
            KeyCode::Char('A') => self.ask_approval(),
            KeyCode::Enter => state.toggle_collapsed(),
            KeyCode::Char('/') => {
                state.search.clear();
                self.searching = true;
            }
            KeyCode::Char('n') => self.find(Jump::Next),
            KeyCode::Char('N') => self.find(Jump::Previous),
            KeyCode::Char('u') => match state.next_unreviewed_file() {
                Some(file) => {
                    let row = state.reveal(file).unwrap_or(state.selected);
                    select_row(state, row);
                    self.focus = Focus::Files;
                }
                None if state.pr().source.is_local() => self.status = ALL_STAGED.into(),
                None => self.status = ALL_REVIEWED.into(),
            },
            KeyCode::Char('f') => {
                if let Some(row) = parent_row(state) {
                    select_row(state, row);
                    self.focus = Focus::Files;
                }
            }
            KeyCode::Char('o') => match &state.pr().source {
                Source::Pr(pr) => return vec![Effect::OpenInBrowser(pr.clone())],
                Source::Local(_) => self.status = NO_PAGE_TO_OPEN.into(),
            },
            KeyCode::Char('r') => {
                let arg = state.pr().source.arg();
                // A reload while git changes the index could make git fail on its lock.
                if self.refuse_while_busy() {
                    return Vec::new();
                }
                self.status = REFRESHING.into();
                return vec![self.open_pr(arg)];
            }
            KeyCode::Esc if !state.search.is_empty() => state.search.clear(),
            KeyCode::Esc => return self.back_to_list(),
            KeyCode::Char('g') => return self.toggle_grouping(),
            KeyCode::Char('G') => return self.regroup(),
            KeyCode::Char('R') => return self.retry_unchecked(),
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
