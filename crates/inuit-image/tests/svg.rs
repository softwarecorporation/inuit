use inuit_image::{ImageError, decode, decode_at_scale, decode_svg};

const NOON: &[u8] = include_bytes!("../../../examples/pictures/noon.svg");

#[test]
fn inline_property_names_fold_letters_but_not_carriage_returns() {
    for (separator, expected) in [("&#13;", [255, 0, 0, 255]), ("&#xD;", [255, 0, 0, 255]), ("-", [0; 4])] {
        let svg = format!("<svg width='1' height='1'><rect width='1' height='1' style='fill:red;fill{separator}opacity:0'/></svg>");
        assert_eq!(decode(svg.as_bytes()).unwrap().pixels, expected, "{separator}");
    }
}

#[test]
fn landscape_matches_librsvg_at_two_scales() {
    // rsvg-convert 2.62.3 -z {1,2} noon.svg. Compare on transparent black:
    // unassociated RGB alone is meaningless along barely covered edges.
    for (scale, reference) in [
        (
            1.,
            &include_bytes!("../../../examples/pictures/noon-1.png")[..],
        ),
        (
            2.,
            &include_bytes!("../../../examples/pictures/noon-2.png")[..],
        ),
    ] {
        let actual = decode_at_scale(NOON, scale, |name| panic!("{name}")).unwrap();
        let expected = decode(reference).unwrap();
        assert_eq!(
            (actual.width, actual.height),
            (expected.width, expected.height)
        );
        assert_eq!(actual.pixels.len(), expected.pixels.len());
        let mut peak = 0;
        let mut total = 0;
        let mut exact = 0;
        for (a, b) in actual
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.pixels.as_chunks::<4>().0)
        {
            exact += usize::from(a == b);
            let channel = |p: &[u8], i| {
                if i == 3 {
                    p[3] as u32
                } else {
                    (p[i] as u32 * p[3] as u32 + 127) / 255
                }
            };
            for i in 0..4 {
                let difference = channel(a, i).abs_diff(channel(b, i));
                peak = peak.max(difference);
                total += difference;
            }
        }
        let mean = total as f64 / actual.pixels.len() as f64;
        println!("{scale}x: {exact} exact pixels, peak {peak}, mean {mean}");
        assert!(peak <= 24 && mean < 0.25);
    }
}

#[test]
fn opacity_applies_after_overlapping_children_and_after_stroking() {
    let image = decode(
        br#"<svg width='6' height='4'><g opacity='.5' fill='red'>
        <rect width='4' height='4'/><rect x='2' width='4' height='4'/></g></svg>"#,
    )
    .unwrap();
    assert_eq!(image.pixels, [255, 0, 0, 128].repeat(24));
    let image = decode(
        br#"<svg width='4' height='4'><rect x='1' y='1' width='2' height='2'
        opacity='50%' stroke='blue' stroke-width='2' fill='red'/></svg>"#,
    )
    .unwrap();
    assert_eq!(image.pixels, [0, 0, 255, 128].repeat(16));

    let image = decode(
        br#"<svg width='3' height='1' opacity='.4'>
        <g opacity='.5' fill='red'><rect width='2' height='1'/>
        <rect x='2' width='1' height='1' fill-opacity='.003'/></g>
        <g opacity='.5' fill='blue'><rect width='1' height='1'/></g></svg>"#,
    )
    .unwrap();
    assert_eq!(image.pixels, [85, 0, 170, 77, 255, 0, 0, 51, 0, 0, 0, 0]);
}

#[test]
fn viewbox_centres_both_winding_rules() {
    for (rule, alpha) in [("evenodd", 0), ("nonzero", 255)] {
        let s = format!(
            "<svg width='8px' height='4' viewBox='1 1 4 4'><path fill-rule='{rule}' d='M1 1h4v4h-4zM2 2h2v2h-2z'/></svg>"
        );
        let image = decode(s.as_bytes()).unwrap();
        let row: Vec<_> = image.pixels[32..64]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect();
        assert_eq!(row, [0, 0, 255, alpha, alpha, 255, 0, 0]);
    }
}

#[test]
fn viewbox_aligns_spare_space_and_crops_the_requested_edge() {
    for (fit, columns, rows) in [
        ("xMinYMax", 0..2, 0..2),
        ("xMaxYMin meet", 4..6, 0..2),
        ("xMidYMin slice", 0..4, 0..4),
        ("xMidYMid slice", 0..4, 0..2),
        ("xMidYMax slice", 0..4, 0..0),
        (" none ", 0..4, 0..2),
        ("invalid slice", 2..4, 0..2),
    ] {
        let svg = format!(
            "<svg width='8' height='4' viewBox='2 3 4 4' preserveAspectRatio='{fit}'>\
            <rect x='2' y='3' width='2' height='2'/></svg>"
        );
        let image = decode(svg.as_bytes()).unwrap();
        for (i, pixel) in image.pixels.chunks_exact(4).enumerate() {
            let covered = columns.contains(&(i % 8)) && rows.contains(&(i / 8));
            assert_eq!(pixel[3], if covered { 255 } else { 0 }, "{fit} pixel {i}");
        }
    }
}

#[test]
fn hidden_groups_allow_visible_children_but_display_none_suppresses_the_subtree() {
    let svg = br#"<svg width='4' height='1' visibility='hidden'>
        <g fill='red'><rect width='4' height='1'/>
          <rect x='1' width='1' height='1' style='visibility:visible'/>
          <g display='none'><rect visibility='visible' width='4' height='1'/></g>
        </g>
        <rect visibility='visible' style='visibility:collapse' width='4' height='1'/>
        <rect x='-70000' width='1' height='1'/>
    </svg>"#;
    assert_eq!(decode(svg).unwrap().pixels, [0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0]);
    let (glyph, left, top) = inuit_image::decode_svg_glyph(svg, 1, 16, 16.).unwrap();
    assert_eq!((left, top), (1, 0));
    assert_eq!(glyph.pixels, [255, 0, 0, 255]);
}

#[test]
fn transparent_paint_does_not_exhaust_the_glyph_budget() {
    let svg = br#"<svg>
        <defs><linearGradient id='clear'><stop stop-opacity='0'/><stop stop-color='transparent'/></linearGradient></defs>
        <rect x='-70000' width='1' height='1' fill='transparent'/>
        <rect x='70000' width='1' height='1' fill='url(#clear)'/>
        <rect y='70000' width='1' height='1' fill-opacity='0' stroke='red' stroke-opacity='0'/>
        <rect x='-3' y='-7' width='2' height='1' fill='red' fill-opacity='0.004'/>
    </svg>"#;
    let (glyph, left, top) = inuit_image::decode_svg_glyph(svg, 1, 16, 16.).unwrap();
    assert_eq!((left, top, glyph.width, glyph.height), (-3, 7, 2, 1));
    assert_eq!(glyph.pixels, [255, 0, 0, 1, 255, 0, 0, 1]);
}

#[test]
fn inline_priority_controls_both_glyph_bounds_and_picture_paint() {
    let svg = br#"<svg width='3' height='1'>
        <rect width='3' height='1' style='visibility:hidden !important;visibility:visible'/>
        <rect x='1' width='1' height='1' fill='black'
              style='fill: red!important; FILL : blue ! Important; fill: green'/>
    </svg>"#;
    assert_eq!(decode(svg).unwrap().pixels, [0, 0, 0, 0, 0, 0, 255, 255, 0, 0, 0, 0]);
    let (glyph, left, top) = inuit_image::decode_svg_glyph(svg, 1, 16, 16.).unwrap();
    assert_eq!((left, top), (1, 0));
    assert_eq!(glyph.pixels, [0, 0, 255, 255]);
}

#[test]
fn unsupported_subtrees_do_not_paint_or_hide_siblings() {
    let mut skipped = Vec::new();
    let source = br#"<svg viewBox='0 0 3 1'>
        <foreignObject><rect width='3' height='1'/></foreignObject>
        <g transform='matrix(1 0 0 1 1 0) scale(2 1)'><rect width='1' height='1' fill='#abc'/></g>
        <text>Hi</text></svg>"#;
    let image = decode_svg(source, 1., |s| skipped.push(s.to_owned())).unwrap();
    assert_eq!(skipped, ["foreignObject", "text"]);
    assert_eq!(
        image.pixels,
        [0, 0, 0, 0, 170, 187, 204, 255, 170, 187, 204, 255]
    );
}

#[test]
fn hex_paints_preserve_channel_order_and_reject_invalid_digits() {
    for (ink, expected) in [
        ("#a3F", [170, 51, 255, 255]),
        ("#a3F5", [170, 51, 255, 85]),
        ("#0123Cd", [1, 35, 205, 255]),
        ("#0123CdEf", [1, 35, 205, 239]),
    ] {
        let svg =
            format!("<svg width='1' height='1'><rect width='1' height='1' fill='{ink}'/></svg>");
        assert_eq!(decode(svg.as_bytes()).unwrap().pixels, expected);
    }
    let bad = br#"<svg width='1' height='1'><rect width='1' height='1' fill='#1g3'/></svg>"#;
    assert!(matches!(decode(bad), Err(ImageError::Damaged(_))));
}

#[test]
fn skew_uses_degrees_in_transform_list_order() {
    let render = |transform| {
        let svg = format!("<svg viewBox='0 0 12 10'><g transform='translate(3 4) {transform} scale(2 1)'><rect width='2' height='3'/></g></svg>");
        decode(svg.as_bytes()).map(|image| image.pixels)
    };
    for (skew, matrix) in [
        ("skewX(45)", "matrix(1 0 1 1 0 0)"),
        ("skewY(-45)", "matrix(1 -1 0 1 0 0)"),
    ] {
        let pixels = render(skew).unwrap();
        assert_ne!(pixels, render("").unwrap());
        assert_eq!(pixels, render(matrix).unwrap());
    }
    for bad in ["skewX()", "skewY(1 2)", "matrix(1 0 0 1 0 0 1)"] {
        assert!(matches!(render(bad), Err(ImageError::Damaged(_))));
    }
}

#[test]
fn rotated_square_cap_and_gradient_coordinates() {
    let source = br#"<svg width='5' height='5'><line x1='2' y1='2.5' x2='3' y2='2.5'
        transform='rotate(90 2.5 2.5)' style='stroke:blue;stroke-linecap:square;stroke-width:2'/></svg>"#;
    let image = decode(source).unwrap();
    let pixel = |x: usize, y: usize| image.pixels[(y * 5 + x) * 4 + 3];
    assert_eq!(
        (pixel(2, 0), pixel(2, 1), pixel(2, 3), pixel(3, 2)),
        (0, 255, 255, 128)
    );
    let source = br#"<svg width='5' height='5'><defs><radialGradient id='a'>
        <stop stop-color='white'/><stop offset='1' stop-color='black'/></radialGradient></defs>
        <ellipse cx='2.5' cy='2.5' rx='2.5' ry='2' fill='url(#a)'/></svg>"#;
    let image = decode(source).unwrap();
    assert_eq!(&image.pixels[48..52], &[255; 4]);
    assert_eq!(image.pixels[52], 153);
}

#[test]
fn gradient_spread_on_both_sides_of_the_axis() {
    for (mode, expected) in [
        ("pad", [0, 0, 32, 223, 255, 255]),
        ("repeat", [32, 223, 32, 223, 32, 223]),
        ("reflect", [223, 32, 32, 223, 223, 32]),
    ] {
        let svg = format!("<svg width='12' height='1'><defs>
            <linearGradient id='a' gradientUnits='userSpaceOnUse' x1='4' x2='8' spreadMethod='{mode}'>
            <stop stop-color='black'/><stop offset='1' stop-color='white'/></linearGradient>
            </defs><rect width='12' height='1' fill='url(#a)'/></svg>");
        let image = decode(svg.as_bytes()).unwrap();
        assert_eq!([0, 3, 4, 7, 8, 11].map(|x| image.pixels[x * 4]), expected, "{mode}");
    }
}

#[test]
fn horizontal_gradient_preserves_holes_edges_and_the_background_of_each_row() {
    for opacity in ["1", "0.5"] {
        let render = |shape: &str| {
            let svg = format!("<svg width='12' height='6'><defs>
                <linearGradient id='a' gradientUnits='userSpaceOnUse' x2='12'>
                <stop stop-color='red'/><stop offset='1' stop-color='blue' stop-opacity='{opacity}'/>
                </linearGradient></defs><rect width='12' height='6' fill='lime'/>
                <rect y='1' width='12' height='5' fill='black'/>
                <g fill='url(#a)'>{shape}</g></svg>");
            decode(svg.as_bytes()).unwrap().pixels
        };
        let joined = render("<path fill-rule='evenodd' d='M.5 0H12V4H.5Z M4 2H7V3H4Z M0 5H12V6H0Z'/>");
        let separate = render("<rect x='.5' width='11.5' height='1'/>
            <rect x='.5' y='1' width='11.5' height='1'/><path d='M.5 2H4V3H.5Z M7 2H12V3H7Z'/>
            <rect x='.5' y='3' width='11.5' height='1'/><rect y='5' width='12' height='1'/>");
        assert_eq!(joined, separate, "stop opacity {opacity}");
    }
}

#[test]
fn borrowed_stops_use_the_colour_where_they_were_declared() {
    for (root, defs, gradient, stop, expected) in [
        ("", "", "", "", [0, 0, 0, 255]),
        ("color='red'", "", "", "", [255, 0, 0, 255]),
        ("color='red'", "color='blue'", "", "", [0, 0, 255, 255]),
        ("", "color='blue'", "color='lime'", "", [0, 255, 0, 255]),
        (
            "",
            "",
            "color='lime'",
            "style='color:purple;stop-opacity:0.5'",
            [128, 0, 128, 128],
        ),
    ] {
        let svg = format!(
            "<svg width='1' height='1' {root}><defs {defs}>
            <linearGradient id='base' {gradient}><stop stop-color='currentColor' {stop}/></linearGradient>
            </defs><defs color='yellow'><radialGradient id='ink' color='orange' href='#base'/></defs>
            <rect width='1' height='1' color='cyan' fill='url(#ink)'/></svg>"
        );
        assert_eq!(decode(svg.as_bytes()).unwrap().pixels, expected, "{svg}");
    }
}

#[test]
fn gradient_templates_inherit_individual_attributes_and_whole_stop_lists() {
    let render = |defs: &str| {
        let svg = format!(
            "<svg width='16' height='8'><defs>{defs}</defs>
            <rect width='16' height='8' fill='url(#ink)'/></svg>"
        );
        decode(svg.as_bytes()).unwrap().pixels
    };
    let stops = "<stop stop-color='red'/><stop offset='1' stop-color='blue'/>";
    let base = format!(
        "<linearGradient id='base' gradientUnits='userSpaceOnUse' x1='1' x2='9'
        gradientTransform='translate(2 0)' spreadMethod='repeat'>{stops}</linearGradient>"
    );
    let chain = format!("{base}<linearGradient id='middle' xlink:href='#base' x2='5'/>");
    let linked = render(&format!(
        "{chain}<linearGradient id='ink' href='#middle' xlink:href='#missing' spreadMethod='reflect'/>"
    ));
    let flat = render(&format!(
        "<linearGradient id='ink' gradientUnits='userSpaceOnUse' x1='1' x2='5'
        gradientTransform='translate(2 0)' spreadMethod='reflect'>{stops}</linearGradient>"
    ));
    assert_eq!(linked, flat);
    assert_eq!(
        render(&format!(
            "{chain}<linearGradient id='ink' href='#middle'><stop stop-color='lime'/></linearGradient>"
        )),
        [0, 255, 0, 255].repeat(128)
    );
    assert_eq!(
        render(&format!(
            "{base}<radialGradient id='ink' href='#base' r='3'/>"
        )),
        render(&format!(
            "<radialGradient id='ink' gradientUnits='userSpaceOnUse' r='3' gradientTransform='translate(2 0)' spreadMethod='repeat'>{stops}</radialGradient>"
        ))
    );
    for reference in ["#ink", "#missing", "other.svg#base"] {
        assert_eq!(
            render(&format!(
                "{base}<linearGradient id='ink' href='{reference}'/>"
            )),
            vec![0; 512]
        );
    }
}

#[test]
fn malformed_or_truncated_input_is_refused() {
    for end in 0..NOON.trim_ascii_end().len() {
        assert!(
            decode_svg(&NOON[..end], 1., |_| {}).is_err(),
            "prefix {end}"
        );
    }
    assert_eq!(
        decode_svg(b"not XML", 1., |_| {}),
        Err(ImageError::Damaged("invalid SVG XML"))
    );
    for s in [
        "<svg viewBox='0 0 0 1'/>",
        "<svg><path d='M0'/></svg>",
        "<svg width='NaN'/>",
        "<svg><g></svg>",
        "<svg><circle r='x'/></svg>",
    ] {
        assert!(decode(s.as_bytes()).is_err(), "{s}");
    }
}
