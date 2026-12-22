#![cfg(feature = "atlas")]

use inuit_core::{scratch::Scratch, tree::Family};
use inuit_text::{Atlas, Face, FontError, GlyphMask, MaskSource, layout_with_fallbacks, raster};

const REGULAR: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../../../examples/fonts/Geist-Bold.ttf");
const MONO: &[u8] = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
const VARIABLE: &[u8] = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
const COLOUR: &[u8] = include_bytes!("fixtures/colour/colr.ttf");

fn pixels(atlas: &Atlas<'_>, mask: GlyphMask) -> Vec<u8> {
    let page = &atlas.pages()[mask.page as usize];
    (mask.y..mask.y + mask.height)
        .flat_map(|y| {
            let start = (y * page.width + mask.x) as usize;
            page.data[start..start + mask.width as usize]
                .iter()
                .copied()
        })
        .collect()
}

fn matches_direct(atlas: &mut Atlas<'_>, data: &[u8], glyph: u16, weight: u16, family: Family) {
    let face = Face::new(data, 0, weight).unwrap();
    let mut bytes = [0; 64 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let packed = atlas.mask(glyph, 40., weight, family, scratch).unwrap();
    let outline = raster::outline(&face, glyph, 40., scratch).unwrap();
    let direct = raster::rasterize(&outline, scratch).unwrap();
    assert!(direct.width > 0 && direct.height > 0);
    assert_eq!(
        (packed.width, packed.height, packed.left, packed.top),
        (direct.width, direct.height, direct.left, direct.top)
    );
    assert_eq!(pixels(atlas, packed), direct.pixels);
}

#[test]
fn unregistered_serif_uses_sans_including_its_static_bold() {
    let mut atlas = Atlas::with_fonts(REGULAR, 0, Some((BOLD, 0)), None, 256);
    for (weight, data) in [(400, REGULAR), (599, REGULAR), (600, BOLD), (700, BOLD)] {
        let glyph = Face::new(data, 0, weight).unwrap().glyph('I');
        matches_direct(&mut atlas, data, glyph, weight, Family::Serif);
    }
}

#[test]
fn registered_serif_uses_its_own_weight_before_sans_bold() {
    let mut atlas = Atlas::with_fonts(REGULAR, 0, Some((BOLD, 0)), Some((MONO, 0)), 256);
    atlas.set_serif_font(VARIABLE, 0).unwrap();
    atlas.set_serif_bold_font(BOLD, 0).unwrap();
    for weight in [400, 600, 700] {
        let glyph = Face::new(VARIABLE, 0, weight).unwrap().glyph('I');
        matches_direct(&mut atlas, VARIABLE, glyph, weight, Family::Serif);
    }
    for (family, data, weight) in [
        (Family::Sans, REGULAR, 400),
        (Family::Sans, BOLD, 700),
        (Family::Mono, MONO, 700),
    ] {
        let glyph = Face::new(data, 0, weight).unwrap().glyph('I');
        matches_direct(&mut atlas, data, glyph, weight, family);
    }
}

#[test]
fn static_serif_uses_its_bold_at_600_and_never_falls_back_to_sans_bold() {
    let mut atlas = Atlas::with_fonts(REGULAR, 0, Some((BOLD, 0)), None, 256);
    atlas.set_serif_font(REGULAR, 0).unwrap();
    let regular = Face::new(REGULAR, 0, 700).unwrap().glyph('I');
    matches_direct(&mut atlas, REGULAR, regular, 700, Family::Serif);

    atlas.set_serif_bold_font(BOLD, 0).unwrap();
    assert!(atlas.pages().is_empty());
    for (weight, data) in [(599, REGULAR), (600, BOLD), (700, BOLD)] {
        let glyph = Face::new(data, 0, weight).unwrap().glyph('I');
        matches_direct(&mut atlas, data, glyph, weight, Family::Serif);
    }
}

#[test]
fn invalid_serif_bold_replacement_keeps_the_installed_font_and_cache() {
    let mut atlas = Atlas::new(REGULAR, 0, 256);
    atlas.set_serif_font(REGULAR, 0).unwrap();
    atlas.set_serif_bold_font(BOLD, 0).unwrap();
    let glyph = Face::new(BOLD, 0, 700).unwrap().glyph('I');
    matches_direct(&mut atlas, BOLD, glyph, 700, Family::Serif);
    for (data, index) in [(b"not a font".as_slice(), 0), (REGULAR, u32::MAX)] {
        let pages = atlas.pages().to_vec();
        assert_eq!(
            atlas.set_serif_bold_font(data, index),
            Err(FontError::BadFont)
        );
        assert_eq!(atlas.pages(), pages);
        matches_direct(&mut atlas, BOLD, glyph, 700, Family::Serif);
    }
}

#[test]
fn changing_family_fonts_keeps_static_serif_bold_registered() {
    let mut atlas = Atlas::new(REGULAR, 0, 256);
    atlas.set_serif_font(REGULAR, 0).unwrap();
    atlas.set_serif_bold_font(BOLD, 0).unwrap();
    let glyph = Face::new(BOLD, 0, 700).unwrap().glyph('I');
    matches_direct(&mut atlas, BOLD, glyph, 700, Family::Serif);
    atlas.set_family_fonts(None, Some((MONO, 0)));
    matches_direct(&mut atlas, BOLD, glyph, 700, Family::Serif);
}

#[test]
fn replacing_serif_invalidates_cached_faces_masks_and_packing() {
    let glyph = Face::new(REGULAR, 0, 400).unwrap().glyph('I');
    let mut atlas = Atlas::new(REGULAR, 0, 256);
    matches_direct(&mut atlas, REGULAR, glyph, 400, Family::Serif);
    atlas.set_serif_font(REGULAR, 0).unwrap();
    assert!(atlas.pages().is_empty());
    matches_direct(&mut atlas, REGULAR, glyph, 400, Family::Serif);
    let before = atlas.pages().to_vec();
    atlas.set_serif_font(BOLD, 0).unwrap();
    assert!(atlas.pages().is_empty());
    matches_direct(&mut atlas, BOLD, glyph, 400, Family::Serif);
    assert_ne!(atlas.pages(), before);
    let mut bytes = [0; 64 * 1024];
    let mask = atlas
        .mask(
            glyph,
            40.,
            400,
            Family::Serif,
            &mut Scratch::new(&mut bytes),
        )
        .unwrap();
    assert_eq!((mask.page, mask.x, mask.y), (0, 0, 0));
}

#[test]
fn replacing_serif_discards_packed_colour_pictures() {
    let mut atlas = Atlas::new(REGULAR, 0, 256);
    atlas.set_serif_font(COLOUR, 0).unwrap();
    let glyph = Face::new(COLOUR, 0, 400).unwrap().glyph('\u{e001}');
    let mut bytes = [0; 64 * 1024];
    let mask = atlas
        .mask(
            glyph,
            40.,
            400,
            Family::Serif,
            &mut Scratch::new(&mut bytes),
        )
        .unwrap();
    assert!(atlas.has_pictures());
    assert!(atlas.picture(mask.page).is_some());
    atlas.set_serif_font(REGULAR, 0).unwrap();
    assert!(!atlas.has_pictures());
    assert!(atlas.picture(mask.page).is_none());
}

#[test]
fn invalid_serif_bytes_or_index_leave_the_font_and_cached_masks_unchanged() {
    let mut atlas = Atlas::new(REGULAR, 0, 256);
    atlas.set_serif_font(VARIABLE, 0).unwrap();
    let glyph = Face::new(VARIABLE, 0, 700).unwrap().glyph('I');
    matches_direct(&mut atlas, VARIABLE, glyph, 700, Family::Serif);
    for (data, index) in [(b"not a font".as_slice(), 0), (REGULAR, u32::MAX)] {
        let pages = atlas.pages().to_vec();
        assert_eq!(atlas.set_serif_font(data, index), Err(FontError::BadFont));
        assert_eq!(atlas.pages(), pages);
        atlas
            .mask(glyph, 40., 700, Family::Serif, &mut Scratch::new(&mut []))
            .unwrap();
        matches_direct(&mut atlas, VARIABLE, glyph, 700, Family::Serif);
        matches_direct(&mut atlas, VARIABLE, glyph, 400, Family::Serif);
    }
}

#[test]
fn changing_family_fonts_keeps_serif_registered() {
    let mut atlas = Atlas::with_fonts(REGULAR, 0, Some((BOLD, 0)), None, 256);
    atlas.set_serif_font(VARIABLE, 0).unwrap();
    let glyph = Face::new(VARIABLE, 0, 700).unwrap().glyph('I');
    matches_direct(&mut atlas, VARIABLE, glyph, 700, Family::Serif);
    atlas.set_family_fonts(None, Some((MONO, 0)));
    assert!(atlas.pages().is_empty());
    matches_direct(&mut atlas, VARIABLE, glyph, 700, Family::Serif);
    let sans = Face::new(REGULAR, 0, 700).unwrap().glyph('I');
    matches_direct(&mut atlas, REGULAR, sans, 700, Family::Sans);
    let mono = Face::new(MONO, 0, 700).unwrap().glyph('I');
    matches_direct(&mut atlas, MONO, mono, 700, Family::Mono);
}

#[test]
fn registration_replacement_and_family_changes_preserve_ordered_fallback_slots() {
    let mut atlas = Atlas::new(REGULAR, 0, 256);
    atlas.add_fallback(MONO, 0).unwrap();
    atlas.add_fallback(VARIABLE, 0).unwrap();
    let primary = Face::new(COLOUR, 0, 400).unwrap();
    assert_eq!(primary.glyph('A'), 0);
    let mono = Face::new(MONO, 0, 400).unwrap();
    let variable = Face::new(VARIABLE, 0, 400).unwrap();
    for step in 0..4 {
        match step {
            0 => {}
            1 => atlas.set_serif_font(REGULAR, 0).unwrap(),
            2 => atlas.set_serif_font(COLOUR, 0).unwrap(),
            _ => atlas.set_family_fonts(Some((BOLD, 0)), None),
        }
        let fallbacks = atlas.fallback_faces(400);
        assert_eq!(fallbacks.len(), 2);
        for (actual, expected) in fallbacks.iter().zip([&mono, &variable]) {
            assert_eq!(actual.glyph('A'), expected.glyph('A'));
            assert_eq!(
                actual.advance(actual.glyph('A')),
                expected.advance(expected.glyph('A'))
            );
        }
        let mut bytes = [0; 64 * 1024];
        let scratch = &mut Scratch::new(&mut bytes);
        let line = layout_with_fallbacks(&primary, fallbacks, "A", 40., 256., scratch).unwrap();
        let [placed] = line.glyphs else {
            panic!("expected one fallback glyph")
        };
        assert_eq!((placed.fallback, placed.glyph), (1, mono.glyph('A')));
        for (fallback, face) in [(1, &mono), (2, &variable)] {
            let placed = inuit_text::Placed {
                fallback,
                glyph: face.glyph('A'),
                ..*placed
            };
            let mask = atlas
                .placed_mask(&placed, 40., 400, Family::Serif, scratch)
                .unwrap();
            let outline = raster::outline(face, placed.glyph, 40., scratch).unwrap();
            let direct = raster::rasterize(&outline, scratch).unwrap();
            assert_eq!(pixels(&atlas, mask), direct.pixels);
        }
    }
}
