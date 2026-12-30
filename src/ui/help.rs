use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use crate::app::screen::{Loading, Screen};
use crate::app::{App, Focus};

use super::panel;

/// Whether the app shows a review of local changes.
fn reviewing_local(app: &App) -> bool {
    matches!(&app.screen, Screen::Review(state) if state.pr().source.is_local())
}

fn help_entries(app: &App) -> Vec<(&'static str, &'static str)> {
    let local = reviewing_local(app);
    let mut entries = match &app.screen {
        Screen::Review(_) => {
            let files = app.focus == Focus::Files;
            vec![
                ("Tab  S-Tab  1-5", "next / previous / go to tab"),
                (
                    "h/l  ←/→",
                    if local {
                        "focus file list / unstaged / staged diff"
                    } else {
                        "focus file list / diff"
                    },
                ),
                (
                    "j/k  ↓/↑",
                    if files {
                        "move selection"
                    } else {
                        "scroll diff"
                    },
                ),
                (
                    "PgUp/PgDn",
                    if files {
                        "move a page"
                    } else {
                        "scroll a page"
                    },
                ),
                (
                    "Home/End",
                    if files {
                        "first / last row"
                    } else {
                        "top / bottom of diff"
                    },
                ),
                ("< / >", "scroll diff left / right"),
                (
                    "space",
                    if local {
                        "stage / unstage file, folder or group"
                    } else {
                        "mark file, folder or group reviewed / unreviewed"
                    },
                ),
                ("g / G", "group the tab with AI / ungroup, or group again"),
                ("Enter", "collapse / expand folder or group"),
                (
                    "u",
                    if local {
                        "next unstaged file"
                    } else {
                        "next unreviewed file"
                    },
                ),
                ("f", "go to the parent folder or group"),
                ("/", "search the diff"),
                ("n / N", "next / previous match"),
                ("r", "refresh the PR or local changes"),
                (
                    "Esc",
                    if app.gh_installed {
                        "clear the search, or back to the PR list"
                    } else {
                        "clear the search, or quit"
                    },
                ),
                ("R", "check unchecked hunks again"),
                ("click", "tab/row/panel; again: fold; double: toggle file"),
                ("wheel", "move in the list, scroll the diff"),
            ]
        }
        Screen::Picker(_) => vec![
            ("j/k  ↓/↑", "move selection"),
            ("Enter", "open PR"),
            ("/", "filter PRs, Esc to clear"),
            ("click", "open PR"),
        ],
        Screen::Loading(_) | Screen::Failed(_) => Vec::new(),
    };
    if local {
        entries.extend([
            ("C", "commit the staged files"),
            ("p / P", "git pull / git push"),
        ]);
    } else if matches!(app.screen, Screen::Review(_)) {
        entries.push(("o", "open the PR in the browser"));
        if app.gh_installed {
            entries.push(("A", "approve the PR"));
        }
    }
    entries.extend([("? / Esc", "open / close this help"), ("q", "quit")]);
    entries
}

pub(super) fn key_hints(app: &App) -> String {
    if app.commit_message.is_some() {
        return "type the message  enter: commit  esc: cancel".into();
    }
    if app.approve_prompt.is_some() {
        return "y: approve  any other key: cancel".into();
    }
    if app.help_open {
        return "?/Esc: close help".into();
    }
    if app.searching {
        return "type to search  enter: find  esc: cancel".into();
    }
    let hints = match (&app.screen, app.focus) {
        (Screen::Picker(picker), _) if picker.filtering => {
            return "type to filter  enter: open  esc: clear".into();
        }
        (Screen::Review(_), Focus::Files) if reviewing_local(app) => {
            "space: stage  C: commit  p/P: pull/push  u: next  l: diff  "
        }
        (Screen::Review(_), Focus::Files) => {
            "j/k: move  space: mark  u: next  tab: tabs  l: diff  g: group  "
        }
        (Screen::Review(_), Focus::Diff | Focus::StagedDiff) => {
            "j/k: scroll  /: search  n/N: matches  </>: sideways  h: back  "
        }
        (Screen::Picker(_), _) => "j/k: move  enter: open  /: filter  ",
        (Screen::Failed(_) | Screen::Loading(Loading::Pr | Loading::Local), _) => {
            return format!("{}  ?: help  q: quit", esc_hint(app));
        }
        (Screen::Loading(Loading::PrList), _) => "",
    };
    format!("{hints}?: help  q: quit")
}

/// Where Esc goes from an error or a loading PR: the PR list, or out of prv without gh.
pub(super) fn esc_hint(app: &App) -> &'static str {
    if app.gh_installed {
        "esc: back to the PR list"
    } else {
        "esc: quit"
    }
}

pub(super) fn draw_help(frame: &mut Frame, area: Rect, app: &App) {
    let entries = help_entries(app);
    let key_width = entries
        .iter()
        .map(|(key, _)| key.chars().count())
        .max()
        .unwrap_or(0);
    let desc_width = entries
        .iter()
        .map(|(_, d)| d.chars().count())
        .max()
        .unwrap_or(0);
    // Two columns on a short terminal, when they are not wider than it.
    let too_tall = entries.len() + 2 > usize::from(area.height);
    let two_columns_fit = 2 * (key_width + desc_width + 4) + 2 <= usize::from(area.width);
    let columns = if too_tall && two_columns_fit { 2 } else { 1 };
    let rows = entries.len().div_ceil(columns);
    let lines: Vec<Line> = (0..rows)
        .map(|row| {
            let spans: Vec<Span> = entries
                .iter()
                .skip(row)
                .step_by(rows)
                .flat_map(|(key, desc)| {
                    [
                        Span::raw(format!(" {key:<key_width$}  ")).cyan().bold(),
                        Span::raw(format!("{desc:<desc_width$} ")),
                    ]
                })
                .collect();
            Line::from(spans)
        })
        .collect();
    let width = u16::try_from(columns * (key_width + desc_width + 4) + 2).unwrap_or(u16::MAX);
    let height = u16::try_from(lines.len() + 2).unwrap_or(u16::MAX);
    let popup = area.centered(Constraint::Length(width), Constraint::Length(height));
    let block = panel(" Help ".into(), true).title_bottom(" ?/Esc: close ");
    frame.render_widget(Clear, popup);
    frame.render_widget(Paragraph::new(lines).block(block), popup);
}

#[cfg(test)]
mod tests;
