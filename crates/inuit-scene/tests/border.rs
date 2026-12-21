//! A box without a fill still draws its border, over a fill that shows nothing,
//! and a border lies over the fill of its box.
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

/// A stack with a border of two points and no background of its own.
const BOX: &str = r##"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"width":48.0,"height":32.0,"borderWidth":2.0,"borderColor":"#cc3333ff"}}]}"##;

#[test]
fn a_box_without_a_fill_still_draws_its_border() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let scratch = leak(Scratch::new(leak_bytes(vec![0u8; 256 * 1024])));
    let screen: Screen<'static> = read_view_ir(leak_bytes(BOX.as_bytes().to_vec()), None, 1.0, scratch).unwrap();
    let face = leak(Face::new(font, 0, 400).unwrap());
    let layout: Layout<'static> = layout(&screen, 64.0, 48.0, &mut SingleFace(face), scratch).unwrap();
    let mut records = vec![DrawRecord::fill([0.0; 4], [0.0; 4], 0); 64];
    let count = build(&screen, &layout, &mut Blocks, &mut NoPictures, scratch, &mut records).unwrap();
    records.truncate(count);

    // The background of the screen and the border of the box.
    assert_eq!(count, 2, "a border without a fill must still be a record: {:?}", records.iter().map(|record| (record.op, record.rect)).collect::<Vec<_>>());
    let border = &records[1];
    assert_eq!(border.op, op::RECT);
    assert_eq!(border.color, 0, "the fill under the border shows nothing");
    assert_eq!(border.rect, [0.0, 0.0, 48.0, 32.0]);
    assert_eq!(border.extra, 0xcc3333ff);
    assert_eq!(border.border, 2.0);
}

/// Reads one box of 48 by 32 device pixels at the top left of a larger screen
/// and gives the records drawn for that box alone.
fn drawn(style: &str) -> Vec<DrawRecord> {
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column","alignItems":"start","style":{{"width":48.0,"height":32.0,{style}}},"children":[]}}]}}"#);
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let scratch = leak(Scratch::new(leak_bytes(vec![0u8; 64 * 1024])));
    let screen: Screen<'static> = read_view_ir(leak_bytes(ir.into_bytes()), None, 1.0, scratch).unwrap();
    let face = leak(Face::new(font, 0, 400).unwrap());
    let layout: Layout<'static> = layout(&screen, 100.0, 100.0, &mut SingleFace(face), scratch).unwrap();
    let mut records = vec![DrawRecord::fill([0.0; 4], [0.0; 4], 0); 16];
    let count = build(&screen, &layout, &mut Blocks, &mut NoPictures, scratch, &mut records).unwrap();
    records.truncate(count);
    // The screen itself is 100 by 100, so its own record is told apart by its rectangle.
    records.retain(|record| record.rect == [0.0, 0.0, 48.0, 32.0]);
    records
}

const BOX_RECT: [f32; 4] = [0.0, 0.0, 48.0, 32.0];

#[test]
fn an_opaque_border_as_wide_on_every_side_is_one_record_with_the_fill() {
    let records = drawn(r##""backgroundColor":"#1b1b1f","borderWidth":1.0,"borderColor":"#3f3f46""##);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!((records[0].op, records[0].color, records[0].rect, records[0].border, records[0].extra), (op::RECT, 0x1b1b1fff, BOX_RECT, 1.0, 0x3f3f46ff));
}

#[test]
fn a_box_with_no_border_keeps_the_corners_of_its_fill() {
    let records = drawn(r##""backgroundColor":"#89b4fa","cornerRadius":9.0"##);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!((records[0].color, records[0].detail, records[0].border), (0x89b4faff, [9.0; 4], 0.0), "the fill is rounded as the box is");
}

#[test]
fn a_translucent_border_is_drawn_over_the_fill_of_its_box() {
    let records = drawn(r##""backgroundColor":"#1b1b1f","borderWidth":1.0,"borderColor":"#ffffff1f""##);
    assert_eq!(records.len(), 2, "{records:?}");
    // The fill covers the whole box, and the ring of the border comes over it
    // with no fill of its own, so the border shows the box under it.
    assert_eq!((records[0].color, records[0].rect, records[0].border), (0x1b1b1fff, BOX_RECT, 0.0));
    let fill = drawn(r##""backgroundColor":"#1b1b1f","cornerRadius":4.0,"borderWidth":1.0,"borderColor":"#ffffff1f""##).remove(0);
    assert_eq!(fill.detail, [4.0; 4], "the fill under a translucent border is rounded as the box is");
    assert_eq!((records[1].color, records[1].rect, records[1].border, records[1].extra), (0, BOX_RECT, 1.0, 0xffffff1f));
    assert_eq!(records[1].clip, [0.0, 0.0, 100.0, 100.0], "a border on every side is kept to the clip the node already has");
}

#[test]
fn a_border_on_one_side_is_drawn_on_that_side_alone() {
    // The title of a section of the settings, which names a rule under it.
    let records = drawn(r##""backgroundColor":"#1e1e2e","borderColor":"#313244","classes":["border-b"]"##);
    assert_eq!(records.len(), 2, "{records:?}");
    // The fill covers the whole box, and the one ring is kept to the strip at its bottom.
    assert_eq!((records[0].color, records[0].rect, records[0].border), (0x1e1e2eff, BOX_RECT, 0.0));
    assert_eq!((records[1].color, records[1].rect, records[1].border, records[1].extra), (0, BOX_RECT, 1.0, 0x313244ff));
    assert_eq!(records[1].clip, [0.0, 31.0, 48.0, 1.0], "nothing of the border is drawn on the other three sides");
}

#[test]
fn sides_of_different_widths_draw_a_ring_each() {
    let records = drawn(r##""backgroundColor":"#1e1e2e","borderColor":"#313244","classes":["border","border-t-4"]"##);
    assert_eq!(records.len(), 5, "{records:?}");
    assert_eq!(records[0].border, 0.0, "the fill is whole under the rings");
    let strips = |records: &[DrawRecord]| records.iter().skip(1).map(|record| (record.border, record.clip)).collect::<Vec<_>>();
    assert_eq!(
        strips(&records),
        [(4.0, [0.0, 0.0, 48.0, 4.0]), (1.0, [47.0, 0.0, 1.0, 32.0]), (1.0, [0.0, 31.0, 48.0, 1.0]), (1.0, [0.0, 0.0, 1.0, 32.0])],
        "the top, the right, the bottom and the left, each as wide as its class names"
    );
}
