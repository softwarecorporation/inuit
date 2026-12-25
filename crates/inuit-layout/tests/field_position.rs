use inuit_layout::{field_hit, field_position};
use inuit_text::Cell;

fn cell(start: usize, left: f32, top: f32, level: u8) -> Cell {
    Cell {
        start, end: start + 1, left, right: left + 6., top, bottom: top + 12.,
        level, span: 0, glyph_end: 0,
    }
}

#[test]
fn embedded_numbers_keep_their_order_between_separate_rtl_groups() {
    let levels = [0, 1, 2, 2, 1, 0, 1, 2, 2, 2];
    let original: [_; 10] = core::array::from_fn(|i| cell(i, i as f32, 0., levels[i]));
    let mut cells = original;
    if inuit_inaug::field_order_of(&mut cells).is_none() { return; }
    assert_eq!(cells, [0, 4, 2, 3, 1, 5, 7, 8, 9, 6].map(|i| original[i]));
    assert_eq!(inuit_inaug::rtl_origin_of("א \t ", 2.5, -1.), Some(-12.));
}

#[test]
fn mixed_pen_uses_the_outer_edge_of_each_embedded_run() {
    let text = "Aא12ב";
    let mut cells = [cell(0, 0., 0., 0), cell(5, 7., 0., 1), cell(3, 11., 0., 2),
        cell(4, 22., 0., 2), cell(1, 34., 0., 1)];
    cells[1].end = 7;
    cells[4].end = 3;
    for (byte, x) in [0., 7., 7., 28., 22., 13., 13., 40.].into_iter().enumerate() {
        assert_eq!(field_position(text, &cells, 12., byte), (x, 0.), "byte {byte}");
    }
    // A repeated start shares the group boundary even at the first match.
    cells[4].start = 5;
    cells[4].end = 7;
    assert_eq!(field_position(text, &cells, 12., 5), (7., 0.));
}

#[test]
fn tied_rows_keep_both_pens_and_ignore_the_farther_row_between_them() {
    let cells = [
        cell(2, 0., 12., 3), cell(3, 12., 12., 0),
        cell(4, 3., 36., 0), cell(0, 0., 0., 0), cell(1, 20., 0., 0),
    ];
    for (x, expected) in [(0., 0), (3., 0), (6., 2), (12., 3), (20., 1)] {
        assert_eq!(field_hit("abcde", &cells, 12., x, 6.), expected, "x={x}");
    }
    assert_eq!(field_hit("abcde", &cells, 12., 9., 36.), 5);
}

#[test]
fn a_row_with_only_a_combining_mark_cannot_hide_the_nearest_stop() {
    let mut cells = [cell(0, 0., 0., 0), cell(1, 0., 12., 0), cell(3, 0., 24., 0)];
    cells[1].end = 3;
    for (y, byte) in [(11., 0), (12., 0), (13., 3)] {
        assert_eq!(field_hit("a\u{301}b", &cells, 12., 0., y), byte, "y={y}");
    }
}

#[test]
fn trailing_newline_can_win_without_a_cell_on_its_row() {
    let cells = [cell(0, 0., 0., 0), cell(1, 4., 12., 1)];
    assert_eq!(field_position("a\n", &cells, 12., 1), (10., 12.));
    assert_eq!(field_position("a\n", &cells, 12., 2), (0., 24.));
    for (x, y, byte) in [(10., 18., 1), (0., 18., 2), (10., 19., 2), (0., 17., 1)] {
        assert_eq!(field_hit("a\n", &cells, 12., x, y), byte, "({x}, {y})");
    }
}
