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
