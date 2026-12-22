//! The blending of `inuit_paint` in whole bytes, as `docs/design/abi.md`
//! states it: the effective alpha of a pixel is rounded down and each channel
//! of the pixel is rounded to the nearest byte.

use inuit_scene::{op, DrawRecord};
use inuit_soft::{coverage, distance, paint, Target};

/// A red fill with an alpha of 204 whose right edge leaves pixel 2 of each
/// row covered by seven bytes.
fn fill() -> DrawRecord {
    // The centre of pixel 2 is at 2.5. The edge lies so far inside the pixel
    // that its coverage is seven bytes.
    let edge = 2.5 - (0.5 - 7.0 / 255.0);
    DrawRecord {
        op: op::RECT,
        color: 0xff00_00cc,
        rect: [-10.0, 0.0, edge + 10.0, 4.0],
        clip: [-20.0, 0.0, 40.0, 4.0],
        detail: [0.0; 4],
        extra: 0,
        border: 0.0,
    }
}

#[test]
fn the_alpha_of_a_pixel_is_rounded_down_and_its_colour_to_the_nearest_byte() {
    let record = fill();
    assert_eq!(coverage(distance(2.5, 0.5, record.rect, record.detail)), 7);
    // Seven bytes of coverage and an alpha of 204 give an effective alpha of
    // 5, not 6. The bytes of a pixel are blue, green, red and alpha.
    for (under, expected) in [(0u8, [0, 0, 5, 255]), (100, [98, 98, 103, 255])] {
        let mut pixels = vec![0u8; 4 * 4 * 4];
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[..3].copy_from_slice(&[under; 3]);
        }
        paint(
            &[record],
            &[],
            &[],
            &mut Target { pixels: &mut pixels, stride: 16, width: 4, height: 4 },
        );
        assert_eq!(&pixels[4 * 4 + 2 * 4..4 * 4 + 3 * 4], &expected, "over {under}");
    }
}
