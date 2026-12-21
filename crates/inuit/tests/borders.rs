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
