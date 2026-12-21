//! A border shows the fill of its own box under it, as a style sheet draws it,
//! and a border on one side is drawn on that side alone.

use inuit::BorrowedHost;

const GEIST: &[u8] = include_bytes!("../../../examples/fonts/Geist[wght].ttf");

/// A box that fills a square canvas, with the rest of its style, and its pixels.
fn pixels(style: &str, size: u32) -> Vec<u8> {
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column","style":{{"width":{size}.0,"height":{size}.0,{style}}},"children":[]}}]}}"#);
    let mut host = BorrowedHost::from_font(GEIST, 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", size as f32, size as f32, 1.0).unwrap();
    inuit::software(&frame)
}

/// The colour of a pixel, as red, green and blue.
fn rgb(pixels: &[u8], size: u32, x: u32, y: u32) -> [u8; 3] {
    let at = ((y * size + x) * 4) as usize;
    [pixels[at + 2], pixels[at + 1], pixels[at]]
}

#[test]
fn a_translucent_border_shows_the_fill_of_its_box_under_it() {
    // White at an eighth of its strength over #1b1b1f, as the border of
    // Rover's bar is: the page behind the box is white.
    let pixels = pixels(r##""backgroundColor":"#1b1b1f","borderWidth":1.0,"borderColor":"#ffffff1f""##, 40);
    for (x, y) in [(0, 20), (20, 0), (39, 20), (20, 39)] {
        assert_eq!(rgb(&pixels, 40, x, y), [0x37, 0x37, 0x3a], "the border at ({x}, {y}) is white at an eighth of its strength over the fill of the box");
    }
    assert_eq!(rgb(&pixels, 40, 20, 20), [0x1b, 0x1b, 0x1f], "and the fill fills the rest");
}

#[test]
fn a_border_on_one_side_is_drawn_on_that_side_alone() {
    // A rule under a box, as the title of a section of the settings names it.
    let pixels = pixels(r##""backgroundColor":"#1e1e2e","borderColor":"#313244","classes":["border-b"]"##, 40);
    for x in [0, 20, 39] {
        assert_eq!(rgb(&pixels, 40, x, 39), [0x31, 0x32, 0x44], "the rule runs along the bottom of the box");
        assert_eq!(rgb(&pixels, 40, x, 38), [0x1e, 0x1e, 0x2e], "and is one point wide");
    }
    for (x, y) in [(0, 20), (20, 0), (39, 20)] {
        assert_eq!(rgb(&pixels, 40, x, y), [0x1e, 0x1e, 0x2e], "no border is drawn on the top, the left or the right");
    }
}

#[test]
fn the_title_of_a_section_has_the_rule_its_class_names_under_it() {
    let mut host = BorrowedHost::from_font(GEIST, 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/settings/general.inui")).unwrap();
    let frame = host.frame(ir.as_bytes(), include_bytes!("../../../examples/settings/default.json"), 460.0, 420.0, 2.0).unwrap();
    let pixels = inuit::software(&frame);
    // 24 points of padding, a line of 24 and 12 points under it: the rule is at 60 points.
    for x in [50, 460, 870] {
        assert_eq!((rgb(&pixels, 920, x, 120), rgb(&pixels, 920, x, 121)), ([0x31, 0x32, 0x44], [0x31, 0x32, 0x44]), "the rule of `border-b border-#313244` at x = {x}");
        assert_eq!((rgb(&pixels, 920, x, 119), rgb(&pixels, 920, x, 122)), ([0x1e, 0x1e, 0x2e], [0x1e, 0x1e, 0x2e]), "and it is one point wide");
    }
}
