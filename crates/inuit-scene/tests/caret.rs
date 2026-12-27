//! An input with a caret and a selection draws the records expected of it.

use inuit_core::scratch::Scratch;
use inuit_core::{read_view_ir, Screen};
use inuit_layout::{layout, Layout};
use inuit_scene::{build, op, DrawRecord, ImageSource};
use inuit_text::{Face, GlyphMask, MaskSource, SingleFace};

fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

fn leak_bytes(bytes: Vec<u8>) -> &'static mut [u8] {
    Box::leak(bytes.into_boxed_slice())
}

/// A mask source that gives every glyph the same mask of 2 by 2 covered pixels,
/// so that the glyphs of the field are records too, without a font's outlines.
struct Blocks;

impl MaskSource<'static> for Blocks {
    fn mask(&mut self, _glyph: u16, _px: f32, _weight: u16, _family: inuit_core::tree::Family, _scratch: &mut Scratch<'static>) -> Result<GlyphMask, inuit_core::scratch::Full> {
        Ok(GlyphMask { page: 0, x: 0, y: 0, width: 2, height: 2, left: 0, top: 2 })
    }
}

struct NoPictures;

impl ImageSource for NoPictures {
    fn image(&mut self, _name: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

const INPUT: &str = r##"{"version":7,"root":[{"kind":"input","bind":"query","placeholder":"Search","style":{"width":80.0,"height":30.0,"padding":4.0,"backgroundColor":"#ffffffff","foregroundColor":"#000000ff"}}]}"##;

/// Reads and lays out the input, and gives the screen, the layout and its records.
fn draw(context: &str) -> (Screen<'static>, Layout<'static>, Vec<DrawRecord>) {
    draw_in(INPUT, context)
}

fn draw_in(ir: &str, context: &str) -> (Screen<'static>, Layout<'static>, Vec<DrawRecord>) {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let scratch = leak(Scratch::new(leak_bytes(vec![0u8; 256 * 1024])));
    let screen: Screen<'static> = read_view_ir(leak_bytes(ir.as_bytes().to_vec()), Some(leak_bytes(context.as_bytes().to_vec())), 1.0, scratch).unwrap();
    let face = leak(Face::new(font, 0, 400).unwrap());
    let layout: Layout<'static> = layout(&screen, 200.0, 60.0, &mut SingleFace(face), scratch).unwrap();
    let mut records = vec![DrawRecord::fill([0.0; 4], [0.0; 4], 0); 64];
    let count = build(&screen, &layout, &mut Blocks, &mut NoPictures, scratch, &mut records).unwrap();
    records.truncate(count);
    (screen, layout, records)
}

#[test]
fn a_pressed_input_records_corner_radii_clockwise_from_top_left() {
    let (_, _, records) = draw(r#"{"inuit":{"pressed":{"screen/#0":{
        "classes":["rounded-tl-[3px]","rounded-tr-md","rounded-br-full","rounded-bl-none"]
    }}}}"#);
    let input = &records[1];
    assert_eq!(input.op, op::RECT);
    assert_eq!(input.detail, [3.0, 6.0, 15.0, 0.0]);
}

#[test]
fn a_caret_and_a_selection_are_drawn_as_records_over_the_field() {
    let (_, layout, records) = draw(r##"{"query":"files","inuit":{"fields":{"#0":{"caret":2,"anchor":0,"marked":[0,2]}}}}"##);
    let caret = layout.nodes[1].caret.unwrap();
    // The screen and the field, the highlight, four glyphs (fi, l, e, s),
    // the underline of the text being composed and the caret.
    assert_eq!(records.len(), 2 + 1 + 4 + 2, "{:?}", records.iter().map(|record| record.rect).collect::<Vec<_>>());
    assert_eq!(records[2].op, op::RECT);
    assert_eq!(records[2].color, 0x0000003f, "the selection is a quarter of the text's colour");
    assert_eq!(records[2].rect, [4.0, 4.0, caret.x.round() - 4.0, caret.bottom.round() - 4.0], "the highlight runs from the anchor to the caret, rounded to pixels");
    assert!(records[3..7].iter().all(|r| r.op == op::BLIT), "the glyphs come after the highlight");
    let underline = &records[records.len() - 2];
    assert_eq!(underline.rect, [4.0, caret.bottom.round() - 1.0, caret.x.round() - 4.0, 1.0], "the underline spans the same pixels as the selection");
    assert_eq!(underline.color, 0x000000ff, "the underline has the colour of the text");
    let bar = records.last().unwrap();
    assert_eq!(bar.op, op::RECT);
    assert_eq!(bar.color, 0x000000ff, "the caret has the colour of the text");
    assert_eq!(bar.rect, [caret.x.round(), caret.top.round(), 1.0, caret.bottom.round() - caret.top.round()], "the caret is one device pixel wide after the second character");
    assert!((bar.rect[0] - 4.0).abs() < 20.0 && bar.rect[0] > 4.0, "the caret follows the padding and the width of `fi`: {:?}", bar.rect);

    // Without a selection only the caret is drawn, and without composed text no underline.
    let (_, layout, records) = draw(r##"{"query":"files","inuit":{"fields":{"#0":{"caret":2}}}}"##);
    let caret = layout.nodes[1].caret.unwrap();
    assert_eq!(records.len(), 2 + 4 + 1, "{:?}", records.iter().map(|record| record.rect).collect::<Vec<_>>());
    assert_eq!(records.last().unwrap().rect, [caret.x.round(), caret.top.round(), 1.0, caret.bottom.round() - caret.top.round()]);
    let (_, layout, records) = draw(r#"{"query":"files"}"#);
    assert_eq!(layout.nodes[1].caret, None);
    assert_eq!(records.len(), 2 + 4, "no caret is drawn for an input that has not the focus");
}

#[test]
fn mapped_selection_edges_survive_until_rasterization() {
    let context = r##"{"query":"aאב","inuit":{"fields":{"#0":{"caret":5,"anchor":0,"marked":[0,5]}}}}"##;
    for (parent, field, runs) in [(1., 0, 1), (0.875, 0, 2), (1., 12, 2)] {
        let ir = format!(r##"{{"version":7,"root":[{{"kind":"stack","axis":"row","style":{{"scaleX":{parent}}},
            "children":[{{"kind":"input","bind":"query","style":{{"width":80,"height":30,
            "rotate":{field},"foregroundColor":"#2055afff"}}}}]}}]}}"##);
        let (_, _, records) = draw_in(&ir, context);
        let fills = |color| records.iter().filter(|r| r.op == op::RECT && r.color == color).count();
        assert_eq!(fills(0x2055af3f), runs);
        assert_eq!(fills(0x2055afff), runs + 1); // Underlines and caret.
    }
}

#[test]
fn a_selection_and_its_underline_leave_unselected_visual_cells_clear() {
    // In visual order the unselected bet sits between the a and the alef.
    let (_, layout, records) = draw(r##"{"query":"aאב","inuit":{"fields":{"#0":{"caret":3,"anchor":0,"marked":[0,3]}}}}"##);
    let cells = layout.nodes[1].cells();
    assert_eq!(cells[1].start, 3);
    let gap = [(4. + cells[1].left).round(), (4. + cells[1].right).round()];
    assert!(gap[0] < gap[1]);
    for pair in [&records[2..4], &records[records.len() - 3..records.len() - 1]] {
        assert_eq!(pair[0].rect[0] + pair[0].rect[2], gap[0]);
        assert_eq!(pair[1].rect[0], gap[1]);
    }
}

/// The caret after a character stands where the glyph of the character after
/// it starts. A font kerns some pairs, so that place is not the advance of the
/// character alone.
#[test]
fn a_caret_stands_where_the_next_glyph_starts() {
    // Geist kerns the pair of A and V, so V starts before one A after the left.
    let (_, layout, _) = draw(r##"{"query":"AV", "inuit":{"fields":{"#0":{"caret":1,"anchor":0}}}}"##);
    let node = &layout.nodes[1];
    let text = node.text.as_ref().unwrap();
    assert_eq!(node.caret.unwrap().x, node.text_origin.0 + text.glyphs[1].x, "the caret after A stands where V starts");
    // At the end of the text the caret stands after the last glyph.
    let (_, layout, _) = draw(r##"{"query":"fi","inuit":{"fields":{"#0":{"caret":2,"anchor":0}}}}"##);
    let node = &layout.nodes[1];
    let text = node.text.as_ref().unwrap();
    assert_eq!(text.glyphs.len(), 1);
    assert_eq!(node.caret.unwrap().x, node.text_origin.0 + text.width);
}
