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
    // Draw the left half red, then paint the right half red followed by
    // blue inside one half-alpha group. Repeating red must not change it.
    let mut font = include_bytes!("fixtures/colour/colr.ttf").to_vec();
    let offset = font.len() as u32;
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
    // Repeat the red source 227 times before the blue layer. LayerList
    // offsets are relative to its start, so move the four paints together.
    let mut large = table[..50].to_vec();
    large.extend_from_slice(&230u32.to_be_bytes());
    for start in [20u32, 31].into_iter().chain([50; 227]).chain([61]) {
        large.extend_from_slice(&(start + 226 * 4).to_be_bytes());
    }
    let paints = large.len();
    large.extend_from_slice(&table[70..]);
    large[paints + 20] = 228;
    for (data, mode_offset, mode) in [
        (table, 85, 5),
        (table, 85, 23),
        (&large[..], paints + 15, 5),
    ] {
        font.truncate(offset as usize);
        let record = font[12..]
            .chunks_exact_mut(16)
            .find(|r| &r[..4] == b"COLR")
            .unwrap();
        record[8..12].copy_from_slice(&offset.to_be_bytes());
        record[12..].copy_from_slice(&(data.len() as u32).to_be_bytes());
        font.extend_from_slice(data);
        // SourceIn, Multiply
        font[offset as usize + mode_offset] = mode;
        let mut atlas = Atlas::new(&font, 0, 16);
        let mut bytes = vec![0; 120_000];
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
            // At 128px the same graph exceeds the aggregate coverage limit.
            if data.len() == large.len() {
                let mut oversized = Atlas::new(&font, 0, 16);
                oversized
                    .mask(1, 128., 400, Family::Sans, &mut Scratch::new(&mut [0; 512]))
                    .unwrap();
                assert!(!oversized.has_pictures());

                let mut small = [0; 4096];
                let mut failed = Atlas::new(&font, 0, 16);
                let full = failed
                    .mask(1, 32., 400, Family::Sans, &mut Scratch::new(&mut small))
                    .unwrap_err();
                assert!(full.needed > small.len());
                assert!(!failed.has_pictures());

                // Replace the optional OS/2 record with the SVG fixture's
                // glyph 1. Its right half is opaque, unlike the COLR group.
                let svg = include_bytes!("fixtures/colour/svg.ttf");
                let source = svg[12..]
                    .chunks_exact(16)
                    .find(|r| &r[..4] == b"SVG ")
                    .unwrap();
                let start = u32::from_be_bytes(source[8..12].try_into().unwrap()) as usize;
                let len = u32::from_be_bytes(source[12..16].try_into().unwrap()) as usize;
                let mut both = font.clone();
                let offset = both.len() as u32;
                let record = both[12..]
                    .chunks_exact_mut(16)
                    .find(|r| &r[..4] == b"OS/2")
                    .unwrap();
                record.copy_from_slice(source);
                record[8..12].copy_from_slice(&offset.to_be_bytes());
                both.extend_from_slice(&svg[start..start + len]);
                let mut fallback = Atlas::new(&both, 0, 16);
                let mut scratch = Scratch::new(&mut small);
                let mask = fallback
                    .mask(1, 32., 400, Family::Sans, &mut scratch)
                    .unwrap();
                assert_eq!(scratch.used(), 0);
                assert_eq!(
                    &fallback.picture(mask.page).unwrap().pixels[124..128],
                    &[0, 0, 255, 255]
                );
                // Corrupt the gzip trailer without removing the SVG record.
                *both.last_mut().unwrap() ^= 1;
                let mut broken = Atlas::new(&both, 0, 16);
                assert_eq!(
                    broken.mask(1, 32., 400, Family::Sans, &mut scratch),
                    Err(full)
                );
                assert!(!broken.has_pictures());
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
