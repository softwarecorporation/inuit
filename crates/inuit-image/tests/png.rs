//! The two original landscape PNGs cycle through all five row filters.
//! References are the straight RGBA rows returned by libpng 1.6.58's
//! png_read_png with PNG_TRANSFORM_STRIP_16 (keep each sample's high byte).

fn compare(png: &[u8], reference: &[u8; 96 * 96 * 4]) {
    let image = inuit_image::decode(png).unwrap();
    assert_eq!((image.width, image.height), (96, 96));
    assert_eq!(image.pixels.len(), reference.len());
    for (i, (actual, expected)) in image
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(reference.as_chunks::<4>().0)
        .enumerate()
    {
        assert_eq!(actual, expected, "pixel ({}, {})", i % 96, i / 96);
    }
}

#[test]
fn adam7_matches_libpng() {
    compare(
        include_bytes!("../../../examples/pictures/adam7.png"),
        include_bytes!("fixtures/adam7.rgba"),
    );
}

#[test]
fn sixteen_bit_rgba_matches_libpng() {
    compare(
        include_bytes!("../../../examples/pictures/sixteen.png"),
        include_bytes!("fixtures/sixteen.rgba"),
    );
}
