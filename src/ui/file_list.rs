use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::layout::text_width;
use crate::review::{MarkKind, ReviewState, Row, Tab};
use crate::verdict::Verdict;

use super::{full_width, highlight_if, panel};

pub(super) fn draw_file_list(
    frame: &mut Frame,
    area: Rect,
    state: &ReviewState,
    rows: &[Row],
    focused: bool,
) {
    let title = if state.groups.is_some() && state.tab != Tab::NoOps {
        " Groups "
    } else {
        " Files "
    };
    let block = panel(title.into(), focused);
    let inner = block.inner(area);
    let height = inner.height as usize;
    let lines: Vec<Line> = if rows.is_empty() {
        vec![Line::from("No files").dark_gray()]
    } else {
        (state.list_offset..rows.len())
            .take(height)
            .map(|index| {
                let width = inner.width as usize;
                let line = full_width(row_line(state, rows, index, width), width);
                highlight_if(index == state.selected, focused, line)
            })
            .collect()
    };
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn checkbox(reviewed: bool) -> &'static str {
    if reviewed { "[x]" } else { "[ ]" }
}

fn row_line(state: &ReviewState, rows: &[Row], index: usize, width: usize) -> Line<'static> {
    let kind = MarkKind::for_tab(state.tab);
    match rows[index] {
        Row::GroupHeading(group) => {
            let files = state.group_files_in_tab(group);
            let reviewed = files
                .iter()
                .filter(|&&file| state.is_reviewed(file, kind))
                .count();
            let name = group_name(state, group);
            let all_reviewed = reviewed == files.len();
            let arrow = if state.collapsed.contains(&group) {
                "▶"
            } else {
                "▼"
            };
            Line::from(format!(
                "{arrow} {} {name}  {reviewed}/{}",
                checkbox(all_reviewed),
                files.len()
            ))
            .style(Style::new().fg(Color::White).bg(Color::Blue).bold())
        }
        Row::File(file) => {
            let verdicts = state.verdicts.get(file).map_or(&[][..], Vec::as_slice);
            let shown: Vec<&Verdict> = state
                .hunks_in_tab(file, state.tab)
                .into_iter()
                .filter_map(|hunk| verdicts.get(hunk))
                .collect();
            let mut spans = Vec::new();
            if matches!(rows.first(), Some(Row::GroupHeading(_))) {
                let last_in_group = !matches!(rows.get(index + 1), Some(Row::File(_)));
                spans.push(Span::raw(if last_in_group { " └ " } else { " ├ " }).blue());
            }
            spans.push(Span::raw(format!(
                "{} ",
                checkbox(state.is_reviewed(file, kind))
            )));
            if shown.iter().any(|v| **v == Verdict::NoOpWithWarning) {
                spans.push(Span::raw("⚠ ").yellow());
            }
            if shown.iter().any(|v| matches!(v, Verdict::Unchecked(_))) {
                spans.push(Span::raw("? ").magenta());
            }
            let room = width.saturating_sub(spans.iter().map(Span::width).sum());
            spans.push(Span::raw(cut_left(&state.pr().files[file].path, room)));
            Line::from(spans)
        }
    }
}

/// `text` cut from the left with a leading "…" so that it fits in `width` columns.
fn cut_left(text: &str, width: usize) -> String {
    if text_width(text) <= width {
        return text.to_string();
    }
    let mut room = width.saturating_sub(1);
    let mut tail: Vec<char> = Vec::new();
    for c in text.chars().rev() {
        let c_width = text_width(c.encode_utf8(&mut [0; 4]));
        if c_width > room {
            break;
        }
        room -= c_width;
        tail.push(c);
    }
    let tail: String = tail.into_iter().rev().collect();
    format!("…{tail}")
}

pub(super) fn group_name(state: &ReviewState, group: usize) -> &str {
    state
        .groups
        .as_ref()
        .and_then(|groups| groups.get(group))
        .map_or("", |group| group.name.as_str())
}

#[cfg(test)]
mod tests;
