use inuit_layout::{field_hit, field_position};
use inuit_text::Cell;

fn cell(start: usize, left: f32, top: f32, level: u8) -> Cell {
    Cell {
        start, end: start + 1, left, right: left + 6., top, bottom: top + 12.,
        level, span: 0, glyph_end: 0,
    }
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
fn trailing_newline_can_win_without_a_cell_on_its_row() {
    let cells = [cell(0, 0., 0., 0), cell(1, 4., 12., 1)];
    assert_eq!(field_position("a\n", &cells, 12., 1), (10., 12.));
    assert_eq!(field_position("a\n", &cells, 12., 2), (0., 24.));
    for (x, y, byte) in [(10., 18., 1), (0., 18., 2), (10., 19., 2), (0., 17., 1)] {
        assert_eq!(field_hit("a\n", &cells, 12., x, y), byte, "({x}, {y})");
    }
}
