//! The painter of rectangles beside its plain formula, at every pixel.
//!
//! The painter fills the rows between the rounded corners of a rectangle in
//! whole spans and decides most pixels beside an edge without a square root.
//! The plain formula computes the distance and the coverage of every pixel of
//! the target. Both must give the same picture for any rectangle.

use inuit_core::color::alpha;
use inuit_scene::{op, DrawRecord};
use inuit_soft::{coverage, distance, paint, Target};

/// Puts a colour over a pixel, as the painter does. `strength` is 0 to 255.
fn over(target: &mut Target<'_>, px: usize, py: usize, color: u32, strength: u32) {
    let strength = u32::from(alpha(color)) * strength / 255;
    if strength == 0 {
        return;
    }
    let at = py * target.stride + px * 4;
    let pixel = &mut target.pixels[at..at + 4];
    let keep = 255 - strength;
    let rgb = color & 0xffff_ff00;
    for (channel, shift) in [(2usize, 24u32), (1, 16), (0, 8)] {
        let source = ((rgb >> shift) & 0xff) * strength;
        let under = u32::from(pixel[channel]) * keep;
        pixel[channel] = ((source + under + 127) / 255) as u8;
    }
    pixel[3] = 255;
}

/// Draws a rectangle by the plain formula at every pixel: the distance of the
/// centre of the pixel from the edge, and the coverage that gives.
fn plain(record: &DrawRecord, target: &mut Target<'_>) {
    assert_eq!(record.op, op::RECT);
    let [x, y, w, h] = record.clip;
    for py in 0..target.height {
        for px in 0..target.width {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            if !(cx >= x && cx < x + w && cy >= y && cy < y + h) {
                continue;
            }
            let d = distance(cx, cy, record.rect, record.detail);
            let fill = coverage(d);
            if fill == 0 {
                continue;
            }
            let ring = if record.border > 0.0 { fill - coverage(d + record.border) } else { 0 };
            if ring < fill {
                over(target, px as usize, py as usize, record.color, fill - ring);
            }
            if ring > 0 {
                over(target, px as usize, py as usize, record.extra, ring);
            }
        }
    }
}

/// A sequence of numbers that always gives the same ones.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }

    fn unit(&mut self) -> f32 {
        self.next() as f32 / 4294967296.0
    }
}

/// A rectangle as a screen draws them: at a fractional place, with a radius
/// for each corner that may be wider than the rectangle allows, with or
/// without a border, with a fill that may be translucent, and cut by a clip.
fn shaped(chance: &mut Chance) -> DrawRecord {
    let (w, h) = (1.0 + chance.unit() * 70.0, 1.0 + chance.unit() * 50.0);
    let mut record = DrawRecord::fill([chance.unit() * 60.0, chance.unit() * 60.0, w, h], [0.0, 0.0, 128.0, 96.0], 0x3366ccff);
    for corner in &mut record.detail {
        *corner = chance.unit() * w.min(h) * 0.75;
    }
    record.border = if chance.next() % 3 == 0 { 0.0 } else { chance.unit() * 4.0 };
    record.extra = 0xcc3333ff;
    if chance.next() % 4 == 0 {
        record.color = 0x3366cc80;
    }
    if chance.next() % 3 == 0 {
        record.clip = [chance.unit() * 30.0, chance.unit() * 30.0, 40.0 + chance.unit() * 80.0, 30.0 + chance.unit() * 60.0];
    }
    record
}

/// Pixels that differ from one another, so that a wrong blend shows.
fn canvas() -> Vec<u8> {
    (0..128 * 96)
        .map(|at| {
            let (x, y) = ((at % 128) as u8, (at / 128) as u8);
            [x.wrapping_mul(7), y.wrapping_mul(13), x.wrapping_add(y.wrapping_mul(3)), 255]
        })
        .flatten()
        .collect()
}

#[test]
fn rectangles_draw_the_same_pixels_as_their_plain_formula() {
    let mut chance = Chance(0x5eed);
    let records: Vec<DrawRecord> = (0..600).map(|_| shaped(&mut Chance(chance.next() as u64 | 1))).collect();
    let (mut quick, mut plain_pixels) = (canvas(), canvas());
    paint(&records, &[], &[], &mut Target { pixels: &mut quick, stride: 128 * 4, width: 128, height: 96 });
    for record in &records {
        plain(record, &mut Target { pixels: &mut plain_pixels, stride: 128 * 4, width: 128, height: 96 });
    }
    let differing = quick.iter().zip(plain_pixels.iter()).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 0, "a pixel differs between the painter and its plain formula");
    assert!(quick != canvas(), "the rectangles drew something");
}

#[test]
fn fractional_rows_blend_each_pixel_and_keep_the_radius_of_each_half() {
    // At this height the two radii round to different coverage on row 1.
    for radii in [[3.4; 4], [0.0, 3.4, 0.0, 3.4]] {
        for color in [0x3366_ccff, 0x3366_cc80] {
            let mut rect = DrawRecord::fill([1.25, 1.092157, 120.5, 40.0], [8.25, 0.0, 97.5, 60.0], color);
            rect.detail = radii;
            let (mut actual, mut expected) = (canvas(), canvas());
            paint(&[rect], &[], &[], &mut Target { pixels: &mut actual, stride: 512, width: 128, height: 96 });
            plain(&rect, &mut Target { pixels: &mut expected, stride: 512, width: 128, height: 96 });
            assert!(actual == expected, "radii {radii:?}, colour {color:x}");
        }
    }
}

#[test]
fn diagonal_gradient_projects_local_pixel_centres_and_mixes_before_blending() {
    let rect = [2.0, 1.0, 5.0, 5.0];
    let draw = DrawRecord { op: op::EFFECT, ..DrawRecord::fill(rect, rect, 1) };
    let unused = DrawRecord::linear_gradient([0.0; 4], 0, 0);
    let gradient = DrawRecord::linear_gradient([1.5, 1.5, 3.5, 3.5], 0xffff_00ff, 0x00ff_ff00);
    let mut pixels = [0; 7 * 6 * 4];
    paint(&[draw, unused, gradient], &[], &[], &mut Target { pixels: &mut pixels, stride: 28, width: 7, height: 6 });
    let pixel = |x: usize, y: usize| pixels.as_chunks::<4>().0[y * 7 + x];
    assert_eq!(pixel(2, 1), [0, 255, 255, 255]);
    // At t = 1/2 straight RGBA is (128, 255, 128, 128), then blended over black.
    assert_eq!(pixel(4, 3), [64, 128, 64, 255]);
    assert_eq!(pixel(3, 4), pixel(4, 3));
    assert_eq!(pixel(6, 5), [0; 4]);
}

#[test]
fn unknown_effect_preserves_the_target_even_before_a_repaint_clear() {
    let rect = [0., 0., 1., 1.];
    let mut slot = DrawRecord::shadow([0.; 2], 0., 0);
    slot.color = 731;
    let records = [DrawRecord::fill(rect, rect, 0xffffffff), slot];
    let mut pixels = [37; 4];
    let mut target = Target { pixels: &mut pixels, stride: 4, width: 1, height: 1 };
    paint(&records, &[], &[], &mut target);
    assert_eq!(target.pixels, &[37; 4]);
    assert_eq!(inuit_soft::repaint(None, &records, &([].as_slice(), [].as_slice()), &mut target), 0);
    assert_eq!(pixels, [37; 4]);
}

#[test]
fn radial_gradient_measures_local_distance_and_clamps_beyond_the_radius() {
    let rect = [2.0, 1.0, 14.0, 8.0];
    let draw = DrawRecord { op: op::EFFECT, ..DrawRecord::fill(rect, rect, 0) };
    let gradient = DrawRecord::radial_gradient([1.5, 2.5], 10.0, 0xff00_00ff, 0x0000_ffff);
    let mut pixels = [0; 16 * 9 * 4];
    paint(&[draw, gradient], &[], &[], &mut Target { pixels: &mut pixels, stride: 64, width: 16, height: 9 });
    let pixel = |x: usize, y: usize| pixels.as_chunks::<4>().0[y * 16 + x];
    assert_eq!(pixel(3, 3), [0, 0, 255, 255]);
    assert_eq!(pixel(6, 7), [128, 0, 128, 255]); // 3-4-5 triangle
    assert_eq!(pixel(8, 3), pixel(6, 7));
    assert_eq!(pixel(15, 3), [255, 0, 0, 255]);
}

#[test]
fn radial_gradient_rounds_translucent_alpha_below_half() {
    let rect = [4., 3.5, 39.5, 39.5];
    let draw = DrawRecord { op: op::EFFECT, detail: [8.25; 4], ..DrawRecord::fill(rect, rect, 0) };
    let gradient = DrawRecord::radial_gradient([19.75; 2], 19.75, 0xff40_8001, 0xffd0_301f);
    let mut pixels = [0; 48 * 48 * 4];
    paint(&[draw, gradient], &[], &[], &mut Target { pixels: &mut pixels, stride: 192, width: 48, height: 48 });
    // Red over black reads out alpha: 1 + 30 * hypot(8.75, 5.25) / 19.75 = 16.4999987…
    assert_eq!(pixels.as_chunks::<4>().0[28 * 48 + 32], [5, 9, 16, 255]);
}

#[test]
fn zero_length_gradient_uses_first_colour_with_rectangle_coverage_and_border() {
    let mut rect = DrawRecord::fill([1.25, 2.5, 32.0, 16.0], [0.0, 0.0, 30.25, 24.0], 0x3366_cc80);
    rect.detail = [4.0, 2.0, 0.0, 6.0];
    rect.border = 1.25;
    rect.extra = 0xff00_00ff;
    let draw = DrawRecord { op: op::EFFECT, color: 0, ..rect };
    let mut expected = canvas();
    plain(&rect, &mut Target { pixels: &mut expected, stride: 512, width: 128, height: 96 });
    for gradient in [
        DrawRecord::linear_gradient([2.0; 4], rect.color, 0xffff_ffff),
        DrawRecord::radial_gradient([2.0; 2], 0.0, rect.color, 0xffff_ffff),
    ] {
        let mut actual = canvas();
        paint(&[draw, gradient], &[], &[], &mut Target { pixels: &mut actual, stride: 512, width: 128, height: 96 });
        assert!(actual == expected);
    }
}

#[test]
fn shadow_smooths_the_inset_rounded_edge_without_reapplying_the_offset() {
    let rect = [1.5, 1.5, 14.0, 14.0];
    let draw = DrawRecord { op: op::EFFECT, detail: [5.0, 0.0, 0.0, 0.0],
        ..DrawRecord::fill(rect, [0.0, 0.0, 12.0, 16.0], 0) };
    let shadow = DrawRecord::shadow([3.0, -1.0], 2.0, 0x00ff_00ff);
    let mut pixels = [0; 16 * 16 * 4];
    paint(&[draw, shadow], &[], &[], &mut Target { pixels: &mut pixels, stride: 64, width: 16, height: 16 });
    let green = |x: usize, y: usize| pixels.as_chunks::<4>().0[y * 16 + x][1];
    // At distances +2 through -2, t advances by quarters.
    assert_eq!([1, 2, 3, 4, 5].map(|x| green(x, 8)), [0, 40, 128, 215, 255]);
    assert_eq!(green(5, 4), 128); // Five pixels from the corner centre (8.5, 8.5).
    assert_eq!(green(12, 8), 0); // Clipped.
}

#[test]
fn zero_blur_shadow_blends_like_a_borderless_rounded_rectangle() {
    let mut rect = DrawRecord::fill([1.25, 2.5, 32.0, 16.0], [0.0, 0.0, 40.0, 24.0], 0x3366_cc80);
    rect.detail = [4.0, 2.0, 0.0, 6.0];
    let draw = DrawRecord { op: op::EFFECT, color: 0, border: 2.0, extra: 0xff00_00ff, ..rect };
    let shadow = DrawRecord::shadow([0.0; 2], 0.0, rect.color);
    let (mut actual, mut expected) = (canvas(), canvas());
    paint(&[draw, shadow], &[], &[], &mut Target { pixels: &mut actual, stride: 512, width: 128, height: 96 });
    plain(&rect, &mut Target { pixels: &mut expected, stride: 512, width: 128, height: 96 });
    assert!(actual == expected);
}
