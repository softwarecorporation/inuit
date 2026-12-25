use inuit_image::{decode_svg, decode_svg_glyph};

#[test]
fn shared_document_keeps_ancestors_and_gradient_but_not_siblings() {
    let svg = br#"<svg>
        <g><defs><linearGradient id='ink'>
            <stop stop-color='red'/><stop offset='1' stop-color='blue'/>
        </linearGradient></defs></g>
        <g transform='translate(100 -700)' fill='url(#ink)'>
            <rect id='glyph1' width='900' height='900' fill='lime'/>
            <g id='glyph12'><rect width='400' height='200'/></g>
        </g>
        <rect width='1000' height='1000'/>
    </svg>"#;
    let (image, left, top) = decode_svg_glyph(svg, 12, 1000, 10.).unwrap();
    assert_eq!((image.width, image.height, left, top), (4, 2, 1, 7));
    assert!(image.pixels[0] > image.pixels[2]);
    assert!(image.pixels[12] < image.pixels[14]);
    let (other, _, _) = decode_svg_glyph(svg, 1, 1000, 10.).unwrap();
    assert_eq!(other.pixels, [0, 255, 0, 255].repeat(81));
    assert!(decode_svg_glyph(svg, 2, 1000, 10.).is_err());
}

#[test]
fn unlabelled_glyph_crops_transparency_and_spans_the_baseline() {
    let svg = br#"<svg width='1' height='1'>
        <rect x='-500' y='-900' width='1500' height='1200' fill='transparent'/>
        <rect x='-100' y='-700' width='600' height='900' fill='blue'/>
    </svg>"#;
    let (image, left, top) = decode_svg_glyph(svg, 9, 1000, 20.).unwrap();
    assert_eq!((image.width, image.height, left, top), (12, 18, -2, 14));
    assert_eq!(image.pixels, [0, 0, 255, 255].repeat(12 * 18));
}

#[test]
fn view_box_maps_to_the_em_viewport_without_clipping() {
    let svg = br#"<svg width='10' height='10' viewBox='2 3 10 10'>
        <rect id='glyph7' x='3' y='-1' width='4' height='6'/>
    </svg>"#;
    let (image, left, top) = decode_svg_glyph(svg, 7, 2048, 20.).unwrap();
    assert_eq!((image.width, image.height, left, top), (8, 12, 2, 8));
    let ordinary = decode_svg(svg, 1., |_| {}).unwrap();
    assert_eq!((ordinary.width, ordinary.height), (10, 10));
    assert_eq!(
        ordinary
            .pixels
            .chunks_exact(4)
            .filter(|p| p[3] != 0)
            .count(),
        8
    );
}

#[test]
fn sliced_glyph_keeps_the_overhang_outside_the_em_square() {
    let svg = br#"<svg viewBox='2 3 8 4' preserveAspectRatio='xMaxYMin slice'>
        <rect x='2' y='3' width='8' height='4'/>
    </svg>"#;
    let (image, left, top) = decode_svg_glyph(svg, 0, 1000, 12.).unwrap();
    assert_eq!((image.width, image.height, left, top), (24, 12, -12, 0));
}

#[test]
fn stroke_below_baseline_has_negative_top() {
    let svg = br#"<svg><path d='M0 3H5' stroke='red' stroke-width='2'/></svg>"#;
    let (image, left, top) = decode_svg_glyph(svg, 0, 10, 10.).unwrap();
    assert_eq!((image.width, image.height, left, top), (5, 2, 0, -2));
    assert_eq!(image.pixels, [255, 0, 0, 255].repeat(10));
}
