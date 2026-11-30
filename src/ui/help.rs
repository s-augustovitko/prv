use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use crate::app::{App, Focus, Loading, Screen};

use super::panel;

fn help_entries(app: &App) -> Vec<(&'static str, &'static str)> {
    let mut entries = match &app.screen {
        Screen::Review(_) => {
            let files = app.focus == Focus::Files;
            vec![
                ("Tab  S-Tab  1-5", "next / previous / go to tab"),
                ("h/l  ←/→", "focus file list / diff"),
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
                ("space", "mark file, folder or group reviewed / unreviewed"),
                ("g", "group files with AI / ungroup"),
                ("G", "ask the AI to group files again"),
                ("Enter", "collapse / expand folder or group"),
                ("u", "next unreviewed file"),
                ("/", "search the diff"),
                ("n / N", "next / previous match"),
                ("r", "refresh the PR or local changes"),
                ("o", "open the PR in the browser (PRs only)"),
                ("Esc", "clear the search, or back to the PR list"),
                ("c", "switch local / cloud"),
                ("R", "check unchecked hunks again"),
                ("click", "tab, row or panel; again: fold folder or group"),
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
    entries.extend([("? / Esc", "open / close this help"), ("q", "quit")]);
    entries
}

pub(super) fn key_hints(app: &App) -> String {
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
        (Screen::Review(_), Focus::Files) => {
            "j/k: move  space: mark  u: next  tab: tabs  l: diff  g: group  "
        }
        (Screen::Review(_), Focus::Diff) => {
            "j/k: scroll  /: search  n/N: matches  </>: sideways  h: files  "
        }
        (Screen::Picker(_), _) => "j/k: move  enter: open  /: filter  ",
        (Screen::Failed(_) | Screen::Loading(Loading::Pr | Loading::Local), _) => {
            "esc: back to the PR list  "
        }
        (Screen::Loading(Loading::PrList), _) => "",
    };
    format!("{hints}?: help  q: quit")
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
