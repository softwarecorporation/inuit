#[test]
fn missing_glyph_does_not_draw_unrelated_artwork() {
    let svg = br#"<svg><defs><g id="glyph1"><rect width="2" height="2"/></g></defs>
        <rect width="1" height="1" fill="red"/></svg>"#;
    assert!(inuit_image::decode_svg_glyph(svg, 2, 10, 10.).is_err());
}
