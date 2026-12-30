use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph, Tabs};

use crate::app::picker::PickerState;
use crate::app::screen::Screen;
use crate::app::{App, Focus};
use crate::layout::{review_areas, screen_areas};
use crate::review::{ReviewState, Tab};

mod diff;
mod file_list;
mod help;
mod prompt;
#[cfg(test)]
mod test_helpers;

use diff::draw_diff;
use file_list::draw_file_list;
use help::{draw_help, esc_hint, key_hints};
use prompt::{draw_approve_prompt, draw_commit_prompt};

pub fn draw(frame: &mut Frame, app: &App) {
    let areas = screen_areas(frame.area());
    let (header, body, status, hints) = (areas.header, areas.body, areas.status, areas.hints);
    let provider = provider_label(app);
    let provider_width = u16::try_from(provider.chars().count()).unwrap_or(u16::MAX);
    let [title_area, provider_area] = header.layout(&Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(provider_width),
    ]));
    frame.render_widget(Paragraph::new(header_line(app)), title_area);
    frame.render_widget(Paragraph::new(provider).cyan().bold(), provider_area);
    match &app.screen {
        Screen::Loading(loading) => frame.render_widget(Paragraph::new(loading.message()), body),
        Screen::Failed(error) => {
            let mut text = Text::from(error.as_str()).red();
            text.push_line("");
            text.push_line(format!("{}  q: quit", esc_hint(app)));
            frame.render_widget(Paragraph::new(text), body);
        }
        Screen::Picker(picker) => draw_picker(frame, body, picker),
        Screen::Review(state) => draw_review(
            frame,
            body,
            ReviewView {
                state,
                focus: app.focus,
                searching: app.searching,
            },
        ),
    }
    frame.render_widget(Paragraph::new(status_text(app)).yellow(), status);
    frame.render_widget(Paragraph::new(key_hints(app)).dark_gray(), hints);
    if app.help_open {
        draw_help(frame, frame.area(), app);
    }
    if let Some(message) = &app.commit_message {
        let staged_files = match &app.screen {
            Screen::Review(state) => state.staged_file_count(),
            _ => 0,
        };
        draw_commit_prompt(frame, frame.area(), message, staged_files);
    }
    if let Some(pr) = &app.approve_prompt {
        draw_approve_prompt(frame, frame.area(), pr);
    }
}

fn header_line(app: &App) -> Line<'static> {
    let pr = match &app.screen {
        Screen::Review(state) => format!("  {}  {}", state.pr().source.label(), state.pr().title),
        _ => String::new(),
    };
    Line::from(vec![Span::raw("prv").bold(), Span::raw(pr)])
}

/// What checks the hunks, shown on the right of the header so a long title cannot hide it.
fn provider_label(app: &App) -> String {
    format!(" [{}]", app.check_label())
}

fn status_text(app: &App) -> String {
    let mut parts = Vec::new();
    if let Screen::Review(state) = &app.screen {
        let (done, total) = state.checking_progress();
        if done < total {
            parts.push(format!("checking {done}/{total} hunks…"));
        }
        if state.running_grouping.is_some() {
            parts.push("grouping…".into());
        }
    }
    if !app.status.is_empty() {
        parts.push(app.status.clone());
    }
    if !app.gh_installed {
        parts.push("Install gh for the full feature set".into());
    }
    parts.join("  ")
}

fn panel(title: String, focused: bool) -> Block<'static> {
    let border = if focused {
        Style::new().fg(Color::Green).bold()
    } else {
        Style::new().fg(Color::DarkGray)
    };
    Block::bordered().title(title).border_style(border)
}

fn draw_picker(frame: &mut Frame, area: Rect, picker: &PickerState) {
    let mut block = panel(" Pull requests ".into(), true);
    if picker.filtering || !picker.filter.is_empty() {
        let cursor = if picker.filtering { "█" } else { "" };
        let filter = Line::from(format!(" /{}{cursor} ", picker.filter))
            .style(Style::new().fg(Color::Black).bg(Color::Yellow).bold());
        block = block.title_bottom(filter);
    }
    let inner = block.inner(area);
    let height = inner.height as usize;
    let visible = picker.visible();
    let lines: Vec<Line> = if visible.is_empty() {
        vec![Line::from("No PRs match").dark_gray()]
    } else {
        visible
            .iter()
            .enumerate()
            .skip(picker.list_offset)
            .take(height)
            .map(|(row, &index)| {
                let summary = &picker.prs[index];
                let line = Line::from(summary.label());
                highlight_if(
                    row == picker.selected,
                    true,
                    full_width(line, inner.width as usize),
                )
            })
            .collect()
    };
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

#[derive(Copy, Clone)]
struct ReviewView<'a> {
    state: &'a ReviewState,
    focus: Focus,
    searching: bool,
}

fn draw_review(frame: &mut Frame, area: Rect, view: ReviewView) {
    let state = view.state;
    let titles = state.tab_titles();
    let areas = review_areas(area, &titles);
    let selected_tab = Tab::ALL.iter().position(|&tab| tab == state.tab);
    let tabs = Tabs::new(titles)
        .select(selected_tab)
        .highlight_style(Style::new().fg(Color::Green).bold().reversed());
    frame.render_widget(tabs, areas.tabs);
    draw_file_list(frame, areas.list, view, &state.tree_rows());
    draw_diff(frame, areas.diff, view);
}

/// The selected row: bold and inverted in the focused panel, gray in the other one.
fn highlight_if(selected: bool, focused: bool, line: Line<'static>) -> Line<'static> {
    match (selected, focused) {
        (false, _) => line,
        (true, true) => line.patch_style(Style::new().reversed().bold()),
        (true, false) => line.patch_style(Style::new().bg(Color::DarkGray)),
    }
}

/// `line` padded with spaces to `width`, so its background covers the whole row.
fn full_width(mut line: Line<'static>, width: usize) -> Line<'static> {
    let padding = width.saturating_sub(line.width());
    line.push_span(Span::raw(" ".repeat(padding)));
    line
}
#[cfg(test)]
mod tests;
