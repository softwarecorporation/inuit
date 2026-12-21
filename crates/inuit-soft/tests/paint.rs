//! The painter on a whole screen. The font is Arial from the machine the
//! tests run on, and the tests do nothing where it is not installed.

use inuit_core::scratch::Scratch;
use inuit_core::{read_view_ir, Screen};
use inuit_layout::{layout, Layout};
use inuit_scene::{build, DrawRecord};
use inuit_soft::{paint, Target};
use inuit_text::atlas::Atlas;
use inuit_text::{MaskPage, SingleFace};

fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

fn leak_bytes(bytes: Vec<u8>) -> &'static mut [u8] {
    Box::leak(bytes.into_boxed_slice())
}

fn arial() -> Option<&'static [u8]> {
    let data = std::fs::read("/System/Library/Fonts/Supplemental/Arial.ttf").ok()?;
    Some(leak_bytes(data))
}

const KEYCAP: &str = r##"{"version":7,"root":[{"kind":"if","condition":"selected","thenChildren":[{"kind":"stack","axis":"row","alignItems":"center","justifyContent":"center","style":{"backgroundColor":"#e4e4e7","cornerRadius":4.0},"children":[{"kind":"text","content":"","bind":"title","style":{"fontSize":12.0,"foregroundColor":"#18181b"}}]}],"elseChildren":[{"kind":"stack","axis":"row","alignItems":"center","justifyContent":"center","style":{"backgroundColor":"#414147","cornerRadius":4.0},"children":[{"kind":"text","content":"","bind":"title","style":{"fontSize":12.0,"foregroundColor":"#ededf0"}}]}]}]}"##;

/// Reads, lays out and draws the keycap into a picture of 64 by 24 pixels.
fn keycap(font: &'static [u8], selected: bool) -> (Screen<'static>, Layout<'static>, usize, Vec<u8>) {
    let scratch = leak(Scratch::new(leak_bytes(vec![0u8; 1024 * 1024])));
    let context = format!(r#"{{"selected":{selected},"title":"Ctrl"}}"#);
    let screen: Screen<'static> =
        read_view_ir(leak_bytes(KEYCAP.as_bytes().to_vec()), Some(leak_bytes(context.into_bytes())), 1.0, scratch).unwrap();
    let face = leak(Font::new(font, 0, 400).unwrap());
    let layout: Layout<'static> = layout(&screen, 64.0, 24.0, &mut SingleFace(face), scratch).unwrap();
    let mut atlas = Atlas::new(font, 0, 256);
    let mut records = vec![DrawRecord::fill([0.0; 4], [0.0; 4], 0); 256];
    let count = build(&screen, &layout, &mut atlas, scratch, &mut records).unwrap();
    let pages: Vec<MaskPage> = atlas.pages().iter().map(|page| MaskPage { width: page.width, height: page.height, pixels: &page.data }).collect();
    let mut pixels = vec![9u8; 64 * 24 * 4];
    paint(&records[..count], &pages, &mut Target { pixels: &mut pixels, stride: 64 * 4, width: 64, height: 24 });
    (screen, layout, count, pixels)
}

use inuit_text::Face as Font;

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * 64 + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

#[test]
fn the_keycap_is_drawn_in_both_states() {
    let Some(font) = arial() else { return };
    for (selected, background) in [(true, [0xe7u8, 0xe4, 0xe4, 255]), (false, [0x47u8, 0x41, 0x41, 255])] {
        let (screen, layout, count, pixels) = keycap(font, selected);
        assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
        assert!(screen.warnings.is_empty(), "{:?}", screen.warnings);
        // The screen behind the keycap, the keycap, then one record for each
        // glyph of `Ctrl`.
        assert_eq!(count, 6, "{count}");
        assert_eq!(pixel(&pixels, 2, 12), background, "the plain background");
        let screen = [255u8, 255, 255, 255];
        assert_eq!(pixel(&pixels, 0, 0), screen, "the corner is outside the rounded box");
        assert_eq!(pixel(&pixels, 63, 23), screen, "the opposite corner");
        assert_eq!(pixel(&pixels, 10, 0), background, "the straight top edge is inside");
        // A pixel whose centre is just inside the round corner is part covered.
        let soft = pixel(&pixels, 2, 0);
        assert!(soft[2] > background[2] && soft[2] < 255, "{soft:?}");
        let ink: usize = (0..24).flat_map(|y| (0..64).map(move |x| (x, y))).filter(|(x, y)| pixel(&pixels, *x, *y) != background && pixel(&pixels, *x, *y) != screen).count();
        assert!(ink > 40 && ink < 200, "{ink} pixels of ink");
        let darkest = (0..24).flat_map(|y| (0..64).map(move |x| (x, y))).map(|(x, y)| pixel(&pixels, x, y)[2]).min().unwrap();
        assert!(darkest < 80, "the text is dark: {darkest}");
    }
}

#[test]
fn a_record_is_confined_to_its_clip() {
    let mut pixels = vec![0u8; 4 * 4 * 4];
    let record = DrawRecord::fill([0.0, 0.0, 4.0, 4.0], [0.0, 0.0, 2.0, 4.0], 0xff0000ff);
    paint(&[record], &[], &mut Target { pixels: &mut pixels, stride: 16, width: 4, height: 4 });
    // The first two columns are inside the clip and the next two are not.
    assert_eq!(&pixels[..8], &[0, 0, 255, 255, 0, 0, 255, 255]);
    assert_eq!(&pixels[8..16], &[0; 8]);
    assert_eq!(&pixels[16..20], &[0, 0, 255, 255]);
}

#[test]
fn distance_and_coverage_agree_with_the_shape() {
    assert!(inuit_soft::distance(5.0, 5.0, [0.0, 0.0, 10.0, 10.0], [0.0; 4]) < -4.0);
    assert_eq!(inuit_soft::coverage(-1.0), 255);
    assert_eq!(inuit_soft::coverage(1.0), 0);
    assert_eq!(inuit_soft::coverage(0.0), 128);
    // A point in the corner of a box with round corners is outside.
    let corner = inuit_soft::distance(0.2, 0.2, [0.0, 0.0, 10.0, 10.0], [3.0; 4]);
    assert!(corner > 0.0, "{corner}");
}

