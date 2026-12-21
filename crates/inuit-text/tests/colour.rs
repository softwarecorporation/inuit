#![cfg(all(feature = "atlas", target_os = "macos"))]

use inuit_core::{scratch::Scratch, tree::Family};
use inuit_text::{Atlas, Face, MaskSource, layout_with_fallbacks};

#[test]
fn a_wave_uses_a_picture_even_when_it_exceeds_a_mask_page() {
    let geist = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let emoji = std::fs::read("/System/Library/Fonts/Apple Color Emoji.ttc").unwrap();
    let face = Face::new(geist, 0, 400).unwrap();
    let mut atlas = Atlas::new(geist, 0, 16);
    atlas.add_fallback(&emoji, 0).unwrap();
    let mut bytes = [0; 16384];
    let scratch = &mut Scratch::new(&mut bytes);
    let line = layout_with_fallbacks(&face, atlas.fallback_faces(400), "A🌊B", 29., 200., scratch).unwrap();
    let [a, wave, b] = line.glyphs else { panic!("expected three glyphs") };
    assert_eq!((a.fallback, wave.fallback, b.fallback), (0, 1, 0));
    assert!((b.x - wave.x - 29.).abs() < 0.01);
    let mask = atlas.placed_mask(wave, 29., 400, Family::Sans, scratch).unwrap();
    assert_eq!((mask.left, mask.top, mask.width, mask.height), (0, 29, 29, 29));
    assert_eq!(mask, atlas.placed_mask(wave, 29., 400, Family::Sans, scratch).unwrap());
    assert!(atlas.pages().is_empty());
    let picture = atlas.picture(mask.page).unwrap();
    assert_eq!((picture.width, picture.height), (32, 32));
    assert!(picture.pixels.chunks_exact(4).any(|p| p[3] == 255 && p[2] > p[0].saturating_add(80)));
}
