//! The two file formats, read from small files kept beside this test.

use inuit_image::{decode, ImageError};

#[test]
fn a_png_file_is_read() {
    let image = decode(include_bytes!("fixtures/dots.png")).unwrap();
    assert_eq!((image.width, image.height), (4, 2));
    assert_eq!(&image.pixels[..4], &[255, 40, 0, 255]);
    assert_eq!(&image.pixels[3 * 4..3 * 4 + 4], &[0, 40, 255, 255]);
}

#[test]
fn only_the_named_truecolour_png_pixel_is_transparent() {
    let image = decode(include_bytes!("fixtures/transparent.png")).unwrap();
    assert_eq!((image.width, image.height), (2, 1));
    assert_eq!(&image.pixels[..4], &[255, 0, 0, 0]);
    assert_eq!(&image.pixels[4..], &[0, 40, 255, 255]);
}

#[test]
fn a_jpeg_file_is_read() {
    let image = decode(include_bytes!("fixtures/dots.jpg")).unwrap();
    assert_eq!((image.width, image.height), (4, 2));
    // JPEG changes the colours a little, so the left pixel is only checked to
    // be red and orange, and the right one to be blue.
    let left = &image.pixels[..4];
    let right = &image.pixels[3 * 4..3 * 4 + 4];
    assert!(left[0] > 200 && left[2] < 60, "{left:?}");
    assert!(right[2] > 200 && right[0] < 60, "{right:?}");
}

#[test]
fn bytes_that_are_not_a_picture_are_refused() {
    assert_eq!(decode(b"GIF89a"), Err(ImageError::UnknownFormat));
}
