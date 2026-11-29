use super::*;

fn titles(texts: [&str; 5]) -> [String; 5] {
    texts.map(str::to_string)
}

#[test]
fn screens_have_a_header_body_status_and_hints() {
    let areas = screen_areas(Rect::new(0, 0, 80, 24));
    assert_eq!(areas.header, Rect::new(0, 0, 80, 1));
    assert_eq!(areas.body, Rect::new(0, 1, 80, 21));
    assert_eq!(areas.status, Rect::new(0, 22, 80, 1));
    assert_eq!(areas.hints, Rect::new(0, 23, 80, 1));
}

#[test]
fn review_has_tabs_on_top_then_the_list_and_the_diff() {
    let areas = review_areas(Rect::new(0, 1, 100, 10), &titles(["a"; 5]));
    assert_eq!(areas.tabs, Rect::new(0, 1, 100, 1));
    assert_eq!(areas.list, Rect::new(0, 2, 32, 9));
    assert_eq!(areas.diff, Rect::new(32, 2, 68, 9));
}

#[test]
fn file_list_has_a_minimum_width_but_never_takes_over() {
    let list_width = |width| {
        review_areas(Rect::new(0, 0, width, 10), &titles(["a"; 5]))
            .list
            .width
    };
    assert_eq!(list_width(80), MIN_LIST_WIDTH);
    assert_eq!(list_width(50), 25);
    assert_eq!(list_width(200), 60);
}

#[test]
fn tab_titles_follow_their_widths() {
    let areas = review_areas(
        Rect::new(0, 0, 14, 5),
        &titles(["a", "bb", "ccc", "d", "e"]),
    );
    assert_eq!(areas.tab_titles[0], Rect::new(0, 0, 3, 1));
    assert_eq!(areas.tab_titles[1], Rect::new(4, 0, 4, 1));
    assert_eq!(areas.tab_titles[2], Rect::new(9, 0, 5, 1));
    assert_eq!(areas.tab_titles[3].width, 0, "off screen");
}

#[test]
fn inside_border_drops_one_cell_on_every_side() {
    assert_eq!(inside_border(Rect::new(2, 3, 10, 5)), Rect::new(3, 4, 8, 3));
    assert_eq!(inside_border(Rect::new(0, 0, 1, 1)).area(), 0);
}

#[test]
fn window_start_moves_only_as_needed() {
    assert_eq!(window_start(0, 2, 5, 20), 0);
    assert_eq!(window_start(0, 7, 5, 20), 3);
    assert_eq!(window_start(3, 5, 5, 20), 3);
    assert_eq!(window_start(3, 1, 5, 20), 1);
    assert_eq!(window_start(1, 4, 0, 20), 4);
}

#[test]
fn window_start_leaves_no_empty_space_below() {
    assert_eq!(window_start(12, 19, 18, 20), 2, "the terminal grew");
    assert_eq!(window_start(5, 6, 10, 8), 0, "everything fits");
}

#[test]
fn text_width_counts_wide_characters_twice() {
    assert_eq!(text_width("abc"), 3);
    assert_eq!(text_width("文件"), 4);
    assert_eq!(text_width(""), 0);
}

#[test]
fn control_characters_take_no_columns() {
    assert_eq!(text_width("a\u{1b}b\u{7}"), 2);
}
