use std::collections::HashSet;

use super::*;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

use crate::app::Focus;
use crate::app::screen::Screen;
use crate::layout::{review_areas, screen_areas};
use crate::review::file_tree::TreeRow;
use crate::review::{Row, Tab};
use crate::test_support::{TempDir, group};
use crate::ui::test_helpers::{
    app, draw_app, grouped, local_review, review_state_ref, review_state_with, reviewing, state_mut,
};
use crate::verdict::Verdict;

#[test]
fn a_scrolled_file_list_starts_at_its_offset() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).list_offset = 3;
    state_mut(&mut app).selected = 4;
    let text = draw_app(&app, 100, 12).text();
    assert!(!text.contains("[ ] a.rs"), "{text}");
    assert!(text.contains("[ ] logo.png"), "{text}");
}

#[test]
fn file_list_shows_checkboxes_and_badges() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).toggle_selected();
    let screenshot = draw_app(&app, 100, 12);
    let text = screenshot.text();
    assert!(text.contains("│        [x] a.rs"), "{text}");
    assert!(text.contains("│        [ ] ? b.rs"));
    assert!(text.contains("│    [ ] logo.png"));
    assert_eq!(screenshot.style_of("? b.rs").fg, Some(Color::Magenta));
    assert!(
        screenshot
            .style_of("[x] a.rs")
            .add_modifier
            .contains(Modifier::REVERSED)
    );
}

#[test]
fn files_hang_below_their_folder_with_its_review_state() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│    ▼ [ ] src  0/2 "), "{text}");
    state_mut(&mut app).toggle_selected();
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│    ▼ [~] src  1/2 "), "{text}");
    state_mut(&mut app).selected = 1;
    state_mut(&mut app).toggle_selected();
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│    ▼ [x] src  2/2 "), "{text}");
    assert!(text.contains("│        [x] ? b.rs"), "{text}");
}

#[test]
fn the_root_row_shows_the_review_state_of_every_file_of_the_tab() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│▼ [ ] /  0/3 "), "{text}");
    state_mut(&mut app).toggle_selected();
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│▼ [~] /  1/3 "), "{text}");
    state_mut(&mut app).selected = 0;
    state_mut(&mut app).toggle_collapsed();
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│▶ [~] /  1/3 "), "{text}");
    assert!(!text.contains("logo.png"), "{text}");
    assert!(
        text.contains(" / · 3 files "),
        "the diff shows every file: {text}"
    );
}

#[test]
fn collapsed_folders_hide_their_files_and_point_right() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).selected = 1;
    state_mut(&mut app).toggle_collapsed();
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│    ▶ [ ] src  0/2 "), "{text}");
    assert!(!text.contains("a.rs │"), "{text}");
    assert!(text.contains("│    [ ] logo.png"), "{text}");
    assert!(
        text.contains(" src · 2 files "),
        "the diff still shows the folder"
    );
}

#[test]
fn warned_hunks_show_a_badge_and_a_marker_in_their_own_tab() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).verdicts[0][1] = Verdict::NoOpWithWarning;
    let screenshot = draw_app(&app, 100, 14);
    let text = screenshot.text();
    assert!(text.contains("[ ] ⚠ a.rs"), "{text}");
    assert_eq!(screenshot.style_of("⚠ a.rs").fg, Some(Color::Yellow));
    assert!(
        text.contains("⚠ probably a no-op, but the check is not sure: give it a look"),
        "{text}"
    );
    assert!(!text.contains("hidden"), "nothing is hidden: {text}");
    state_mut(&mut app).tab = Tab::NoOps;
    assert!(draw_app(&app, 100, 14).text().contains("No files"));
}

#[test]
fn empty_tab_says_no_files() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).tab = Tab::Unit;
    assert!(draw_app(&app, 100, 12).text().contains("No files"));
}

#[test]
fn long_file_names_are_cut_from_the_left() {
    let dir = TempDir::new();
    let name = "a_very_long_file_name_for_the_list.rs";
    let state = review_state_with(|pr| pr.files[1].path = name.to_string());
    let rows = draw_app(&app(&dir, Screen::Review(Box::new(state))), 80, 12).rows();
    let cut = format!("│    [ ] ? {}│", cut_left(name, 20));
    assert!(cut.contains("…") && cut.ends_with("_list.rs│"), "{cut}");
    assert!(rows.iter().any(|row| row.contains(&cut)), "{rows:#?}");
}

#[test]
fn file_list_is_drawn_where_the_layout_puts_it() {
    let dir = TempDir::new();
    let app = reviewing(&dir);
    let rows = draw_app(&app, 80, 12).rows();
    let body = screen_areas(Rect::new(0, 0, 80, 12)).body;
    let list = review_areas(body, &review_state_ref(&app).tab_titles()).list;
    assert_eq!(
        rows[2].chars().position(|c| c == '┐').unwrap() + 1,
        usize::from(list.width)
    );
}

#[test]
fn groups_show_headings_with_their_review_state() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    let state = state_mut(&mut app);
    state.show_groups(
        Tab::Changes,
        vec![
            group("Code", &["src/a.rs", "src/b.rs"]),
            group("Assets", &["logo.png"]),
        ],
    );
    state.selected = 5;
    state.toggle_selected();
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains(" Groups "));
    assert!(text.contains("[ ] Code"), "{text}");
    assert!(text.contains("[x] Assets"));
    state_mut(&mut app).selected = 0;
    state_mut(&mut app).toggle_selected();
    state_mut(&mut app).selected = 5;
    state_mut(&mut app).toggle_selected();
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("[x] Code"), "{text}");
    assert!(text.contains("[ ] Assets"));
}

#[test]
fn group_heading_without_a_known_group_has_no_name() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).show_groups(Tab::Changes, vec![]);
    let heading = TreeRow {
        row: Row::GroupHeading(5),
        depth: 0,
        name: String::new(),
        collapsed: false,
    };
    let line = row_line(review_state_ref(&app), &heading, 20);
    assert_eq!(line.to_string(), "▼ [x]   0/0");
}

#[test]
fn cut_left_keeps_the_end_of_the_text() {
    for (text, width, want) in [
        ("abc", 3, "abc"),
        ("abcdef", 4, "…def"),
        ("añbc", 3, "…bc"),
        ("abc", 1, "…"),
        ("abc", 0, "…"),
    ] {
        assert_eq!(cut_left(text, width), want, "{text:?}, width {width}");
    }
}

#[test]
fn selection_is_bold_inverted_when_focused_and_gray_when_not() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    let screenshot = draw_app(&app, 100, 12);
    let style = screenshot.style_of("[ ] a.rs");
    assert!(
        style
            .add_modifier
            .contains(Modifier::REVERSED | Modifier::BOLD)
    );
    let row_end = screenshot.0[(30, 5)].style();
    assert!(
        row_end.add_modifier.contains(Modifier::REVERSED),
        "whole row"
    );
    app.focus = Focus::Diff;
    let style = draw_app(&app, 100, 12).style_of("[ ] a.rs");
    assert_eq!(style.bg, Some(Color::DarkGray));
    assert!(!style.add_modifier.contains(Modifier::REVERSED));
}

#[test]
fn group_headings_are_colored_bars_with_a_tree_below_them() {
    let dir = TempDir::new();
    let mut app = grouped(&dir);
    let state = state_mut(&mut app);
    state.selected = 2;
    state.toggle_selected();
    let screenshot = draw_app(&app, 100, 12);
    let text = screenshot.text();
    assert!(text.contains("│▼ [~] Core logic  1/2 "), "{text}");
    assert!(text.contains("│    ▼ [~] src  1/2 "), "{text}");
    assert!(text.contains("│        [x] a.rs"), "{text}");
    assert!(text.contains("│        [ ] ? b.rs"), "{text}");
    assert!(text.contains("│▼ [ ] Assets  0/1 "), "{text}");
    assert!(text.contains("│    [ ] logo.png"), "{text}");
    let heading = screenshot.style_of("[ ] Assets");
    assert_eq!(
        (heading.fg, heading.bg),
        (Some(Color::White), Some(Color::Blue))
    );
    assert!(heading.add_modifier.contains(Modifier::BOLD));
    assert_eq!(
        screenshot.0[(30, 7)].style().bg,
        Some(Color::Blue),
        "whole row"
    );
    let folder = screenshot.style_of("▼ [~] src");
    assert_eq!(
        (folder.fg, folder.bg),
        (Some(Color::Yellow), Some(Color::Reset)),
        "a partly reviewed folder is yellow"
    );
    assert!(!folder.add_modifier.contains(Modifier::BOLD));
}

#[test]
fn collapsed_groups_hide_their_files_and_point_right() {
    let dir = TempDir::new();
    let mut app = grouped(&dir);
    state_mut(&mut app).toggle_collapsed();
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│▶ [ ] Core logic  0/2 "), "{text}");
    assert!(!text.contains("b.rs │"), "{text}");
    assert!(text.contains("│▼ [ ] Assets  0/1 "), "{text}");
    assert!(
        text.contains(" Core logic · 2 files "),
        "the diff still shows the group"
    );
}

#[test]
fn cut_left_counts_screen_columns() {
    for (text, width, want) in [
        ("src/文件.rs", 8, "…文件.rs"),
        ("文件", 3, "…件"),
        ("文件", 2, "…"),
        ("文件", 4, "文件"),
    ] {
        assert_eq!(cut_left(text, width), want, "{text:?}, width {width}");
    }
}

#[test]
fn long_folder_names_are_cut_so_the_count_still_fits() {
    let dir = TempDir::new();
    let path = "a/very/long/directory/name/src/b.rs";
    let state = review_state_with(|pr| pr.files[1].path = path.to_string());
    let rows = draw_app(&app(&dir, Screen::Review(Box::new(state))), 80, 12).rows();
    let folder = format!(
        "│    ▼ [ ] {}  0/1│",
        cut_left("a/very/long/directory/name/src", 15)
    );
    assert!(
        folder.contains("…") && folder.contains("name/src  0/1"),
        "{folder}"
    );
    assert!(rows.iter().any(|row| row.contains(&folder)), "{rows:#?}");
}

#[test]
fn folder_rows_fit_the_width_below_their_indent() {
    let dir = TempDir::new();
    let app = reviewing(&dir);
    let folder = TreeRow {
        row: Row::Folder {
            group: None,
            path: "src/app".to_string(),
        },
        depth: 1,
        name: "src/app".to_string(),
        collapsed: false,
    };
    let line = row_line(review_state_ref(&app), &folder, 18);
    assert_eq!(line.to_string(), "    ▼ [x] …pp  0/0");
    assert_eq!(text_width(&line.to_string()), 18);
}

#[test]
fn a_merged_folder_points_right_when_a_folder_it_stands_for_is_collapsed() {
    let dir = TempDir::new();
    let mut state = review_state_with(|pr| {
        pr.files[0].path = "src/app/a.rs".to_string();
        pr.files[1].path = "src/app/b.rs".to_string();
    });
    state.collapsed.insert(Row::Folder {
        group: None,
        path: "src".to_string(),
    });
    let text = draw_app(&app(&dir, Screen::Review(Box::new(state))), 100, 12).text();
    assert!(text.contains("│    ▶ [ ] src/app  0/2 "), "{text}");
    assert!(
        !text.contains("│        [ ] a.rs"),
        "the list hides it: {text}"
    );
}

#[test]
fn local_files_show_staged_partly_staged_and_unstaged_checkboxes() {
    let dir = TempDir::new();
    let app = local_review(&dir, |pr| {
        pr.partly_staged = HashSet::from(["logo.png".to_string()]);
    });
    let text = draw_app(&app, 100, 12).text();
    assert!(text.contains("│        [x] a.rs"), "{text}");
    assert!(text.contains("│        [ ] ? b.rs"), "{text}");
    assert!(text.contains("│    [~] logo.png"), "{text}");
    assert!(text.contains("│    ▼ [~] src  1/2 "), "{text}");
}

#[test]
fn staged_rows_are_green_partly_staged_yellow_and_the_rest_in_the_base_color() {
    let dir = TempDir::new();
    let mut app = local_review(&dir, |pr| {
        pr.partly_staged = HashSet::from(["logo.png".to_string()]);
    });
    // The focused selection is drawn bold, so the list is not focused.
    app.focus = Focus::Diff;
    let screenshot = draw_app(&app, 100, 12);
    let fg_of = |text: &str| screenshot.style_of(text).fg;
    assert_eq!(fg_of("[x] a.rs"), Some(Color::Green));
    assert_eq!(fg_of("[~] logo.png"), Some(Color::Yellow));
    assert_eq!(fg_of("[~] src"), Some(Color::Yellow));
    assert_eq!(fg_of("[ ] ? b.rs"), Some(Color::Reset));
    assert_eq!(
        fg_of("? b.rs"),
        Some(Color::Magenta),
        "badges keep their color"
    );
    for text in ["[x] a.rs", "[~] logo.png", "[~] src"] {
        let bold = screenshot
            .style_of(text)
            .add_modifier
            .contains(Modifier::BOLD);
        assert!(!bold, "{text} is not bold");
    }
}

#[test]
fn reviewed_pr_files_and_folders_are_green() {
    let dir = TempDir::new();
    let mut app = reviewing(&dir);
    state_mut(&mut app).toggle_selected();
    state_mut(&mut app).selected = 1;
    state_mut(&mut app).toggle_selected();
    let screenshot = draw_app(&app, 100, 12);
    assert_eq!(screenshot.style_of("[x] src").fg, Some(Color::Green));
    assert_eq!(screenshot.style_of("[x] a.rs").fg, Some(Color::Green));
    assert_eq!(screenshot.style_of("[ ] logo.png").fg, Some(Color::Reset));
}

#[test]
fn a_conflicted_file_shows_a_red_mark_instead_of_the_unchecked_one() {
    let dir = TempDir::new();
    let app = local_review(&dir, |pr| {
        pr.conflicted = HashSet::from(["src/b.rs".to_string(), "logo.png".to_string()]);
    });
    let screenshot = draw_app(&app, 100, 12);
    let text = screenshot.text();
    assert!(text.contains("│        [ ] ! b.rs"), "{text}");
    assert!(text.contains("│    [ ] ! logo.png"), "{text}");
    assert!(!text.contains("? b.rs"), "{text}");
    assert_eq!(screenshot.style_of("! b.rs").fg, Some(Color::Red));
}
