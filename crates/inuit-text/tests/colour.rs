#![cfg(feature = "atlas")]

use inuit_core::{scratch::Scratch, tree::Family};
use inuit_text::{Atlas, Face, MaskSource, layout_with_fallbacks};

fn square(font: &[u8], ch: char) {
    let face = Face::new(font, 0, 400).unwrap();
    let mut atlas = Atlas::new(font, 0, 16);
    let mut bytes = [0; 65536];
    let scratch = &mut Scratch::new(&mut bytes);
    let line = layout_with_fallbacks(&face, &[], &ch.to_string(), 64., 128., scratch).unwrap();
    assert_eq!(line.width, 64.);
    assert!(
        !atlas.has_pictures(),
        "measurement did not decode a picture"
    );
    let [glyph] = line.glyphs else {
        panic!("one glyph")
    };
    let mask = atlas
        .placed_mask(glyph, 64., 400, Family::Sans, scratch)
        .unwrap();
    assert_eq!(
        (mask.left, mask.top, mask.width, mask.height),
        (0, 64, 64, 64)
    );
    let image = atlas.picture(mask.page).unwrap();
    assert_eq!((image.width, image.height), (64, 64));
    for (i, p) in image.pixels.chunks_exact(4).enumerate() {
        let expected = if i % 64 < 32 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
        let tolerance = u8::from(ch == '\u{e004}');
        assert!(
            p.iter()
                .zip(expected)
                .all(|(c, e)| c.abs_diff(e) <= tolerance),
            "pixel {i}: {p:?}"
        );
    }
    let empty = &mut Scratch::new(&mut []);
    assert_eq!(
        atlas
            .placed_mask(glyph, 64., 400, Family::Sans, empty)
            .unwrap(),
        mask
    );
    let small = atlas
        .placed_mask(glyph, 32., 400, Family::Sans, scratch)
        .unwrap();
    assert_eq!((small.top, small.width, small.height), (32, 32, 32));
}

#[test]
fn colr_palette_layers() {
    square(include_bytes!("fixtures/colour/colr.ttf"), '\u{e001}');
}

#[test]
fn colr_source_in_applies_opacity_once_and_rejects_other_modes_as_a_unit() {
    // Replace just the square's COLR table. Draw the left half red, then
    // paint the right half twice (red then blue) inside one half-alpha group.
    let mut font = include_bytes!("fixtures/colour/colr.ttf").to_vec();
    let offset = font.len() as u32;
    let record = font[12..]
        .chunks_exact_mut(16)
        .find(|r| &r[..4] == b"COLR")
        .unwrap();
    #[rustfmt::skip]
    let table: &[u8] = &[
        0,1, 0,0, 0,0,0,0, 0,0,0,0, 0,0, 0,0,0,34, 0,0,0,50, 0,0,0,0, 0,0,0,0, 0,0,0,0,
        0,0,0,1, 0,1, 0,0,0,10, 1,2,0,0,0,0, // base glyph: layers 0 and 1
        0,0,0,4, 0,0,0,20, 0,0,0,31, 0,0,0,50, 0,0,0,61,
        10,0,0,6,0,2, 2,0,0,64,0,
        32,0,0,8,5,0,0,14, 1,2,0,0,0,2, 2,0,0,32,0, // SourceIn(layers 2 and 3, solid)
        10,0,0,6,0,3, 2,0,0,64,0,
        10,0,0,6,0,3, 2,0,1,64,0,
    ];
    record[8..12].copy_from_slice(&offset.to_be_bytes());
    record[12..].copy_from_slice(&(table.len() as u32).to_be_bytes());
    font.extend_from_slice(table);
    for mode in [5, 23] {
        // SourceIn, Multiply
        font[offset as usize + 85] = mode;
        let mut atlas = Atlas::new(&font, 0, 16);
        let mut bytes = [0; 16384];
        let mask = atlas
            .mask(1, 32., 400, Family::Sans, &mut Scratch::new(&mut bytes))
            .unwrap();
        if mode == 5 {
            let image = atlas.picture(mask.page).unwrap();
            assert_eq!((image.width, image.height), (32, 32));
            for (i, pixel) in image.pixels.chunks_exact(4).enumerate() {
                assert_eq!(
                    pixel,
                    if i % 32 < 16 {
                        [255, 0, 0, 255]
                    } else {
                        [0, 0, 255, 127]
                    }
                );
            }
        } else {
            assert!(
                !atlas.has_pictures(),
                "the red prefix must not leak through"
            );
        }
    }
}

#[test]
fn cbdt_png_strike() {
    square(include_bytes!("fixtures/colour/cbdt.ttf"), '\u{e002}');
}

#[test]
fn svg_document() {
    square(include_bytes!("fixtures/colour/svg.ttf"), '\u{e003}');
}

#[test]
fn sbix_jpeg_strike() {
    square(include_bytes!("fixtures/colour/sbix.ttf"), '\u{e004}');
}

#[test]
fn a_wave_uses_a_picture_even_when_it_exceeds_a_mask_page() {
    let geist = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let Ok(emoji) = std::fs::read("/System/Library/Fonts/Apple Color Emoji.ttc") else {
        eprintln!("Skipping wave: Apple Color Emoji not installed");
        return;
    };
    let face = Face::new(geist, 0, 400).unwrap();
    let mut atlas = Atlas::new(geist, 0, 16);
    atlas.add_fallback(&emoji, 0).unwrap();
    let mut bytes = [0; 16384];
    let scratch = &mut Scratch::new(&mut bytes);
    let line = layout_with_fallbacks(&face, atlas.fallback_faces(400), "A🌊B", 29., 200., scratch)
        .unwrap();
    let [a, wave, b] = line.glyphs else {
        panic!("expected three glyphs")
    };
    assert_eq!((a.fallback, wave.fallback, b.fallback), (0, 1, 0));
    assert!((b.x - wave.x - 29.).abs() < 0.01);
    let mask = atlas
        .placed_mask(wave, 29., 400, Family::Sans, scratch)
        .unwrap();
    assert_eq!(
        (mask.left, mask.top, mask.width, mask.height),
        (0, 29, 29, 29)
    );
    assert_eq!(
        mask,
        atlas
            .placed_mask(wave, 29., 400, Family::Sans, scratch)
            .unwrap()
    );
    assert!(atlas.pages().is_empty());
    let picture = atlas.picture(mask.page).unwrap();
    assert_eq!((picture.width, picture.height), (32, 32));
    assert!(
        picture
            .pixels
            .chunks_exact(4)
            .any(|p| p[3] == 255 && p[2] > p[0].saturating_add(80))
    );
}
