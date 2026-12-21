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
