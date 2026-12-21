//! The fonts a host is given draw the families and weights a screen asks for:
//! a monospace family from a monospace font, a bold or semibold weight from
//! the bold file of a family or from a variable font, and a serif family from
//! the sans font when the host has no serif font.

use inuit_core::tree::Kind;
use inuit::Host;
use inuit_text::Face;

const GEIST: &[u8] = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
const GEIST_REGULAR: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const GEIST_BOLD: &[u8] = include_bytes!("../../../examples/fonts/Geist-Bold.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");

#[cfg(target_os = "macos")]
#[test]
fn each_missing_keycap_draws_its_own_fallback_mask() {
    use inuit_text::raster;

    let keys = "⌘⌥⌃⎋⏎";
    let source = format!("vstack\n  span text-[40px]\n    \"{keys}\"\n");
    let ir = inuit_crepus::lower_for_inuit(&source).unwrap();
    let geist = Face::new(GEIST, 0, 400).unwrap();
    let mut host = Host::new(GEIST.to_vec(), 0).unwrap();
    let fonts = inuit::system_fallbacks();
    for (data, index) in &fonts {
        host.add_fallback(data.clone(), *index).unwrap();
    }
    let frame = host.frame(ir.as_bytes(), b"{}", 390., 100., 1.).unwrap();
    let blits: Vec<_> = frame.records.iter().filter(|r| r.op == inuit_scene::op::BLIT).collect();
    assert_eq!(blits.len(), keys.chars().count());
    let mut masks = Vec::new();
    for (ch, blit) in keys.chars().zip(blits) {
        assert_eq!(geist.glyph(ch), 0);
        let face = fonts.iter().map(|(data, index)| Face::new(data, *index, 400).unwrap())
            .find(|face| face.glyph(ch) != 0).expect("a system font covers the key");
        let mut buffer = vec![0; 128 * 1024];
        let mut scratch = inuit_core::scratch::Scratch::new(&mut buffer);
        let outline = raster::outline(&face, face.glyph(ch), 40., &mut scratch).unwrap();
        let expected = raster::rasterize(&outline, &mut scratch).unwrap();
        let page = frame.pages[blit.extra as usize];
        let [x, y, w, h] = blit.detail.map(|n| n as usize);
        assert_eq!((w, h), (expected.width as usize, expected.height as usize));
        let mut pixels = Vec::new();
        for row in y..y + h {
            let start = row * page.width as usize + x;
            pixels.extend_from_slice(&page.pixels[start..start + w]);
        }
        assert!(pixels.iter().any(|&n| n > 0) && !masks.contains(&pixels), "{ch}");
        assert_eq!(pixels, expected.pixels, "{ch}");
        masks.push(pixels);
    }
}

#[test]
fn geist_keeps_its_own_letters_and_only_return_uses_mono() {
    let ir = inuit_crepus::lower_for_inuit("vstack\n  span text-[20px]\n    \"i⏎i\"\n").unwrap();
    let mut host = Host::new(GEIST.to_vec(), 0).unwrap();
    host.add_fallback(GEIST_MONO.to_vec(), 0).unwrap();
    host.set_bold_font(GEIST_BOLD.to_vec(), 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 390., 100., 1.).unwrap();
    let text = frame.layout.nodes.iter().find_map(|node| node.text).unwrap();
    let geist = Face::new(GEIST, 0, 400).unwrap();
    let mono = Face::new(GEIST_MONO, 0, 400).unwrap();
    let letter = geist.glyph('i');
    let advance = geist.advance(letter) * 20.;
    assert_eq!(text.glyphs.iter().map(|g| (g.fallback, g.glyph)).collect::<Vec<_>>(),
        [(0, letter), (1, mono.glyph('⏎')), (0, letter)]);
    assert!((text.width - (2. * advance + 12.)).abs() < 0.01);
    assert!((text.glyphs[2].x - (advance + 12.)).abs() < 0.01);
    assert_eq!(frame.records.iter().filter(|r| r.op == inuit_scene::op::BLIT).count(), 3);
}

#[test]
fn the_first_matching_fallback_sets_the_wrap_point() {
    let geist = Face::new(GEIST, 0, 400).unwrap();
    let fonts = [Face::new(GEIST_REGULAR, 0, 400).unwrap(), Face::new(GEIST_MONO, 0, 400).unwrap(),
        Face::new(GEIST_MONO, 0, 700).unwrap()];
    let mut buffer = [0; 4096];
    let mut scratch = inuit_core::scratch::Scratch::new(&mut buffer);
    for (width, lines) in [(24., 1), (23., 2)] {
        let text = inuit_text::layout_with_fallbacks(&geist, &fonts, "⏎⏎", 20., width, &mut scratch).unwrap();
        assert_eq!(text.lines, lines);
        assert!((text.min_width - 24.).abs() < 0.01);
        assert!(text.glyphs.iter().all(|g| g.fallback == 2));
    }
}

#[test]
fn equal_glyph_numbers_in_two_fonts_do_not_share_a_mask() {
    use inuit_core::tree::Family;
    use inuit_text::{Atlas, MaskSource, Placed};

    let mut atlas = Atlas::new(GEIST, 0, 256);
    atlas.add_fallback(GEIST_MONO, 0).unwrap();
    let mut buffer = vec![0; 128 * 1024];
    let mut scratch = inuit_core::scratch::Scratch::new(&mut buffer);
    let glyph = Face::new(GEIST, 0, 400).unwrap().glyph('A');
    let placed = Placed { glyph, fallback: 1, x: 0., baseline: 0. };
    let main = atlas.mask(glyph, 32., 400, Family::Sans, &mut scratch).unwrap();
    let other = atlas.placed_mask(&placed, 32., 400, Family::Sans, &mut scratch).unwrap();
    assert!(!main.is_empty() && !other.is_empty());
    assert_ne!(main, other);
    assert_eq!(main, atlas.mask(glyph, 32., 400, Family::Sans, &mut scratch).unwrap());
}

/// The width of a word laid out with one face at 20 pixels to the em, which
/// is 10 points at the scale the screen is drawn in.
fn width_of(face: &Face<'_>, text: &str) -> f32 {
    let mut buffer = [0u8; 16 * 1024];
    let mut scratch = inuit_core::scratch::Scratch::new(&mut buffer);
    inuit_text::layout(face, text, 20.0, f32::INFINITY, &mut scratch).unwrap().width
}

/// The fonts a host is given: a sans font, and the bold and the monospace
/// files when they are named.
struct Fonts<'a> {
    sans: &'a [u8],
    bold: Option<&'a [u8]>,
    mono: Option<&'a [u8]>,
}

/// Lays a screen of texts out with the fonts, and gives the width of each
/// text's layout and the glyph each starts with, in the order the texts come.
fn laid(fonts: Fonts<'_>, source: &str) -> Vec<(f32, u16)> {
    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    let mut host = Host::new(fonts.sans.to_vec(), 0).unwrap();
    if let Some(bold) = fonts.bold {
        host.set_bold_font(bold.to_vec(), 0).unwrap();
    }
    if let Some(mono) = fonts.mono {
        host.set_mono_font(mono.to_vec(), 0).unwrap();
    }
    let frame = host.frame(ir.as_bytes(), b"{}", 390.0, 844.0, 2.0).unwrap();
    assert!(frame.warnings().is_empty(), "{:?}", frame.warnings());
    frame
        .screen
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.kind == Kind::Text)
        .filter_map(|(index, _)| frame.layout.nodes[index].text.as_ref())
        .map(|text| (text.width, text.glyphs[0].glyph))
        .collect()
}

/// Four widths of the same word, each at 10 points, in the regular, medium,
/// semibold and bold weights.
const WEIGHTS: &str = "vstack\n  span text-[10px]\n    \"iiii\"\n  span font-medium text-[10px]\n    \"iiii\"\n  span font-semibold text-[10px]\n    \"iiii\"\n  span font-bold text-[10px]\n    \"iiii\"\n";
const MONO: &str = "vstack\n  span font-mono text-[10px]\n    \"iiii\"\n  span text-[10px]\n    \"iiii\"\n";

#[test]
fn text_of_the_monospace_family_is_drawn_with_the_monospace_font() {
    let laid = laid(Fonts { sans: GEIST, bold: None, mono: Some(GEIST_MONO) }, MONO);
    assert_eq!(laid.len(), 2);
    // Every glyph of Geist Mono moves the pen 600 units of a thousand, so
    // four of them at 20 pixels to the em are 48 pixels wide.
    assert!((laid[0].0 - 48.0).abs() < 0.01, "{}", laid[0].0);
    assert_ne!(laid[0].0, laid[1].0, "the sans text is {} wide", laid[1].0);
    let mono = Face::new(GEIST_MONO, 0, 400).unwrap();
    assert_eq!(laid[0].1, mono.glyph('i'));
}

#[test]
fn without_a_monospace_font_the_sans_font_draws_every_family() {
    for classes in ["font-mono", "font-serif", "font-sans"] {
        let source = format!("vstack\n  span {classes} text-[10px]\n    \"iiii\"\n  span text-[10px]\n    \"iiii\"\n");
        let laid = laid(Fonts { sans: GEIST, bold: None, mono: None }, &source);
        assert_eq!(laid.len(), 2, "{classes}");
        assert_eq!(laid[0], laid[1], "{classes}");
    }
}

#[test]
fn a_family_of_two_files_draws_its_bold_weights_from_the_bold_file() {
    let laid = laid(Fonts { sans: GEIST_REGULAR, bold: Some(GEIST_BOLD), mono: None }, WEIGHTS);
    assert_eq!(laid.len(), 4);
    let regular = Face::new(GEIST_REGULAR, 0, 400).unwrap();
    let bold = Face::new(GEIST_BOLD, 0, 400).unwrap();
    // The word as the regular file lays it out, and as the bold file lays it out.
    let (light, heavy) = (width_of(&regular, "iiii"), width_of(&bold, "iiii"));
    assert_ne!(light, heavy);
    // The regular and the medium weight come from the regular file, and the
    // semibold and the bold weight from the bold file.
    assert!((laid[0].0 - light).abs() < 0.01 && (laid[1].0 - light).abs() < 0.01, "{laid:?} with a regular width of {light} and a bold width of {heavy}");
    assert!((laid[2].0 - heavy).abs() < 0.01 && (laid[3].0 - heavy).abs() < 0.01, "{laid:?}");
    assert_eq!((laid[2].1, laid[3].1), (bold.glyph('i'), bold.glyph('i')));
    assert_eq!((laid[0].1, laid[1].1), (regular.glyph('i'), regular.glyph('i')));
}

#[test]
fn without_a_bold_file_every_weight_comes_from_the_regular_file() {
    let laid = laid(Fonts { sans: GEIST_REGULAR, bold: None, mono: None }, WEIGHTS);
    assert!(laid.windows(2).all(|pair| pair[0] == pair[1]), "{laid:?}");
}

#[test]
fn a_variable_font_gives_every_weight_itself() {
    let laid = laid(Fonts { sans: GEIST, bold: Some(GEIST_BOLD), mono: None }, WEIGHTS);
    // The four weights grow wider, each from the variable font at its own weight,
    // and the bold file that was also given is left alone.
    assert!(laid.windows(2).all(|pair| pair[0].0 < pair[1].0), "{laid:?}");
    let variable = Face::new(GEIST, 0, 600).unwrap();
    assert!((laid[2].0 - width_of(&variable, "iiii")).abs() < 0.01, "{laid:?}");
    let bold = Face::new(GEIST, 0, 700).unwrap();
    assert!((laid[3].0 - width_of(&bold, "iiii")).abs() < 0.01, "{laid:?}");
}
