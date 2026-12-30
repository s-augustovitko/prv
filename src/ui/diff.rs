use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::DIFF_FOCUS;
use crate::diff::{FileContent, FileDiff, Hunk, expand_tabs};
use crate::layout::{diff_areas, text_width};
use crate::review::diff_layout::{DiffLine, Stage};
use crate::review::diff_panes::DiffPane;
use crate::review::{ReviewState, Row};
use crate::verdict::Verdict;

use super::file_list::group_name;
use super::{ReviewView, full_width, panel};

const NO_CONTENT_CHANGES: &str = "no content changes";

/// One box for a PR; for local changes, one per stage with changes.
pub(super) fn draw_diff(frame: &mut Frame, area: Rect, view: ReviewView) {
    let state = view.state;
    let panes = state.diff_panes();
    let areas = diff_areas(area, panes.len());
    for (index, (pane, &area)) in panes.iter().zip(&areas).enumerate() {
        let focused = DIFF_FOCUS[index] == view.focus;
        let mut block = panel(diff_title(state, pane), focused);
        if !pane.lines.is_empty() {
            let position = state.scroll(pane.stage).line.min(pane.lines.len() - 1) + 1;
            let title = format!(" line {position}/{} ", pane.lines.len());
            block = block.title_bottom(Line::from(title).right_aligned());
        }
        let last = index + 1 == panes.len();
        if last && (view.searching || !state.search.is_empty()) {
            block = block.title_bottom(search_title(state, view.searching));
        }
        let inner = block.inner(area);
        let lines = visible_diff_lines(state, pane, inner.height as usize, inner.width as usize);
        frame.render_widget(Paragraph::new(lines).block(block), area);
    }
}

/// The box's stage in local changes, then the selected file's path, or the selected group's name or
/// folder's path ("/" for the root) and how many of its files the box shows.
fn diff_title(state: &ReviewState, pane: &DiffPane) -> String {
    let side = match pane.stage {
        Some(Stage::Unstaged) => "Unstaged changes · ",
        Some(Stage::Staged) => "Staged changes · ",
        None => "",
    };
    let count = pane.files.len();
    let noun = if count == 1 { "file" } else { "files" };
    match state.rows().get(state.selected) {
        Some(Row::File(file)) => format!(" {side}{} ", state.pr().files[*file].path),
        Some(Row::GroupHeading(group)) => {
            format!(" {side}{} · {count} {noun} ", group_name(state, *group))
        }
        Some(Row::Root) => format!(" {side}/ · {count} {noun} "),
        Some(Row::Folder { path, .. }) => format!(" {side}{path} · {count} {noun} "),
        None => String::new(),
    }
}

/// The search box under the diff: the text, a cursor while typing, and how many lines match.
fn search_title(state: &ReviewState, searching: bool) -> Line<'static> {
    let cursor = if searching { "█" } else { "" };
    let count = state.search_matches().len();
    let matches = if count == 1 { "match" } else { "matches" };
    Line::from(format!(" /{}{cursor}  {count} {matches} ", state.search))
        .style(Style::new().fg(Color::Black).bg(Color::Yellow).bold())
}

/// The lines of `pane` inside its window of `height` lines; lines outside it are never built.
pub(super) fn visible_diff_lines(
    state: &ReviewState,
    pane: &DiffPane,
    height: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let scroll = state.scroll(pane.stage);
    let start = scroll.line.min(pane.lines.len().saturating_sub(1));
    let view = LineView {
        state,
        column: scroll.column,
        number_width: number_width(state, &pane.lines),
        width,
    };
    pane.lines
        .iter()
        .skip(start)
        .take(height)
        .map(|&line| diff_line(view, line))
        .collect()
}

/// Digits of the largest line number in `layout`, so the number columns line up.
fn number_width(state: &ReviewState, layout: &[DiffLine]) -> usize {
    let largest = layout
        .iter()
        .filter_map(|line| match *line {
            DiffLine::Header(file, hunk) => Some(state.hunks(file)[hunk].last_line_number()),
            DiffLine::StageHeader(file, side, hunk) => {
                Some(state.stage_hunks(file, side)[hunk].last_line_number())
            }
            _ => None,
        })
        .max()
        .unwrap_or(0);
    largest.to_string().len()
}

/// How the lines of one diff box are drawn.
#[derive(Copy, Clone)]
struct LineView<'a> {
    state: &'a ReviewState,
    /// The first column of text shown.
    column: usize,
    number_width: usize,
    width: usize,
}

fn diff_line(view: LineView, line: DiffLine) -> Line<'static> {
    let state = view.state;
    match line {
        DiffLine::Separator(file) => file_separator(&state.pr().files[file].path, view.width),
        DiffLine::HiddenNote(count) => hidden_hunks_note(count),
        DiffLine::Description(file) => Line::from(description(&state.pr().files[file])).dark_gray(),
        DiffLine::StageDescription(file, side) => {
            Line::from(stage_description(&state.pr().files[file], side)).dark_gray()
        }
        DiffLine::Header(file, hunk) => hunk_header(view, &state.hunks(file)[hunk]),
        DiffLine::Body(file, hunk, index) => body_line(view, &state.hunks(file)[hunk], index),
        DiffLine::Marker(file, hunk) | DiffLine::StageMarker(file, _, _, hunk) => {
            marker(state.verdict(file, hunk))
        }
        DiffLine::StageHeader(file, side, hunk) => {
            hunk_header(view, &state.stage_hunks(file, side)[hunk])
        }
        DiffLine::StageBody(file, side, hunk, index) => {
            body_line(view, &state.stage_hunks(file, side)[hunk], index)
        }
    }
}

/// A hunk's header, scrolled sideways with the code.
fn hunk_header(view: LineView, hunk: &Hunk) -> Line<'static> {
    let header = scrolled(&hunk.header, view.column);
    Line::from(highlighted(
        &header,
        &view.state.search,
        Style::new().fg(Color::Cyan),
    ))
}

/// A full-width bar that starts each file when a whole group is shown.
fn file_separator(path: &str, width: usize) -> Line<'static> {
    full_width(Line::from(format!(" {path} ")), width)
        .style(Style::new().fg(Color::Black).bg(Color::Cyan).bold())
}

/// Says how many no-op hunks of the file the tab hides.
fn hidden_hunks_note(count: usize) -> Line<'static> {
    let hunks = if count == 1 { "hunk" } else { "hunks" };
    Line::from(format!(
        "▸ {count} no-op {hunks} hidden, see the No-ops tab"
    ))
    .light_blue()
    .italic()
}

/// A hunk line: its old and new line numbers, then its text scrolled sideways.
fn body_line(view: LineView, hunk: &Hunk, index: usize) -> Line<'static> {
    let line = &hunk.lines[index];
    let (old, new) = hunk.line_number(index);
    let number_width = view.number_width;
    let number = |n: Option<usize>| n.map_or(String::new(), |n| n.to_string());
    let numbers = format!(
        "{:>number_width$} {:>number_width$} │ ",
        number(old),
        number(new)
    );
    let style = match line.chars().next() {
        Some('+') => Style::new().fg(Color::Green),
        Some('-') => Style::new().fg(Color::Red),
        _ => Style::new(),
    };
    let text = scrolled(line, view.column);
    let mut spans = vec![Span::raw(numbers).dark_gray()];
    spans.extend(highlighted(&text, &view.state.search, style));
    Line::from(spans)
}

/// `line` with tabs expanded and its first `columns` characters scrolled away.
fn scrolled(line: &str, columns: usize) -> String {
    let mut skipped = 0;
    expand_tabs(line)
        .chars()
        .skip_while(|c| {
            let skip = skipped < columns;
            skipped += text_width(c.encode_utf8(&mut [0; 4]));
            skip
        })
        .collect()
}

/// `text` in `style`, with every match of `search` (ignoring case) in black on yellow.
fn highlighted(text: &str, search: &str, style: Style) -> Vec<Span<'static>> {
    let plain = || vec![Span::styled(text.to_string(), style)];
    let lower = text.to_lowercase();
    if search.is_empty() || lower.len() != text.len() {
        return plain();
    }
    let found = Style::new().fg(Color::Black).bg(Color::Yellow);
    let mut spans = Vec::new();
    let mut last = 0;
    for (start, matched) in lower.match_indices(&search.to_lowercase()) {
        let end = start + matched.len();
        let (Some(before), Some(hit)) = (text.get(last..start), text.get(start..end)) else {
            return plain();
        };
        spans.push(Span::styled(before.to_string(), style));
        spans.push(Span::styled(hit.to_string(), found));
        last = end;
    }
    spans.push(Span::styled(text[last..].to_string(), style));
    spans
}

fn marker(verdict: Option<&Verdict>) -> Line<'static> {
    match verdict {
        Some(Verdict::NoOpWithWarning) => {
            Line::from("⚠ probably a no-op, but the check is not sure: give it a look").yellow()
        }
        Some(Verdict::Unchecked(reason)) => Line::from(format!("? unchecked: {reason}")).magenta(),
        Some(Verdict::Checking) => Line::from("… checking").dark_gray(),
        Some(Verdict::NoOp | Verdict::Real) | None => Line::default(),
    }
}

/// What changed on one side of a partly staged file without hunks there. A rename is staged: the
/// unstaged side compares the new path with itself.
fn stage_description(diff: &FileDiff, side: Stage) -> String {
    match (&diff.old_path, side) {
        (Some(old), Stage::Staged) => renamed_from(old),
        _ => NO_CONTENT_CHANGES.into(),
    }
}

fn renamed_from(old_path: &str) -> String {
    format!("renamed from {old_path}")
}

fn description(diff: &FileDiff) -> String {
    match (&diff.content, &diff.old_path) {
        (FileContent::Binary, _) => "binary file changed".into(),
        (FileContent::NoTextChanges, Some(old)) => renamed_from(old),
        (FileContent::NoTextChanges, None) => NO_CONTENT_CHANGES.into(),
        (FileContent::TooLarge, _) => "no diff to show (binary or too large)".into(),
        (FileContent::NotRead, _) => {
            "not read: over the untracked file limits, or unreadable".into()
        }
        (FileContent::Hunks(_), _) => String::new(),
    }
}

#[cfg(test)]
mod tests;
