//! Gaps retained only in View IR classes.

use inuit_core::{math::Rect, read_view_ir, scratch::Scratch};
use inuit_layout::layout;
use inuit_text::{Face, SingleFace};

fn buttons(axis: &str, classes: &str, width: f32, scale: f32, wrap: bool) -> Vec<Rect> {
    let button = r#"{"kind":"button","style":{"width":40,"height":40}}"#;
    let children = vec![button; if wrap { 3 } else { 2 }].join(",");
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"{axis}","alignItems":"start",
        "style":{{"classes":[{classes}],"flexWrap":{wrap}}},"children":[{children}]}}]}}"#);
    let mut bytes = vec![0; 256 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir.as_bytes(), None, scale, scratch).unwrap();
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let placed = layout(&screen, width * scale, 160.0 * scale, &mut SingleFace(&face), scratch).unwrap();
    screen.nodes[1].children().map(|i| placed.nodes[i as usize].rect).collect()
}

#[test]
fn gap_four_leaves_sixteen_points_between_buttons() {
    let row = buttons("row", r#""gap-4""#, 96.0, 1.0, false);
    let column = buttons("column", r#""gap-4""#, 96.0, 1.0, false);
    assert_eq!((row[0].w, row[1].x - row[0].right()), (40.0, 16.0));
    assert_eq!((column[0].h, column[1].y - column[0].bottom()), (40.0, 16.0));
}

#[test]
fn horizontal_gap_only_spaces_a_row() {
    let row = buttons("row", r#""gap-x-2""#, 96.0, 1.0, false);
    let column = buttons("column", r#""gap-x-2""#, 96.0, 1.0, false);
    assert_eq!(row[1].x - row[0].right(), 8.0);
    assert_eq!(column[1].y, column[0].bottom());
}

#[test]
fn vertical_gap_overrides_only_the_column_spacing() {
    let classes = r#""gap-4","gap-y-1.5","gap--2","gap-y-[NaNpx]""#;
    let row = buttons("row", classes, 96.0, 1.0, false);
    let column = buttons("column", classes, 96.0, 1.0, false);
    assert_eq!(row[1].x - row[0].right(), 16.0);
    assert_eq!(column[1].y - column[0].bottom(), 6.0);
}

#[test]
fn directional_overrides_survive_both_gap_buffer_limits() {
    for count in [4, 5, 48, 49] {
        let classes = format!(r#"{}"gap-[1e-1rem]","gap-y-2","gap-x-bad""#, r#""gap-1","#.repeat(count - 3));
        let row = buttons("row", &classes, 96.0, 1.0, false);
        let column = buttons("column", &classes, 96.0, 1.0, false);
        assert_eq!(row[1].x, 41.6);
        assert_eq!(column[1].y, 48.0);
    }
}

#[test]
fn wrapping_reserves_horizontal_space_and_separates_lines_vertically() {
    let classes = r#""gap-4","gap-x-2","gap-y-[3px]""#;
    let exact = buttons("row", classes, 88.0, 2.0, true);
    assert_eq!((exact[1].x, exact[1].y), (96.0, 0.0));
    assert_eq!((exact[2].x, exact[2].y), (0.0, 86.0));
    let narrow = buttons("row", classes, 87.0, 2.0, true);
    assert_eq!((narrow[1].x, narrow[1].y), (0.0, 86.0));
}
