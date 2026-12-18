use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::Focus;
use crate::diff::{FileContent, FileDiff, Hunk, expand_tabs};
use crate::layout::text_width;
use crate::review::{DiffLine, ReviewState, Row, Stage};
use crate::verdict::Verdict;

use super::file_list::group_name;
use super::{ReviewView, full_width, panel};

pub(super) fn draw_diff(frame: &mut Frame, area: Rect, view: ReviewView) {
    let state = view.state;
    let focused = view.focus == Focus::Diff;
    let layout = state.diff_layout();
    let mut block = panel(diff_title(state, &state.selected_files()), focused);
    if !layout.is_empty() {
        let position = state.diff_scroll.min(layout.len() - 1) + 1;
        let title = format!(" line {position}/{} ", layout.len());
        block = block.title_bottom(Line::from(title).right_aligned());
    }
    if view.searching || !state.search.is_empty() {
        block = block.title_bottom(search_title(state, view.searching));
    }
    let inner = block.inner(area);
    let lines = visible_diff_lines(state, &layout, inner.height as usize, inner.width as usize);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The selected file's path, or the selected group's name or folder's path ("/" for the root)
/// and file count.
fn diff_title(state: &ReviewState, files: &[usize]) -> String {
    let noun = if files.len() == 1 { "file" } else { "files" };
    match state.rows().get(state.selected) {
        Some(Row::File(file)) => format!(" {} ", state.pr().files[*file].path),
        Some(Row::GroupHeading(group)) => {
            format!(" {} · {} {noun} ", group_name(state, *group), files.len())
        }
        Some(Row::Root) => format!(" / · {} {noun} ", files.len()),
        Some(Row::Folder { path, .. }) => format!(" {path} · {} {noun} ", files.len()),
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

/// The diff lines inside the window `[diff_scroll, diff_scroll + height)`; lines outside it are
/// never built.
pub(super) fn visible_diff_lines(
    state: &ReviewState,
    layout: &[DiffLine],
    height: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let start = state.diff_scroll.min(layout.len().saturating_sub(1));
    let number_width = number_width(state, layout);
    layout
        .iter()
        .skip(start)
        .take(height)
        .map(|&line| diff_line(state, line, number_width, width))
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

fn diff_line(
    state: &ReviewState,
    line: DiffLine,
    number_width: usize,
    width: usize,
) -> Line<'static> {
    match line {
        DiffLine::Separator(file) => file_separator(&state.pr().files[file].path, width),
        DiffLine::HiddenNote(count) => hidden_hunks_note(count),
        DiffLine::Description(file) => Line::from(description(&state.pr().files[file])).dark_gray(),
        DiffLine::Header(file, hunk) => hunk_header(state, &state.hunks(file)[hunk]),
        DiffLine::Body(file, hunk, index) => {
            body_line(state, &state.hunks(file)[hunk], index, number_width)
        }
        DiffLine::Marker(file, hunk) | DiffLine::StageMarker(file, _, _, hunk) => {
            marker(state.verdict(file, hunk))
        }
        DiffLine::StageTitle(_, side) => stage_title(side),
        DiffLine::StageHeader(file, side, hunk) => {
            hunk_header(state, &state.stage_hunks(file, side)[hunk])
        }
        DiffLine::StageBody(file, side, hunk, index) => body_line(
            state,
            &state.stage_hunks(file, side)[hunk],
            index,
            number_width,
        ),
    }
}

/// A hunk's header, scrolled sideways with the code.
fn hunk_header(state: &ReviewState, hunk: &Hunk) -> Line<'static> {
    let header = scrolled(&hunk.header, state.diff_hscroll);
    Line::from(highlighted(
        &header,
        &state.search,
        Style::new().fg(Color::Cyan),
    ))
}

/// Starts a partly staged file's staged section in green, or its unstaged one in the base color,
/// like the file list.
fn stage_title(side: Stage) -> Line<'static> {
    match side {
        Stage::Staged => Line::from("Staged changes").green(),
        Stage::Unstaged => Line::from("Unstaged changes"),
    }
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

/// A hunk line: its old and new line numbers, then its text scrolled sideways by `diff_hscroll`.
fn body_line(state: &ReviewState, hunk: &Hunk, index: usize, number_width: usize) -> Line<'static> {
    let line = &hunk.lines[index];
    let (old, new) = hunk.line_number(index);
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
    let text = scrolled(line, state.diff_hscroll);
    let mut spans = vec![Span::raw(numbers).dark_gray()];
    spans.extend(highlighted(&text, &state.search, style));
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

fn description(diff: &FileDiff) -> String {
    match (&diff.content, &diff.old_path) {
        (FileContent::Binary, _) => "binary file changed".into(),
        (FileContent::NoTextChanges, Some(old)) => format!("renamed from {old}"),
        (FileContent::NoTextChanges, None) => "no content changes".into(),
        (FileContent::TooLarge, _) => "no diff to show (binary or too large)".into(),
        (FileContent::NotRead, _) => {
            "not read: over the untracked file limits, or unreadable".into()
        }
        (FileContent::Hunks(_), _) => String::new(),
    }
}

#[cfg(test)]
mod tests;
