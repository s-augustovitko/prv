use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::text::Span;

const MIN_LIST_WIDTH: u16 = 32;

/// The four rows of every screen.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ScreenAreas {
    pub header: Rect,
    pub body: Rect,
    pub status: Rect,
    pub hints: Rect,
}

pub fn screen_areas(area: Rect) -> ScreenAreas {
    let [header, body, status, hints] = area.layout(&Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ]));
    ScreenAreas {
        header,
        body,
        status,
        hints,
    }
}

/// The parts of the review screen, inside the screen body.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ReviewAreas {
    pub tabs: Rect,
    /// Where each tab title is drawn, to map clicks to tabs.
    pub tab_titles: [Rect; 5],
    pub list: Rect,
    pub diff: Rect,
}

/// The file list takes 30% of the width, at least `MIN_LIST_WIDTH` but never more than half.
pub fn review_areas(body: Rect, titles: &[String; 5]) -> ReviewAreas {
    let [tabs, panels] = body.layout(&Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
    ]));
    let list_width = (panels.width * 3 / 10)
        .max(MIN_LIST_WIDTH)
        .min(panels.width / 2);
    let [list, diff] = panels.layout(&Layout::horizontal([
        Constraint::Length(list_width),
        Constraint::Min(0),
    ]));
    ReviewAreas {
        tabs,
        tab_titles: tab_title_areas(tabs, titles),
        list,
        diff,
    }
}

/// The boxes of the diff panel, one above the other with the same height.
pub fn diff_areas(diff: Rect, boxes: usize) -> Vec<Rect> {
    let halves = vec![Constraint::Fill(1); boxes];
    Layout::vertical(halves).split(diff).to_vec()
}

/// Where ratatui's `Tabs` draws each title: " title " pieces split by a one-column divider.
fn tab_title_areas(area: Rect, titles: &[String; 5]) -> [Rect; 5] {
    let mut x = area.x;
    titles.each_ref().map(|title| {
        let width = u16::try_from(title.chars().count() + 2).unwrap_or(u16::MAX);
        let tab = Rect::new(x, area.y, width, 1).intersection(area);
        x = x.saturating_add(width).saturating_add(1);
        tab
    })
}

/// Columns `text` takes on screen: wide characters like CJK take two, and control characters
/// none, as they are not drawn.
pub fn text_width(text: &str) -> usize {
    let shown: String = text.chars().filter(|c| !c.is_control()).collect();
    Span::raw(shown).width()
}

/// The inside of a bordered panel.
pub fn inside_border(area: Rect) -> Rect {
    area.inner(Margin::new(1, 1))
}

/// First row to show of a list of `rows`: `offset`, moved only as far as needed to keep
/// `selected` inside a window of `height` rows, and never leaving empty space below the list.
pub fn window_start(offset: usize, selected: usize, height: usize, rows: usize) -> usize {
    offset
        .min(selected)
        .min(rows.saturating_sub(height))
        .max(selected.saturating_sub(height.saturating_sub(1)))
}

#[cfg(test)]
mod tests;
