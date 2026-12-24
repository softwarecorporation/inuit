//! The painter on a whole screen.

use inuit_core::scratch::Scratch;
use inuit_core::{read_view_ir, Screen};
use inuit_layout::{layout, Layout};
use inuit_scene::{build, op, DrawRecord};
use inuit_soft::{paint, Target};
use inuit_text::atlas::Atlas;
use inuit_text::{MaskPage, SingleFace};

fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

fn leak_bytes(bytes: Vec<u8>) -> &'static mut [u8] {
    Box::leak(bytes.into_boxed_slice())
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
    let mut no_pictures = NoPictures;
    let count = build(&screen, &layout, &mut atlas, &mut no_pictures, scratch, &mut records).unwrap();
    let pages: Vec<MaskPage> = atlas.pages().iter().map(|page| MaskPage { width: page.width, height: page.height, pixels: &page.data }).collect();
    let mut pixels = vec![9u8; 64 * 24 * 4];
    paint(&records[..count], &pages, &[], &mut Target { pixels: &mut pixels, stride: 64 * 4, width: 64, height: 24 });
    (screen, layout, count, pixels)
}

use inuit_text::Face as Font;

struct NoPictures;

impl inuit_scene::ImageSource for NoPictures {
    fn image(&mut self, _name: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

/// A picture of two pixels: red and blue.
fn two_pixels() -> inuit_text::RgbaPage<'static> {
    static PIXELS: [u8; 8] = [255, 0, 0, 255, 0, 0, 255, 255];
    inuit_text::RgbaPage { width: 2, height: 1, pixels: &PIXELS }
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * 64 + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

#[test]
fn the_keycap_is_drawn_in_both_states() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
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
    paint(&[record], &[], &[], &mut Target { pixels: &mut pixels, stride: 16, width: 4, height: 4 });
    // The first two columns are inside the clip and the next two are not.
    assert_eq!(&pixels[..8], &[0, 0, 255, 255, 0, 0, 255, 255]);
    assert_eq!(&pixels[8..16], &[0; 8]);
    assert_eq!(&pixels[16..20], &[0, 0, 255, 255]);
}

#[test]
fn overlapping_translucent_children_share_a_binary_rounded_clip() {
    let screen = [0., 0., 8., 8.];
    let child = DrawRecord { op: op::RECT | (1 << 8), ..DrawRecord::fill(screen, screen, 0xff00_0080) };
    let records = [child, DrawRecord { color: 0x0000_ff80, ..child }, DrawRecord::rounded_clip(screen, [4.; 4], 0)];
    let mut pixels = [0; 8 * 8 * 4];
    paint(&records, &[], &[], &mut Target { pixels: &mut pixels, stride: 32, width: 8, height: 8 });
    // Both pixels straddle the circle. Only the second centre is inside.
    assert_eq!(&pixels[4..8], &[0; 4]);
    assert_eq!(&pixels[8..12], &[128, 0, 64, 255]);
}

#[test]
fn rounded_rows_match_each_pixel_of_the_parent_chain() {
    let screen = [0., 0., 128., 64.];
    let clip = [0.5, 1.75, 126., 61.75];
    let child = DrawRecord { op: op::RECT | (2 << 8), ..DrawRecord::fill(screen, clip, 0xff00_0080) };
    for (outer, inner) in [
        (screen, [1.25, -2.5, 117.5, 64.25]),
        ([0., 0., 64., 64.], [64., 0., 64., 64.]),
        ([0.5, 0.5, 100., 60.], [4.5, 3.5, 80., 50.]),
        (screen, [80.5, 12.5, 1., 1.]),
        (screen, [23., 5., 0., 15.]),
    ] {
        let records = [child, DrawRecord::rounded_clip(outer, [32., 0., 5., 91.], 0),
            DrawRecord::rounded_clip(inner, [5., 20.25, 0., 2.], 1)];
        let mut pixels = vec![0; 128 * 64 * 4];
        assert_eq!(inuit_soft::scratch_bytes(&records), 0);
        paint(&records, &[], &[], &mut Target { pixels: &mut pixels, stride: 512, width: 128, height: 64 });
        for (i, pixel) in pixels.chunks_exact(4).enumerate() {
            let (x, y) = ((i % 128) as f32 + 0.5, (i / 128) as f32 + 0.5);
            let hit = x < 126.5 && y >= 1.75 && y < 63.5 && inuit_scene::inside_clips(&records[1..], 2, x, y);
            assert_eq!(pixel, if hit { [0, 0, 128, 255] } else { [0; 4] }, "{outer:?} {inner:?} ({x}, {y})");
        }
    }
}

#[test]
fn disjoint_parent_and_child_clips_leave_no_opaque_span() {
    let screen = [0., 0., 16., 8.];
    let background = DrawRecord::fill(screen, screen, 0x0000_00ff);
    let records = [
        background,
        DrawRecord { op: op::RECT | (2 << 8), color: 0xffff_ffff, ..background },
        DrawRecord::rounded_clip([0., 0., 8., 8.], [3.; 4], 0),
        DrawRecord::rounded_clip([8., 0., 8., 8.], [3.; 4], 1),
    ];
    let mut pixels = [0; 16 * 8 * 4];
    paint(&records, &[], &[], &mut Target { pixels: &mut pixels, stride: 64, width: 16, height: 8 });
    assert!(pixels.chunks_exact(4).all(|pixel| pixel == [0, 0, 0, 255]));
}

#[test]
fn a_mask_row_skips_padding_and_keeps_the_available_prefix() {
    struct Pages;
    impl inuit_soft::PageSource for Pages {
        fn mask(&self, _: u32) -> Option<MaskPage<'_>> {
            Some(MaskPage { width: 2, height: 2, pixels: &[255, 0, 255, 128] })
        }
        fn mask_stride(&self, _: u32) -> Option<usize> { Some(3) }
        fn picture(&self, _: u32) -> Option<inuit_text::RgbaPage<'_>> { None }
    }
    let glyph = DrawRecord {
        op: op::BLIT, detail: [-1., 0., 4., 2.],
        ..DrawRecord::fill([0., 0., 4., 2.], [0., 0., 4., 2.], 0xffff_ffff)
    };
    let mut pixels = [0; 32];
    inuit_soft::paint_from(&[glyph], &Pages, &mut Target { pixels: &mut pixels, stride: 16, width: 4, height: 2 });
    assert_eq!(pixels.as_chunks::<4>().0, &[
        [0; 4], [255; 4], [0; 4], [0; 4],
        [0; 4], [128, 128, 128, 255], [0; 4], [0; 4],
    ]);
}

#[test]
fn translucent_ink_is_put_over_a_pixel_once() {
    // The ink of a placeholder has half the transparency of its colour. A mask
    // that covers a pixel whole gives half of the ink, and a mask that covers
    // it half gives a quarter, as the shader of Metal does.
    let page = MaskPage { width: 3, height: 1, pixels: &[255, 128, 255] };
    let glyph = DrawRecord {
        op: op::BLIT,
        color: 0xffff_ff80,
        rect: [0.0, 0.0, 3.0, 1.0],
        // The clip ends between the second and the third pixel.
        clip: [0.5, 0.0, 2.0, 1.0],
        detail: [0.0, 0.0, 3.0, 1.0],
        extra: 0,
        border: 0.0,
    };
    let mut pixels = [0; 12];
    paint(&[glyph], &[page], &[], &mut Target { pixels: &mut pixels, stride: 12, width: 3, height: 1 });
    assert_eq!(&pixels[..8], &[128, 128, 128, 255, 64, 64, 64, 255]);
    assert_eq!(&pixels[8..], &[0; 4], "the third pixel is outside the clip");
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


fn draw(record: DrawRecord, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = vec![0u8; width * height * 4];
    let images = [two_pixels()];
    paint(&[record], &[], &images, &mut Target { pixels: &mut pixels, stride: width * 4, width: width as u32, height: height as u32 });
    pixels
}

fn at(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    let start = (y * width + x) * 4;
    [pixels[start], pixels[start + 1], pixels[start + 2], pixels[start + 3]]
}

fn image_record(fit: inuit_core::tree::Fit, rect: [f32; 4]) -> DrawRecord {
    let (width, height) = (rect[2], rect[3]);
    let (across, down) = (width / 2.0, height);
    let (into, from) = match fit {
        inuit_core::tree::Fit::Fill => (rect, [0.0, 0.0, 2.0, 1.0]),
        inuit_core::tree::Fit::Cover => {
            let by = across.max(down);
            (rect, [(2.0 - width / by) / 2.0, (1.0 - height / by) / 2.0, width / by, height / by])
        }
        inuit_core::tree::Fit::Contain => {
            let by = across.min(down);
            ([rect[0] + (width - 2.0 * by) / 2.0, rect[1] + (height - by) / 2.0, 2.0 * by, by], [0.0, 0.0, 2.0, 1.0])
        }
    };
    DrawRecord { op: inuit_scene::op::IMAGE, color: 0, rect: into, clip: [0.0, 0.0, 4096.0, 4096.0], detail: from, extra: 0, border: 0.0 }
}

#[test]
fn a_picture_is_stretched_to_fill_its_box() {
    let pixels = draw(image_record(inuit_core::tree::Fit::Fill, [0.0, 0.0, 4.0, 2.0]), 4, 2);
    // A pixel in memory is blue, green, red, unused.
    assert_eq!(at(&pixels, 4, 0, 1), [0, 0, 255, 255], "the red pixel fills the left half");
    assert_eq!(at(&pixels, 4, 1, 1), [0, 0, 255, 255], "the red pixel fills the left half");
    assert_eq!(at(&pixels, 4, 3, 1), [255, 0, 0, 255], "the blue pixel fills the right half");
}

#[test]
fn a_picture_fits_inside_its_box_and_is_centred() {
    let pixels = draw(image_record(inuit_core::tree::Fit::Contain, [0.0, 0.0, 4.0, 4.0]), 4, 4);
    assert_eq!(at(&pixels, 4, 0, 0), [0, 0, 0, 0], "the top row is left as it was");
    assert_eq!(at(&pixels, 4, 0, 2), [0, 0, 255, 255], "the picture sits in the middle");
    assert_eq!(at(&pixels, 4, 3, 2), [255, 0, 0, 255]);
    assert_eq!(at(&pixels, 4, 0, 3), [0, 0, 0, 0], "the bottom row is left as it was");
}

#[test]
fn a_picture_covers_a_tall_box_and_keeps_its_middle() {
    let pixels = draw(image_record(inuit_core::tree::Fit::Cover, [0.0, 0.0, 1.0, 4.0]), 1, 4);
    for row in 0..4 {
        assert_eq!(at(&pixels, 1, 0, row), [255, 0, 0, 255], "only the middle of the picture shows, row {row}");
    }
}

#[test]
fn downscaling_keeps_source_centres_across_clips_and_column_blocks() {
    let mut record = image_record(inuit_core::tree::Fit::Fill, [3., 1., 271., 10.]);
    record.detail = [1.25, 2., 765.5, 30.];
    let source: Vec<u8> = (0..32).flat_map(|y| {
        (0..768).flat_map(move |x| [x as u8, (x >> 8) as u8, y, 255])
    }).collect();
    let image = inuit_text::RgbaPage { width: 768, height: 32, pixels: &source };
    let parents = [
        DrawRecord::rounded_clip([4., 1., 260., 10.], [5., 2., 4., 0.], 0),
        DrawRecord::rounded_clip([65.25, 1., 139., 9.5], [2., 5., 0., 3.], 1),
    ];
    for (left, right, depth) in [(3, 274, 0), (16, 261, 0), (3, 274, 1), (3, 274, 2)] {
        record.op = op::IMAGE | (depth << 8);
        record.clip = [left as f32, 1., (right - left) as f32, 10.];
        let mut pixels = vec![9; 280 * 12 * 4];
        paint(&[record, parents[0], parents[1]], &[], &[image], &mut Target { pixels: &mut pixels, stride: 280 * 4, width: 276, height: 12 });
        for y in 0..12 {
            for x in 0..280 {
                let visible = inuit_scene::inside_clips(&parents, depth, x as f32 + 0.5, y as f32 + 0.5);
                let expected = if visible && (left..right).contains(&x) && (1..11).contains(&y) {
                    let column = (1.25 + (x as f32 - 2.5) / 271. * 765.5) as u16;
                    [3 * y as u8, (column >> 8) as u8, column as u8, 255]
                } else { [9; 4] };
                assert_eq!(at(&pixels, 280, x, y), expected, "at {x},{y} with clip {left}..{right}, depth {depth}");
            }
        }
    }
}

#[test]
fn a_picture_with_round_corners_leaves_its_corners_as_they_were() {
    let mut record = image_record(inuit_core::tree::Fit::Fill, [0.0, 0.0, 8.0, 8.0]);
    record.border = 4.0;
    let mut pixels = vec![9u8; 8 * 8 * 4];
    let images = [two_pixels()];
    paint(&[record], &[], &images, &mut Target { pixels: &mut pixels, stride: 8 * 4, width: 8, height: 8 });
    assert_eq!(at(&pixels, 8, 0, 0), [9, 9, 9, 9], "the corner is outside the round picture");
    assert_eq!(at(&pixels, 8, 4, 4)[..3], [255, 0, 0], "the middle is drawn");
}
