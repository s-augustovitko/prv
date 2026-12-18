use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::*;

use crate::test_support::pr_ref;
use crate::ui::test_helpers::Screenshot;

fn render(width: u16, draw: impl Fn(&mut Frame, Rect)) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 8)).unwrap();
    terminal.draw(|frame| draw(frame, frame.area())).unwrap();
    Screenshot(terminal.backend().buffer().clone()).text()
}

#[test]
fn commit_popup_shows_the_message_with_a_cursor() {
    let text = render(80, |frame, area| {
        draw_commit_prompt(frame, area, "fix bug", 3);
    });
    assert!(text.contains(" Commit 3 staged files "), "{text}");
    assert!(text.contains("fix bug█"));
    assert!(text.contains(" enter: commit  esc: cancel "));
}

#[test]
fn commit_popup_counts_one_staged_file_or_none() {
    for (count, title) in [
        (1, " Commit 1 staged file "),
        (0, " Commit 0 staged files "),
    ] {
        let text = render(80, |frame, area| draw_commit_prompt(frame, area, "", count));
        assert!(text.contains(title), "count {count}: {text}");
    }
}

#[test]
fn a_long_commit_message_shows_its_end_and_the_cursor() {
    let message = format!("start {}end", "x".repeat(70));
    let text = render(80, |frame, area| {
        draw_commit_prompt(frame, area, &message, 1);
    });
    assert!(text.contains("xxend█│"), "{text}");
    assert!(!text.contains("start"), "{text}");
}

#[test]
fn a_long_message_of_wide_characters_keeps_the_cursor_in_view() {
    let message = format!("{}終", "日".repeat(40));
    let text = render(80, |frame, area| {
        draw_commit_prompt(frame, area, &message, 1);
    });
    let row = text
        .lines()
        .find(|row| row.contains('█'))
        .unwrap_or_default();
    // A wide character fills two cells; the second shows as a space here.
    assert!(row.contains("終 █"), "{text}");
}

#[test]
fn approve_popup_asks_to_approve_the_pr() {
    let text = render(80, |frame, area| {
        draw_approve_prompt(frame, area, &pr_ref());
    });
    assert!(text.contains(" Approve "));
    assert!(text.contains("Approve owner/repo #7? y/n"));
}

#[test]
fn popup_is_60_columns_wide_or_the_terminal_width() {
    for (terminal_width, popup_width) in [(80, 60), (40, 40)] {
        let text = render(terminal_width, |frame, area| {
            draw_commit_prompt(frame, area, "", 1);
        });
        let top = text
            .lines()
            .find(|row| row.contains('┐'))
            .unwrap_or_default();
        assert_eq!(
            top.trim().chars().count(),
            popup_width,
            "terminal width {terminal_width}"
        );
    }
}
