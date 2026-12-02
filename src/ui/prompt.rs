use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::text::Span;
use ratatui::widgets::{Block, Clear, Paragraph};

use crate::github::source::PrRef;

use super::panel;

const POPUP_WIDTH: u16 = 60;

pub(super) fn draw_commit_prompt(
    frame: &mut Frame,
    area: Rect,
    message: &str,
    staged_files: usize,
) {
    let files = if staged_files == 1 { "file" } else { "files" };
    let title = format!(" Commit {staged_files} staged {files} ");
    let block = panel(title, true).title_bottom(" enter: commit  esc: cancel ");
    let text = format!("{message}█");
    // The end of a long message stays in view, where the cursor is. Width counts columns, as
    // some characters (like CJK) take two.
    let inside_width = usize::from(popup_width(area).saturating_sub(2));
    let mut visible = text.as_str();
    while Span::raw(visible).width() > inside_width {
        let mut chars = visible.chars();
        chars.next();
        visible = chars.as_str();
    }
    draw_popup(frame, area, visible.to_string(), block);
}

pub(super) fn draw_approve_prompt(frame: &mut Frame, area: Rect, pr: &PrRef) {
    let question = format!("Approve {} #{}? y/n", pr.repo, pr.number);
    draw_popup(frame, area, question, panel(" Approve ".into(), true));
}

fn popup_width(area: Rect) -> u16 {
    POPUP_WIDTH.min(area.width)
}

fn draw_popup(frame: &mut Frame, area: Rect, text: String, block: Block) {
    let popup = area.centered(Constraint::Length(popup_width(area)), Constraint::Length(3));
    frame.render_widget(Clear, popup);
    frame.render_widget(Paragraph::new(text).block(block), popup);
}

#[cfg(test)]
mod tests;
