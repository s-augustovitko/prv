use std::collections::HashMap;

use super::*;
use ratatui::style::{Color, Modifier, Style};

use crate::app::screen::Screen;
use crate::app::{App, Focus};
use crate::diff::{FileContent, StagedSplit};
use crate::review::Tab;
use crate::test_support::{TempDir, file, hunk, string_set};
use crate::ui::test_helpers::{
    app, diff_texts, draw_app, grouped, local_review, review_state_ref, review_state_with,
    reviewing, state_mut, texts,
};
use crate::verdict::Verdict;

#[test]
fn diff_shows_colored_lines_and_markers() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    let screenshot = draw_app(&app, 100, 12);
    let text = screenshot.text();
    assert!(text.contains(" src/a.rs "));
    assert!(text.contains("@@ -1 +1 @@ fn main()"));
    assert!(text.contains(" same    x"), "tabs are expanded");
    assert_eq!(screenshot.style_of("@@ -1 +1 @@ fn").fg, Some(Color::Cyan));
    assert_eq!(screenshot.style_of("-old").fg, Some(Color::Red));
    assert_eq!(screenshot.style_of("+new").fg, Some(Color::Green));
    state_mut(&mut app).selected = 3;
    let screenshot = draw_app(&app, 100, 12);
    assert!(screenshot.text().contains("? unchecked: Ollama down"));
}

#[test]
fn checking_hunks_show_a_marker_and_progress() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).verdicts[1][0] = Verdict::Checking;
    state_mut(&mut app).selected = 3;
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("… checking"));
    assert!(text.contains("checking 2/3 hunks…"));
}

#[test]
fn files_without_hunks_show_a_description() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).selected = 4;
    assert!(
        draw_app(&app, 100, 12)
            .text()
            .contains("binary file changed")
    );
    let mut renamed = file("new.rs", FileContent::NoTextChanges);
    renamed.old_path = Some("old.rs".to_string());
    for (diff, want) in [
        (renamed, "renamed from old.rs"),
        (file("a", FileContent::NoTextChanges), "no content changes"),
        (
            file("a", FileContent::TooLarge),
            "no diff to show (binary or too large)",
        ),
        (file("a", FileContent::Hunks(Vec::new())), ""),
    ] {
        assert_eq!(description(&diff), want, "{diff:?}");
    }
}

#[test]
fn diff_is_empty_without_a_selected_file() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).tab = Tab::Unit;
    let text = draw_app(&app, 100, 12).text();
    assert!(!text.contains("@@"));
}

#[test]
fn diff_lines_have_old_and_new_line_numbers() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    assert_eq!(
        diff_texts(&app, 10, 80),
        [
            "▸ 1 no-op hunk hidden, see the No-ops tab",
            "@@ -1 +1 @@ fn main()",
            "1   │ -old",
            "  1 │ +new",
            "2 2 │  same    x",
        ]
    );
    state_mut(&mut app).tab = Tab::NoOps;
    assert_eq!(diff_texts(&app, 2, 80), ["@@ -9 +9 @@", "  9 │ +second"]);
}

#[test]
fn diff_scroll_starts_the_window_lower() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).diff_scroll.line = 2;
    assert_eq!(diff_texts(&app, 2, 80), ["1   │ -old", "  1 │ +new"]);
    assert_eq!(diff_texts(&app, 0, 80), Vec::<String>::new());
}

#[test]
fn line_number_columns_fit_the_largest_number() {
    let dir = TempDir::new();
    let mut state = review_state_with(|pr| {
        pr.files[0].content = FileContent::Hunks(vec![
            hunk("@@ -1 +1 @@", &[" same"]),
            hunk("@@ -99 +100 @@", &["+second"]),
        ]);
    });
    state.verdicts[0][1] = Verdict::Real;
    state.selected = 2;
    let app = app(&dir, Screen::Review(Box::new(state)));
    assert_eq!(
        diff_texts(&app, 10, 80),
        [
            "@@ -1 +1 @@",
            "  1   1 │  same",
            "@@ -99 +100 @@",
            "    100 │ +second",
        ]
    );
}

#[test]
fn diff_scroll_past_the_end_shows_the_last_line() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).diff_scroll.line = 99;
    assert_eq!(diff_texts(&app, 5, 80), ["2 2 │  same    x"]);
}

#[test]
fn sideways_scroll_moves_the_text_but_not_the_line_numbers() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).diff_scroll.column = 1;
    assert_eq!(
        diff_texts(&app, 5, 80)[2..],
        ["1   │ old", "  1 │ new", "2 2 │ same    x"]
    );
    state_mut(&mut app).diff_scroll.column = 50;
    assert_eq!(diff_texts(&app, 5, 80)[2], "1   │");
}

#[test]
fn hidden_noop_hunks_are_announced_first() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    let screenshot = draw_app(&app, 100, 12);
    assert!(
        screenshot
            .text()
            .contains("▸ 1 no-op hunk hidden, see the No-ops tab")
    );
    let style = screenshot.style_of("▸ 1 no-op");
    assert_eq!(style.fg, Some(Color::LightBlue));
    assert!(style.add_modifier.contains(Modifier::ITALIC));
    state_mut(&mut app).tab = Tab::NoOps;
    assert!(!draw_app(&app, 100, 12).text().contains("hidden"));
}

#[test]
fn hidden_hunks_note_counts_hunks() {
    for (count, want) in [
        (1, "▸ 1 no-op hunk hidden, see the No-ops tab"),
        (2, "▸ 2 no-op hunks hidden, see the No-ops tab"),
    ] {
        assert_eq!(hidden_hunks_note(count).to_string(), want, "count {count}");
    }
}

#[test]
fn diff_shows_the_scroll_position() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    assert!(draw_app(&app, 100, 12).text().contains(" line 1/5 "));
    state_mut(&mut app).diff_scroll.line = 2;
    assert!(draw_app(&app, 100, 12).text().contains(" line 3/5 "));
    state_mut(&mut app).diff_scroll.line = 99;
    assert!(draw_app(&app, 100, 12).text().contains(" line 5/5 "));
    state_mut(&mut app).tab = Tab::Unit;
    assert!(!draw_app(&app, 100, 12).text().contains(" line "));
}

#[test]
fn selected_group_shows_every_file_with_a_separator() {
    let dir = TempDir::new();
    let app = grouped(&dir);
    let text = draw_app(&app, 100, 16).text();
    assert!(text.contains(" Core logic · 2 files "), "{text}");
    let state = review_state_ref(&app);
    let lines = visible_diff_lines(state, &state.diff_panes()[0], 20, 30);
    assert_eq!(
        texts(&lines),
        [
            " src/a.rs",
            "▸ 1 no-op hunk hidden, see the No-ops tab",
            "@@ -1 +1 @@ fn main()",
            "1   │ -old",
            "  1 │ +new",
            "2 2 │  same    x",
            " src/b.rs",
            "@@ -1 +1 @@",
            "  1 │ +b",
            "? unchecked: Ollama down",
        ]
    );
    assert_eq!(lines.len(), state.diff_panes()[0].lines.len());
    for separator in [&lines[0], &lines[6]] {
        assert_eq!(separator.style.bg, Some(Color::Cyan));
        assert_eq!(separator.width(), 30);
    }
}

#[test]
fn group_diff_scrolls_across_separators() {
    let dir = TempDir::new();
    let mut app = grouped(&dir);
    state_mut(&mut app).diff_scroll.line = 5;
    assert_eq!(diff_texts(&app, 2, 30), ["2 2 │  same    x", " src/b.rs"]);
}

#[test]
fn diff_title_names_the_file_folder_or_group() {
    let dir = TempDir::new();
    let mut app = grouped(&dir);
    let title = |app: &App| {
        let state = review_state_ref(app);
        diff_title(state, &state.diff_panes()[0])
    };
    assert_eq!(title(&app), " Core logic · 2 files ");
    state_mut(&mut app).selected = 1;
    assert_eq!(title(&app), " src · 2 files ");
    state_mut(&mut app).selected = 2;
    assert_eq!(title(&app), " src/a.rs ");
    state_mut(&mut app).selected = 4;
    assert_eq!(title(&app), " Assets · 1 file ");
    state_mut(&mut app).selected = 99;
    assert_eq!(title(&app), "");
    state_mut(&mut app).shown_groups.remove(&Tab::Changes);
    state_mut(&mut app).selected = 0;
    assert_eq!(title(&app), " / · 3 files ");
}

#[test]
fn search_box_shows_the_text_cursor_and_match_count() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    app.searching = true;
    state_mut(&mut app).search = "e".to_string();
    let screenshot = draw_app(&app, 100, 12);
    assert!(
        screenshot.text().contains(" /e█  2 matches "),
        "{}",
        screenshot.text()
    );
    let style = screenshot.style_of("/e█");
    assert_eq!(
        (style.fg, style.bg),
        (Some(Color::Black), Some(Color::Yellow))
    );
    app.searching = false;
    state_mut(&mut app).search = "new".to_string();
    assert!(draw_app(&app, 100, 12).text().contains(" /new  1 match "));
    state_mut(&mut app).search.clear();
    let text = draw_app(&app, 100, 12).text();
    assert!(!text.contains(" /new") && !text.contains("match"), "{text}");
}

#[test]
fn matches_are_highlighted_in_lines_and_headers() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).search = "NEW".to_string();
    let screenshot = draw_app(&app, 100, 12);
    let hit = screenshot.style_of("new");
    assert_eq!((hit.fg, hit.bg), (Some(Color::Black), Some(Color::Yellow)));
    assert_eq!(screenshot.style_of("+new").fg, Some(Color::Green));
    state_mut(&mut app).search = "main".to_string();
    let screenshot = draw_app(&app, 100, 12);
    assert_eq!(screenshot.style_of("main()").bg, Some(Color::Yellow));
    assert_eq!(screenshot.style_of("@@ -1").fg, Some(Color::Cyan));
}

#[test]
fn highlighted_splits_text_around_every_match() {
    let style = Style::new().fg(Color::Red);
    let spans = highlighted("abAB", "ab", style);
    let parts: Vec<&str> = spans.iter().map(|span| span.content.as_ref()).collect();
    assert_eq!(parts, ["", "ab", "", "AB", ""]);
    assert_eq!(spans[1].style.bg, Some(Color::Yellow));
    assert_eq!(spans[0].style, style);
    for search in ["", "z"] {
        assert_eq!(highlighted("abc", search, style).len(), 1, "{search:?}");
    }
}

#[test]
fn highlighting_falls_back_to_plain_text_when_lowercase_changes_lengths() {
    let style = Style::new();
    let spans = highlighted("İx", "x", style);
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].content, "İx");
}

#[test]
fn markers_without_a_verdict_are_empty() {
    for verdict in [None, Some(Verdict::Real)] {
        assert_eq!(marker(verdict.as_ref()).to_string(), "", "{verdict:?}");
    }
}

#[test]
fn highlighting_falls_back_when_lowercase_moves_char_boundaries() {
    // "İ" grows and the Kelvin sign shrinks when lowercased: same length, other boundaries.
    let text = "İİ\u{212A}";
    assert_eq!(text.len(), text.to_lowercase().len());
    let spans = highlighted(text, "k", Style::new());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].content, text);
}

#[test]
fn headers_scroll_sideways_with_the_code() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).diff_scroll.column = 3;
    assert_eq!(diff_texts(&app, 2, 80)[1], "-1 +1 @@ fn main()");
}

#[test]
fn sideways_scroll_counts_screen_columns() {
    for (text, columns, want) in [
        ("文件x", 2, "件x"),
        ("文件x", 4, "x"),
        ("文件x", 3, "x"),
        ("a\tb", 2, "   b"),
    ] {
        assert_eq!(scrolled(text, columns), want, "{text:?}, {columns} columns");
    }
}

#[test]
fn unread_untracked_files_say_why() {
    assert_eq!(
        description(&file("a", FileContent::NotRead)),
        "not read: over the untracked file limits, or unreadable"
    );
}

/// The sample local changes with `src/b.rs` partly staged, and selected.
fn partly_staged(dir: &TempDir) -> App {
    let mut app = local_review(dir, |pr| {
        let split = StagedSplit {
            staged: vec![hunk("@@ -1 +1 @@", &["-old", "+new"])],
            unstaged: vec![hunk("@@ -120 +120 @@", &["+second"])],
        };
        pr.partly_staged = string_set(&["src/b.rs"]);
        pr.split_hunks = HashMap::from([("src/b.rs".to_string(), split)]);
    });
    state_mut(&mut app).selected = 3;
    app
}

/// The rows of the diff panel, without the file list left of it.
fn diff_rows(app: &App) -> Vec<String> {
    let rows = draw_app(app, 100, 15).rows();
    let right = |row: &String| row.chars().skip(32).collect::<String>();
    rows[2..13].iter().map(right).collect()
}

#[test]
fn unstaged_changes_are_drawn_in_a_box_above_the_staged_ones() {
    let dir = TempDir::new();
    let mut app = partly_staged(&dir);
    state_mut(&mut app).staged_scroll.line = 1;
    let rows = diff_rows(&app);
    for (row, want) in [
        (0, "┌ Unstaged changes · src/b.rs ─"),
        (1, "│@@ -120 +120 @@ "),
        (2, "│    120 │ +second "),
        (6, "┌ Staged changes · src/b.rs ─"),
        (7, "│1   │ -old "),
        (8, "│  1 │ +new "),
        (9, "│? unchecked: Ollama down "),
    ] {
        assert!(rows[row].starts_with(want), "{want}: {rows:#?}");
    }
    assert!(rows[5].ends_with(" line 1/2 ┘"), "{rows:#?}");
    assert!(rows[10].ends_with(" line 2/4 ┘"), "{rows:#?}");
}

#[test]
fn a_staged_file_fills_the_panel_with_one_box() {
    let dir = TempDir::new();
    let mut app = local_review(&dir, |_| {});
    state_mut(&mut app).selected = 2;
    let rows = diff_rows(&app);
    assert!(
        rows[0].starts_with("┌ Staged changes · src/a.rs ─"),
        "{rows:#?}"
    );
    assert_eq!(rows.iter().filter(|row| row.starts_with('┌')).count(), 1);
    state_mut(&mut app).selected = 3;
    let rows = diff_rows(&app);
    assert!(
        rows[0].starts_with("┌ Unstaged changes · src/b.rs ─"),
        "{rows:#?}"
    );
}

#[test]
fn box_titles_count_the_files_with_changes_on_their_side() {
    let dir = TempDir::new();
    let mut app = partly_staged(&dir);
    state_mut(&mut app).selected = 0;
    let rows = diff_rows(&app);
    assert!(
        rows[0].starts_with("┌ Unstaged changes · / · 2 files ─"),
        "{rows:#?}"
    );
    assert!(
        rows[6].starts_with("┌ Staged changes · / · 2 files ─"),
        "{rows:#?}"
    );
    state_mut(&mut app).selected = 1;
    let rows = diff_rows(&app);
    assert!(
        rows[0].starts_with("┌ Unstaged changes · src · 1 file ─"),
        "{rows:#?}"
    );
}

#[test]
fn only_the_focused_box_has_a_green_border() {
    let dir = TempDir::new();
    let mut app = partly_staged(&dir);
    for (focus, unstaged, staged) in [
        (Focus::Files, Color::DarkGray, Color::DarkGray),
        (Focus::Diff, Color::Green, Color::DarkGray),
        (Focus::StagedDiff, Color::DarkGray, Color::Green),
    ] {
        app.focus = focus;
        let screenshot = draw_app(&app, 100, 20);
        let border = |title: &str| screenshot.style_of(title).fg;
        assert_eq!(border("Unstaged changes"), Some(unstaged), "{focus:?}");
        assert_eq!(border("Staged changes"), Some(staged), "{focus:?}");
    }
}

#[test]
fn the_search_box_is_under_the_last_box_and_counts_both() {
    let dir = TempDir::new();
    let mut app = partly_staged(&dir);
    state_mut(&mut app).search = "@@".to_string();
    let rows = diff_rows(&app);
    assert!(rows[10].contains(" /@@  2 matches "), "{rows:#?}");
    assert!(!rows[5].contains("matches"), "{rows:#?}");
}

#[test]
fn split_boxes_are_drawn_on_tiny_terminals() {
    let dir = TempDir::new();
    let app = partly_staged(&dir);
    for (width, height) in [(1, 1), (10, 4), (40, 6), (80, 7)] {
        draw_app(&app, width, height);
    }
}

#[test]
fn a_side_without_text_changes_says_what_changed() {
    let mut renamed = file(
        "new.rs",
        FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+b"])]),
    );
    renamed.old_path = Some("old.rs".to_string());
    let kept = file(
        "a.rs",
        FileContent::Hunks(vec![hunk("@@ -1 +1 @@", &["+b"])]),
    );
    for (diff, stage, want) in [
        (&renamed, Stage::Staged, "renamed from old.rs"),
        (&renamed, Stage::Unstaged, "no content changes"),
        (&kept, Stage::Staged, "no content changes"),
    ] {
        assert_eq!(
            stage_description(diff, stage),
            want,
            "{} {stage:?}",
            diff.path
        );
    }
}
