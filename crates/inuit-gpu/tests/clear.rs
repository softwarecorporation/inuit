//! A frame whose first record paints the whole target in one plain colour is
//! cleared to that colour, and the record is not drawn. Every other first
//! record is drawn.
//!
//! The clear is the Metal backend's, so the file builds only where Metal is.
#![cfg(target_os = "macos")]

use inuit_gpu::{Renderer, Source};
use inuit_scene::{DrawRecord, op};

/// The pixels of a frame of eight by eight pixels: `record`, then a small black
/// square in the middle.
fn frame(record: DrawRecord) -> Vec<u8> {
    let small = DrawRecord { op: op::RECT, color: 0x000000ff, rect: [3.0, 3.0, 2.0, 2.0], clip: [0.0, 0.0, 8.0, 8.0], detail: [0.0; 4], extra: 0, border: 0.0 };
    let records = [record, small];
    let source = Source { records: &records, masks: &[], pictures: &[], marks: &[] };
    let renderer = Renderer::new().unwrap();
    let picture = renderer.render(&source, 8, 8).unwrap();
    picture.pixels
}

/// An opaque white rectangle over the whole target.
fn white() -> DrawRecord {
    DrawRecord { op: op::RECT, color: 0xffffffff, rect: [0.0, 0.0, 8.0, 8.0], clip: [0.0, 0.0, 8.0, 8.0], detail: [0.0; 4], extra: 0, border: 0.0 }
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    pixels[(y * 8 + x) * 4..][..4].try_into().unwrap()
}

#[test]
fn a_plain_cover_is_the_colour_of_the_clear() {
    if objc2_metal::MTLCreateSystemDefaultDevice().is_none() {
        eprintln!("Skipping: no Metal device");
        return;
    }
    let pixels = frame(white());
    assert_eq!(pixel(&pixels, 0, 0), [255; 4], "the corner is white");
    assert_eq!(pixel(&pixels, 4, 4), [0, 0, 0, 255], "the middle is black");
    // A cover may reach past the target on every side.
    let mut larger = white();
    larger.rect = [-1.0, -1.0, 10.0, 10.0];
    assert_eq!(pixel(&frame(larger), 0, 0), [255; 4]);
}

#[test]
fn no_other_first_record_is_left_to_the_clear() {
    if objc2_metal::MTLCreateSystemDefaultDevice().is_none() {
        eprintln!("Skipping: no Metal device");
        return;
    }
    // Square corners, no border, a colour that is not translucent, and the
    // whole target inside its clip: a record that lacks any of these is drawn.
    let mut rounded = white();
    rounded.detail = [2.0; 4];
    let corner = pixel(&frame(rounded), 0, 0);
    assert!(corner[3] > 0 && corner[3] < 255, "a rounded corner is antialiased: {corner:?}");

    let mut translucent = white();
    translucent.color = 0xffffff80;
    // A pixel inside the target. Drawn, a colour of alpha 128 leaves an alpha
    // of 64 there; cleared to that colour, it would leave 128.
    assert_eq!(pixel(&frame(translucent), 1, 1)[3], 64, "a translucent cover is drawn");

    let mut bordered = white();
    bordered.border = 1.0;
    bordered.extra = 0xff0000ff;
    assert_ne!(pixel(&frame(bordered), 0, 0), [255; 4], "a border is drawn");

    let mut clipped = white();
    clipped.clip = [0.0, 0.0, 4.0, 8.0];
    assert_eq!(pixel(&frame(clipped), 7, 0), [0, 0, 0, 0], "a clip confines the record");

    let mut short = white();
    short.rect = [0.0, 0.0, 6.0, 8.0];
    assert_eq!(pixel(&frame(short), 7, 0), [0, 0, 0, 0], "a record that falls short of the target is drawn");
}
