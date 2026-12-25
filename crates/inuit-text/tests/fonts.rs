//! The fonts under `examples/fonts`, under the SIL Open Font License, prove
//! what the crate draws with a real font file: a font with CFF outlines, a
//! variable font at the weight it is asked for, pair kerning from `GPOS` and
//! from the `kern` table, and a monospace font beside a sans font.

use inuit_core::scratch::Scratch;
use inuit_text::raster;
use inuit_text::{layout, Face, FontError};

/// Geist Sans, variable from 100 to 900, with TrueType outlines. Its em is
/// a thousand units.
const GEIST: &[u8] = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
/// Geist Sans at 400, with CFF outlines.
const GEIST_CFF: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.otf");
/// Geist Mono, variable, whose every glyph moves the pen 600 units.
const GEIST_MONO: &[u8] = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
/// Instrument Sans, variable in width and in weight, with TrueType outlines.
const INSTRUMENT: &[u8] = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
/// Geist Sans at 400 and at 700, as two files of one family.
#[cfg(feature = "atlas")]
const GEIST_REGULAR: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
#[cfg(feature = "atlas")]
const GEIST_BOLD: &[u8] = include_bytes!("../../../examples/fonts/Geist-Bold.ttf");

// These two tests assert values specific to the tables in Arial and Arial Narrow.
fn arial(name: &str, windows_name: &str) -> Option<Vec<u8>> {
    let path = match std::env::var_os("WINDIR") {
        Some(dir) if cfg!(windows) => std::path::PathBuf::from(dir).join("Fonts").join(windows_name),
        _ => std::path::PathBuf::from("/System/Library/Fonts/Supplemental").join(name),
    };
    match std::fs::read(&path) {
        Ok(data) => Some(data),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("Skipping kerning check: {name} is not installed");
            None
        }
        Err(e) => panic!("Cannot read {}: {e}", path.display()),
    }
}

/// The width of a line of text, in device pixels at `px` pixels per em.
fn width(face: &Face<'_>, text: &str, px: f32) -> f32 {
    let mut buffer = [0u8; 16 * 1024];
    let mut scratch = Scratch::new(&mut buffer);
    let laid = layout(face, text, px, f32::INFINITY, &mut scratch).unwrap();
    assert_eq!(laid.lines, 1);
    laid.width
}

/// The ink of a glyph's mask: the sum of its coverage.
fn ink_of(face: &Face<'_>, ch: char, px: f32) -> (u32, u32, u32) {
    let mut buffer = [0u8; 64 * 1024];
    let mut scratch = Scratch::new(&mut buffer);
    let outline = raster::outline(face, face.glyph(ch), px, &mut scratch).unwrap();
    let mask = raster::rasterize(&outline, &mut scratch).unwrap();
    let ink: u32 = mask.pixels.iter().map(|pixel| u32::from(*pixel)).sum();
    (ink, mask.width, mask.height)
}

#[test]
fn overlapping_glyph_contours_keep_their_nonzero_fill() {
    use raster::{Outline, Segment};
    let square = [
        Segment { x0: 1., y0: 0., x1: 1., y1: 1. },
        Segment { x0: 1., y0: 1., x1: 2., y1: 1. },
        Segment { x0: 2., y0: 1., x1: 2., y1: 0. },
        Segment { x0: 2., y0: 0., x1: 1., y1: 0. },
    ];
    let segments = square.repeat(256);
    let outline = Outline { segments: &segments, left: 0, top: 0, width: 3, height: 1 };
    let mut buffer = [0; 8192];
    let mask = raster::rasterize(&outline, &mut Scratch::new(&mut buffer)).unwrap();
    assert_eq!(mask.pixels, [0, 255, 0]);
}

#[test]
fn glyph_scans_clip_fractional_spans_and_preserve_holes() {
    use raster::{Outline, Segment};
    // The outside edges cross the mask bounds. The two gaps leave 3/4,
    // 1/2 and 1/4 of their boundary pixels covered.
    let segments = [
        (-0.25, false),
        (2.75, true),
        (-2.5, true),
        (0., true),
        (1.5, false),
        (3.25, false),
    ]
    .map(|(x, up)| Segment {
        x0: x,
        x1: x,
        y0: if up { 1. } else { 0. },
        y1: if up { 0. } else { 1. },
    });
    let outline = Outline {
        segments: &segments,
        left: -2,
        top: 0,
        width: 5,
        height: 1,
    };
    let mut buffer = [0; 5];
    let mask = raster::rasterize(&outline, &mut Scratch::new(&mut buffer)).unwrap();
    assert_eq!(mask.pixels, [255, 191, 255, 128, 64]);
}

#[test]
fn glyph_row_keeps_edges_touching_its_first_and_last_samples() {
    use raster::{Outline, Segment};
    let mut segments = vec![Segment { x0: 0., y0: 2., x1: 1., y1: 3. }; 17];
    for (x, start, end) in [(0., -0.875, -0.75), (1., -0.125, 0.), (2., -1., -0.875)] {
        segments.push(Segment { x0: x, y0: start, x1: x, y1: end });
        segments.push(Segment { x0: x + 1., y0: end, x1: x + 1., y1: start });
    }
    let outline = Outline { segments: &segments, left: 0, top: -1, width: 3, height: 1 };
    let mut buffer = [0; 3];
    let mask = raster::rasterize(&outline, &mut Scratch::new(&mut buffer)).unwrap();
    assert_eq!(mask.pixels, [64, 64, 0]);
}

#[test]
fn glyph_mask_saturates_an_unrepresentable_bearing() {
    let outline = raster::Outline { segments: &[], left: 0, top: i32::MIN, width: 1, height: 1 };
    let mut buffer = [0; 1];
    let mask = raster::rasterize(&outline, &mut Scratch::new(&mut buffer)).unwrap();
    assert_eq!(mask.top, i32::MAX);
}

#[test]
fn glyph_scans_keep_every_stripe_when_the_row_or_crossings_spill() {
    use raster::{Outline, Segment};
    for (width, stripes) in [(64, 8), (64, 9), (65, 8), (65, 9)] {
        let mut segments = Vec::new();
        for i in (0..stripes).rev() {
            let x = (i * 3) as f32;
            segments.push(Segment { x0: x, y0: 0., x1: x, y1: 2. });
            segments.push(Segment { x0: x + 1., y0: 2., x1: x + 1., y1: 0. });
        }
        let outline = Outline { segments: &segments, left: 0, top: 0, width, height: 2 };
        let mut buffer = [0; 512];
        let mut scratch = Scratch::new(&mut buffer);
        let mask = raster::rasterize(&outline, &mut scratch).unwrap();
        for (i, &pixel) in mask.pixels.iter().enumerate() {
            let x = i as u32 % width;
            assert_eq!(pixel, if x < stripes * 3 && x % 3 == 0 { 255 } else { 0 });
        }
        if width == 64 && stripes == 8 {
            assert_eq!(scratch.used(), mask.pixels.len());
        }
    }
}

#[test]
fn pinyin_space_uses_the_first_face_that_maps_it_without_drawing_a_box() {
    let Ok(bytes) = std::fs::read("/System/Library/Fonts/Helvetica.ttc") else {
        eprintln!("Skipping Pinyin space: Helvetica is not installed");
        return;
    };
    let geist = Face::new(GEIST, 0, 400).unwrap();
    let helvetica = Face::new(&bytes, 0, 400).unwrap();
    let space = helvetica.glyph('\u{2006}');
    assert_eq!(geist.glyph('\u{2006}'), 0);
    assert_ne!(space, 0);
    let advance = helvetica.advance(space) * 48.;
    let fallbacks = [Face::new(GEIST, 0, 400).unwrap(), helvetica, Face::new(&bytes, 0, 400).unwrap()];
    for (primary, slot) in [(&geist, 2), (&fallbacks[1], 0)] {
        let mut buffer = [0; 16384];
        let scratch = &mut Scratch::new(&mut buffer);
        let line = inuit_text::layout_with_fallbacks(primary, &fallbacks, "i\u{2006}n", 48., 200., scratch).unwrap();
        let [_, gap, next] = line.glyphs else { panic!("expected three characters") };
        assert_eq!((gap.fallback, gap.glyph), (slot, space));
        assert!((next.x - gap.x - advance).abs() < 0.001);
        let outline = raster::outline(&fallbacks[1], gap.glyph, 48., scratch).unwrap();
        let mask = raster::rasterize(&outline, scratch).unwrap();
        assert!(mask.pixels.iter().all(|&alpha| alpha == 0));
    }
}

#[test]
fn cff2_closes_the_last_contour_at_the_end_of_the_charstring() {
    // Keep Geist's 1000-unit em and replace its CFF table with a CFF2 square.
    // The last edge, from (0,32) to (0,0), is implicit in the charstring.
    let mut font = GEIST_CFF.to_vec();
    let entry = font[12..].chunks_exact_mut(16).find(|e| &e[..4] == b"CFF ").unwrap();
    entry[..4].copy_from_slice(b"CFF2");
    let offset = u32::from_be_bytes(entry[8..12].try_into().unwrap()) as usize;
    let table = [
        2, 0, 5, 0, 4, 152, 17, 169, 24, // CharStrings at 13, variation store at 30
        0, 0, 0, 0, // no global subroutines
        0, 0, 0, 1, 1, 1, 11, // one ten-byte charstring
        139, 139, 21, 171, 139, 139, 171, 107, 139, 5, // rmoveto, rlineto
        0, 22, 0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 16, // default variation data
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // no axes, regions or deltas
    ];
    font[offset..offset + table.len()].copy_from_slice(&table);
    let face = Face::new(&font, 0, 400).unwrap();
    let mut buffer = [0; 4096];
    let mut scratch = Scratch::new(&mut buffer);
    let outline = raster::outline(&face, 0, 125., &mut scratch).unwrap();
    assert_eq!(raster::rasterize(&outline, &mut scratch).unwrap().pixels, &[255; 16]);
}

#[test]
fn a_font_with_cff_outlines_is_drawn_like_one_with_truetype_outlines() {
    let cff = Face::new(GEIST_CFF, 0, 700).unwrap();
    assert!(!cff.is_variable() && !cff.is_italic());
    assert!(cff.has_outlines());
    let (ink, width, height) = ink_of(&cff, 'A', 40.0);
    assert!(width == 26 && height == 29, "{width} by {height}");
    assert!(ink > 50_000 && ink < 70_000, "ink {ink}");
    // The same glyph in the TrueType file of the family has the same advance
    // and, to within a rounding, the same ink.
    let truetype = Face::new(GEIST, 0, 400).unwrap();
    assert!((cff.advance(cff.glyph('A')) - 0.668).abs() < 0.001);
    assert!((cff.advance(cff.glyph('A')) - truetype.advance(truetype.glyph('A'))).abs() < 0.001);
    let (true_ink, _, _) = ink_of(&truetype, 'A', 40.0);
    assert!(ink.abs_diff(true_ink) < 500, "{ink} against {true_ink}");
    // A font that is not a font is refused by name.
    assert_eq!(Face::new(b"not a font", 0, 400).err(), Some(FontError::BadFont));
}

#[test]
fn a_variable_font_is_drawn_at_the_weight_it_is_asked_for() {
    let mut stems = Vec::new();
    let mut inks = Vec::new();
    for weight in [400u16, 500, 600, 700] {
        let face = Face::new(GEIST, 0, weight).unwrap();
        assert!(face.is_variable());
        let (ink, width, _) = ink_of(&face, 'I', 40.0);
        stems.push(width);
        inks.push(ink);
    }
    // The stem of an `I` grows with the weight, and so does its ink.
    assert!(stems.windows(2).all(|pair| pair[0] <= pair[1]), "{stems:?}");
    assert!(stems[0] < stems[3], "{stems:?}");
    assert!(inks.windows(2).all(|pair| pair[0] < pair[1]), "{inks:?}");
    // In Geist an `A` moves the pen 668 units at 400 and 730 at 700.
    let regular = Face::new(GEIST, 0, 400).unwrap();
    let bold = Face::new(GEIST, 0, 700).unwrap();
    assert!((regular.advance(regular.glyph('A')) - 0.668).abs() < 0.001);
    assert!((bold.advance(bold.glyph('A')) - 0.730).abs() < 0.001);
    // A weight is kept to the axis of the font: 900 is its top and 100 its bottom.
    let black = Face::new(GEIST, 0, 1000).unwrap();
    assert!((black.advance(black.glyph('A')) - Face::new(GEIST, 0, 900).unwrap().advance(black.glyph('A'))).abs() < 0.001);
}

#[test]
fn pairs_are_kerned_from_gpos() {
    // Each line is a pair, the advance of each glyph in units of the em, and
    // the adjustment the font's `kern` lookups hold for the pair.
    let cases: [(&[u8], &[(&str, i32, i32, i32)]); 3] = [
        (GEIST, &[("AV", 668, 667, -106), ("To", 552, 573, -80), ("LT", 580, 552, -140), ("VA", 667, 668, -106), ("o,", 573, 201, 0)]),
        (GEIST_CFF, &[("AV", 668, 667, -106), ("To", 552, 573, -80)]),
        // Instrument Sans keeps its pairs in a lookup wrapped in an extension.
        (INSTRUMENT, &[("AV", 728, 728, -104), ("To", 648, 584, -106), ("o,", 584, 255, -49)]),
    ];
    for (font, pairs) in cases {
        let face = Face::new(font, 0, 400).unwrap();
        for (pair, left, right, adjustment) in pairs {
            // At a thousand pixels to the em, a unit is a pixel.
            let measured = width(&face, pair, 1000.0);
            let held = (left + right + adjustment) as f32;
            assert!((measured - held).abs() < 0.5, "{pair} in the font is {measured}, and its tables hold {held}");
            let (first, second) = (pair.chars().next().unwrap(), pair.chars().nth(1).unwrap());
            assert!((face.kerning(face.glyph(first), face.glyph(second)) * 1000.0 - *adjustment as f32).abs() < 0.01);
        }
    }
    // A monospace font holds no pair kerning, and none is applied.
    let mono = Face::new(GEIST_MONO, 0, 400).unwrap();
    assert_eq!(width(&mono, "AV", 1000.0), 1200.0);
}

#[test]
fn the_kern_table_is_read_when_gpos_positions_no_pairs() {
    let Some(data) = arial("Arial Narrow.ttf", "arialn.ttf") else { return };
    let face = Face::new(&data, 0, 400).unwrap();
    // In Arial Narrow, `A` and `V` each move the pen 1120 units of 2048, and
    // `A` moves back 123 before a `V`, in its `kern` table.
    let measured = width(&face, "AV", 2048.0);
    assert!((measured - 2117.0).abs() < 0.5, "AV is {measured}, and its tables hold 2117");
    // A pair the table does not hold keeps the sum of its advances, and a
    // space is kerned like any glyph: `T` moves back 29 before a space.
    assert!((width(&face, "o,", 2048.0) - 1401.0).abs() < 0.5);
    assert!((width(&face, "T o", 2048.0) - 2398.0).abs() < 0.5);
}

#[test]
fn a_font_with_both_tables_is_kerned_once() {
    let Some(data) = arial("Arial.ttf", "arial.ttf") else { return };
    let face = Face::new(&data, 0, 400).unwrap();
    // Arial keeps `AV` in its `kern` table at -152 and in `GPOS` at the same value.
    // The pair is moved once, not twice.
    let measured = width(&face, "AV", 2048.0);
    assert!((measured - 2580.0).abs() < 0.5, "AV is {measured}, and its tables hold 2580");
    assert!((measured - 2428.0).abs() > 1.0, "the kerning was applied twice");
}

#[test]
fn a_line_breaks_at_the_kerned_width() {
    let face = Face::new(GEIST, 0, 400).unwrap();
    let whole = width(&face, "AV To", 100.0);
    // One pixel less than the line's width moves the last word to a new line,
    // kerning included.
    let mut buffer = [0u8; 16 * 1024];
    let mut scratch = Scratch::new(&mut buffer);
    let laid = layout(&face, "AV To", 100.0, whole - 1.0, &mut scratch).unwrap();
    assert_eq!(laid.lines, 2, "{whole}");
    let (first, last) = (&laid.glyphs[0], &laid.glyphs[2]);
    assert!(last.x == 0.0 && last.baseline > first.baseline, "{:?}", laid.glyphs);
}

/// An atlas keeps a mask for each family: the same glyph number is another
/// glyph in another font.
#[test]
#[cfg(feature = "atlas")]
fn an_atlas_keeps_a_mask_for_each_family() {
    use inuit_text::atlas::Atlas;
    use inuit_text::MaskSource;
    use inuit_core::tree::Family;
    let sans = Face::new(GEIST, 0, 400).unwrap();
    let mono = Face::new(GEIST_MONO, 0, 400).unwrap();
    let mut buffer = [0u8; 1024 * 1024];
    let mut scratch = Scratch::new(&mut buffer);
    let mut atlas = Atlas::with_fonts(GEIST, 0, None, Some((GEIST_MONO, 0)), 256);
    let sans_a = atlas.mask(sans.glyph('A'), 20.0, 400, Family::Sans, &mut scratch).unwrap();
    let mono_a = atlas.mask(mono.glyph('A'), 20.0, 400, Family::Mono, &mut scratch).unwrap();
    assert_ne!((sans_a.page, sans_a.x, sans_a.y), (mono_a.page, mono_a.x, mono_a.y));
    // Geist Mono's `A` is narrower than Geist's at the same size.
    assert!(mono_a.width < sans_a.width, "{} against {}", mono_a.width, sans_a.width);
    // Without a monospace font, a text of the monospace family is drawn with the sans font.
    let mut sans_only = Atlas::new(GEIST, 0, 256);
    let plain = sans_only.mask(sans.glyph('A'), 20.0, 400, Family::Mono, &mut scratch).unwrap();
    assert_eq!((sans_a.width, sans_a.height, sans_a.left, sans_a.top), (plain.width, plain.height, plain.left, plain.top));
}

/// A family given as a regular file and a bold file draws its heavy weights
/// from the bold file, and a variable font gives every weight itself.
#[test]
#[cfg(feature = "atlas")]
fn a_family_of_two_files_draws_its_bold_weights_from_the_bold_file() {
    use inuit_text::atlas::Atlas;
    use inuit_text::MaskSource;
    use inuit_core::tree::Family;
    let regular = Face::new(GEIST_REGULAR, 0, 400).unwrap();
    let bold = Face::new(GEIST_BOLD, 0, 400).unwrap();
    assert!(!regular.is_variable() && !bold.is_variable());
    let mut buffer = [0u8; 1024 * 1024];
    let mut scratch = Scratch::new(&mut buffer);
    let mut atlas = Atlas::with_fonts(GEIST_REGULAR, 0, Some((GEIST_BOLD, 0)), None, 256);
    let medium = atlas.mask(regular.glyph('I'), 40.0, 500, Family::Sans, &mut scratch).unwrap();
    let semibold = atlas.mask(regular.glyph('I'), 40.0, 600, Family::Sans, &mut scratch).unwrap();
    // The stem of a semibold `I` is the stem of the bold file's `I`, and is wider than the regular one.
    assert!(semibold.width > medium.width, "{} against {}", semibold.width, medium.width);
    let mut bold_only = Atlas::new(GEIST_BOLD, 0, 256);
    let bold_i = bold_only.mask(bold.glyph('I'), 40.0, 600, Family::Sans, &mut scratch).unwrap();
    assert_eq!((semibold.width, semibold.height), (bold_i.width, bold_i.height));
    // A variable font needs no bold file: its weight 600 is its own.
    let variable = Face::new(GEIST, 0, 600).unwrap();
    let mut variable_only = Atlas::new(GEIST, 0, 256);
    let own = variable_only.mask(variable.glyph('I'), 40.0, 600, Family::Sans, &mut scratch).unwrap();
    let (semibold_width, medium_width) = (semibold.width, medium.width);
    assert!(own.width < semibold_width && own.width > medium_width, "{} against {semibold_width} and {medium_width}", own.width);
}
