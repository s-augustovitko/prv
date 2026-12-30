use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::Focus;
use crate::layout::text_width;
use crate::review::file_tree::TreeRow;
use crate::review::marks::ReviewProgress;
use crate::review::{MarkKind, ReviewState, Row, Tab};
use crate::verdict::Verdict;

use super::{ReviewView, full_width, highlight_if, panel};

pub(super) fn draw_file_list(frame: &mut Frame, area: Rect, view: ReviewView, rows: &[TreeRow]) {
    let state = view.state;
    let focused = view.focus == Focus::Files;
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
        rows.iter()
            .enumerate()
            .skip(state.list_offset)
            .take(height)
            .map(|(index, tree_row)| {
                let width = inner.width as usize;
                let line = full_width(row_line(state, tree_row, width), width);
                highlight_if(index == state.selected, focused, line)
            })
            .collect()
    };
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// One level of the tree, wide enough that a folder's files start past its checkbox.
const INDENT: &str = "    ";

fn checkbox(progress: ReviewProgress) -> &'static str {
    match progress {
        ReviewProgress::Unreviewed => "[ ]",
        ReviewProgress::Partly => "[~]",
        ReviewProgress::Reviewed => "[x]",
    }
}

/// Green when reviewed or staged, yellow when only partly, the base color otherwise.
fn progress_style(progress: ReviewProgress) -> Style {
    match progress {
        ReviewProgress::Unreviewed => Style::new(),
        ReviewProgress::Partly => Style::new().fg(Color::Yellow),
        ReviewProgress::Reviewed => Style::new().fg(Color::Green),
    }
}

fn row_line(state: &ReviewState, tree_row: &TreeRow, width: usize) -> Line<'static> {
    let indent = INDENT.repeat(tree_row.depth);
    let progress = state.review_progress(&tree_row.row);
    match &tree_row.row {
        Row::GroupHeading(_) => Line::from(folder_text(state, tree_row, width))
            .style(Style::new().fg(Color::White).bg(Color::Blue).bold()),
        Row::Root | Row::Folder { .. } => {
            let room = width.saturating_sub(indent.len());
            Line::from(format!("{indent}{}", folder_text(state, tree_row, room)))
                .style(progress_style(progress))
        }
        Row::File(file) => {
            let file = *file;
            let verdicts = state.verdicts.get(file).map_or(&[][..], Vec::as_slice);
            let shown: Vec<&Verdict> = state
                .hunks_in_tab(file, state.tab)
                .into_iter()
                .filter_map(|hunk| verdicts.get(hunk))
                .collect();
            let mut spans = vec![Span::raw(format!("{indent}{} ", checkbox(progress)))];
            if shown.iter().any(|v| **v == Verdict::NoOpWithWarning) {
                spans.push(Span::raw("⚠ ").yellow());
            }
            if state.is_conflicted(file) {
                spans.push(Span::raw("! ").red());
            } else if shown.iter().any(|v| matches!(v, Verdict::Unchecked(_))) {
                spans.push(Span::raw("? ").magenta());
            }
            let room = width.saturating_sub(spans.iter().map(Span::width).sum());
            spans.push(Span::raw(cut_left(&tree_row.name, room)));
            Line::from(spans).style(progress_style(progress))
        }
    }
}

/// A group or folder row: its arrow, checkbox, name and how many of its files are reviewed. The
/// name is cut so the row fits in `width` columns with its count.
fn folder_text(state: &ReviewState, tree_row: &TreeRow, width: usize) -> String {
    let kind = MarkKind::for_tab(state.tab);
    let files = state.row_files(&tree_row.row);
    let reviewed = files
        .iter()
        .filter(|&&file| state.is_reviewed(file, kind))
        .count();
    let arrow = if tree_row.collapsed { "▶" } else { "▼" };
    let progress = state.review_progress(&tree_row.row);
    let start = format!("{arrow} {} ", checkbox(progress));
    let count = format!("  {reviewed}/{}", files.len());
    let room = width.saturating_sub(text_width(&start) + text_width(&count));
    format!("{start}{}{count}", cut_left(&tree_row.name, room))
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
