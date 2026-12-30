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
    for (width, want) in [(80, MIN_LIST_WIDTH), (50, 25), (200, 60)] {
        let areas = review_areas(Rect::new(0, 0, width, 10), &titles(["a"; 5]));
        assert_eq!(areas.list.width, want, "terminal width {width}");
    }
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
    for (area, want) in [
        (Rect::new(2, 3, 10, 5), Rect::new(3, 4, 8, 3)),
        (Rect::new(0, 0, 1, 1), Rect::new(0, 0, 0, 0)),
    ] {
        assert_eq!(inside_border(area), want, "area {area:?}");
    }
}

#[test]
fn window_start_moves_only_as_needed() {
    for ((offset, selected, height, rows), want) in [
        ((0, 2, 5, 20), 0),
        ((0, 7, 5, 20), 3),
        ((3, 5, 5, 20), 3),
        ((3, 1, 5, 20), 1),
        ((1, 4, 0, 20), 4),
    ] {
        assert_eq!(
            window_start(offset, selected, height, rows),
            want,
            "offset {offset}, selected {selected}, height {height}, rows {rows}"
        );
    }
}

#[test]
fn window_start_leaves_no_empty_space_below() {
    for ((offset, selected, height, rows), want) in [((12, 19, 18, 20), 2), ((5, 6, 10, 8), 0)] {
        assert_eq!(
            window_start(offset, selected, height, rows),
            want,
            "offset {offset}, selected {selected}, height {height}, rows {rows}"
        );
    }
}

#[test]
fn text_width_counts_wide_characters_twice() {
    for (text, want) in [("abc", 3), ("文件", 4), ("", 0)] {
        assert_eq!(text_width(text), want, "text {text:?}");
    }
}

#[test]
fn control_characters_take_no_columns() {
    assert_eq!(text_width("a\u{1b}b\u{7}"), 2);
}

#[test]
fn diff_boxes_share_the_height_of_the_panel() {
    let diff = Rect::new(32, 2, 68, 20);
    assert_eq!(diff_areas(diff, 1), [diff]);
    assert_eq!(
        diff_areas(diff, 2),
        [Rect::new(32, 2, 68, 10), Rect::new(32, 12, 68, 10)]
    );
    let areas = diff_areas(Rect::new(0, 0, 10, 5), 2);
    assert_eq!(
        areas[0].height + areas[1].height,
        5,
        "an odd height is fully used"
    );
}
