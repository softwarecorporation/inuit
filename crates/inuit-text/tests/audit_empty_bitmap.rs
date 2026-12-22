#![cfg(feature = "atlas")]

use inuit_core::{scratch::Scratch, tree::Family};
use inuit_text::{Atlas, Face, MaskSource, layout_with_fallbacks};

#[test]
fn empty_cblc_range_does_not_consume_a_bitmap() {
    let mut font = include_bytes!("fixtures/colour/cbdt.ttf").to_vec();
    let table = ttf_parser::Face::parse(&font, 0).unwrap().raw_face().table_records.into_iter()
        .find(|r| r.tag == ttf_parser::Tag::from_bytes(b"CBLC")).unwrap();
    // The fixture's format 1 subtable has one glyph. Leave the PNG in CBDT,
    // but give the glyph an empty range by equating its two offsets.
    let start = table.offset as usize + 72;
    assert_eq!(&font[start..start + 4], &[0; 4]);
    font[start + 4..start + 8].fill(0);
    let face = Face::new(&font, 0, 400).unwrap();
    let mut atlas = Atlas::new(&font, 0, 16);
    let mut bytes = [0; 65536];
    let scratch = &mut Scratch::new(&mut bytes);
    let line = layout_with_fallbacks(&face, &[], "\u{e002}", 64., 128., scratch).unwrap();
    let mask = atlas.placed_mask(&line.glyphs[0], 64., 400, Family::Sans, scratch).unwrap();
    assert_eq!((mask.width, mask.height), (0, 0));
}
