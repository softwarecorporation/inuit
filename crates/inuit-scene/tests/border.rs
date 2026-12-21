//! A box without a fill still draws its border, over a fill that shows nothing.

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
