use inuit_image::{ImageError, decode, decode_at_scale, decode_svg};

const NOON: &[u8] = include_bytes!("../../../examples/pictures/noon.svg");

#[test]
fn inherited_dashes_restart_and_join_at_the_closed_seam() {
    let svg = include_str!("fixtures/dashes.svg");
    // Replace only the dashed subpaths and rectangle with explicit painted runs.
    let reference = svg.replace(
        "<path d=\"M4 6h59 M4 14h60\"/>",
        r#"<path stroke-dasharray="none" d="M6 6h3m2 0h5m3 0h2m5 0h3m2 0h5m3 0h2m5 0h3m2 0h5m3 0h2
            M6 14h3m2 0h5m3 0h2m5 0h3m2 0h5m3 0h2m5 0h3m2 0h5m3 0h2"/>"#,
    ).replace(
        r#"<rect x="74" y="6" width="20" height="16"/>"#,
        r#"<path stroke-dasharray="none" d="M74 14V6H84 M90 6H94V12 M94 18V22H88 M82 22H74V20"/>"#,
    );
    assert!(!reference.contains("M4 6h59") && !reference.contains("<rect x=\"74\""));
    for scale in [1., 1.5, 3.] {
        let image = decode_svg(svg.as_bytes(), scale, |_| panic!()).unwrap();
        let expected = decode_svg(reference.as_bytes(), scale, |_| panic!()).unwrap();
        assert!(image == expected, "dash geometry at {scale}x");
        if scale == 1. {
            let alpha = |x: usize, y: usize| image.pixels[4 * (144 * y + x) + 3];
            assert_eq!([alpha(4, 6), alpha(6, 6), alpha(4, 22)], [0, 255, 255]);
            assert_eq!([alpha(106, 36), alpha(109, 36), alpha(113, 36)], [255, 0, 255]);
            assert_eq!([alpha(107, 6), alpha(118, 6)], [255, 0]);
        }
    }
}

#[test]
fn dash_phase_is_local_and_solid_strokes_stay_solid() {
    let render = |attrs: &str, path: &str| {
        decode(format!("<svg width='80' height='30'><path transform='scale(2 1)' stroke='red' stroke-width='4' fill='none' {attrs} d='{path}'/></svg>").as_bytes()).unwrap()
    };
    let path = "M2 4h10v14";
    let actual = render("stroke-dasharray='none' style='stroke-dasharray:8px 4!important;stroke-dasharray:none;stroke-dashoffset:26px'", path);
    assert_eq!(actual, render("", "M2 4h6 M12 4v8 M12 16v2"));
    let closed = "M4 4H22V24H4Z";
    for pattern in ["none", "0 0 0", "100 2"] {
        assert_eq!(render(&format!("stroke-dasharray='{pattern}'"), closed), render("", closed));
    }
}

#[test]
fn path_length_calibrates_the_whole_shape_before_transform() {
    let render = |body: &str| {
        decode(format!("<svg width='100' height='32' fill='none' stroke='red' stroke-width='2'>
            <g transform='scale(2 1)' stroke-dasharray='2px 1' stroke-dashoffset='-1'>{body}</g>
        </svg>").as_bytes()).unwrap()
    };
    // Both elements measure 40, including Z but excluding the move between lines.
    let shapes = "<path pathLength='10' d='M2 3h12 M2 8h28'/>
                  <rect pathLength='10' x='2' y='14' width='12' height='8'/>";
    let sibling = "<line x2='30' y1='28' y2='28'/>";
    let explicit = shapes.replace("pathLength='10'", "stroke-dasharray='8 4' stroke-dashoffset='-4'");
    assert!(render(&format!("{shapes}{sibling}")) == render(&format!("{explicit}{sibling}")));
}

#[test]
fn full_progress_rings_keep_the_closed_join() {
    let ring = |attrs: &str| {
        let svg = format!("<svg width='80' height='40'><circle cx='20' cy='20' r='16'
            fill='none' stroke='red' stroke-width='2' {attrs}/></svg>");
        decode_svg(svg.as_bytes(), 3., |_| panic!()).unwrap()
    };
    let solid = ring("");
    assert!(ring("pathLength='100' stroke-dasharray='100'") == solid);
    assert!(ring("pathLength='0' stroke-dasharray='2 1'") == solid);
    assert!(ring("pathLength='0' stroke-dasharray='0 1'").pixels.iter().all(|&v| v == 0));
}

#[test]
fn zero_path_length_normalizes_the_offset_before_scaling() {
    let line = |offset: i32| {
        let svg = format!("<svg width='8' height='2'><path d='M0 1H8' stroke='red' stroke-width='2'
            pathLength='0' stroke-dasharray='2 1' stroke-dashoffset='{offset}'/></svg>");
        decode(svg.as_bytes()).unwrap().pixels
    };
    assert_eq!(line(-2), [255, 0, 0, 255].repeat(16));
    assert_eq!(line(-1), [0; 64]);
    assert_eq!(line(2), line(-1));
}

#[test]
fn closing_a_move_strokes_a_point_but_a_bare_move_does_not() {
    for cap in ["round", "square", "butt"] {
        let render = |d: &str, offset: &str| {
            let svg = format!("<svg width='48' height='24'><path d='{d}' transform='scale(2 1)'
                fill='none' stroke='red' stroke-width='4' stroke-linecap='{cap}'
                pathLength='10' stroke-dasharray='2 1' stroke-dashoffset='{offset}'/></svg>");
            decode(svg.as_bytes()).unwrap().pixels
        };
        let points = render("M4 8Z m12 0z M20 16", "0");
        assert!(points == render("M4 8H4Z M16 8h0Z", "0"), "{cap}");
        for x in [8, 32] {
            assert_eq!(points[4 * (48 * 8 + x) + 3], if cap == "butt" { 0 } else { 255 });
        }
        assert!(render("M4 8Z", "2.5").iter().all(|&v| v == 0));
    }
}

#[test]
fn zero_length_dashes_keep_the_tangent_and_the_final_cap() {
    let image = decode(br#"<svg width="40" height="40" stroke="black" fill="none" stroke-width="8">
        <path d="M10 10l20 20" stroke-linecap="square" stroke-dasharray="0 20"/>
        <path d="M5 34h30" stroke-linecap="round" stroke-dasharray="0 10"/>
    </svg>"#).unwrap();
    let alpha = |x: usize, y: usize| image.pixels[4 * (40 * y + x) + 3];
    assert_eq!([alpha(6, 6), alpha(10, 6)], [0, 255]);
    assert_eq!([alpha(30, 34), alpha(35, 34)], [0, 255]);
}

#[test]
fn unused_dash_offsets_do_not_block_visible_art() {
    let render = |body: &str| {
        decode(format!("<svg width='8' height='2'><g stroke-dashoffset='1em'>{body}</g></svg>").as_bytes())
    };
    let red = [255, 0, 0, 255].repeat(16);
    assert_eq!(render("<rect width='8' height='2' fill='red'/>").unwrap().pixels, red);
    let line = |attrs: &str| render(&format!("<path stroke='red' stroke-width='2' d='M0 1H8' {attrs}/>"));
    for attrs in ["", "stroke-dasharray='none'", "stroke-dasharray='0 0'", "stroke-dasharray='0% 0px'"] {
        assert_eq!(line(attrs).unwrap().pixels, red);
    }
    let dashed = line("stroke-dasharray='2 2' style='stroke-dashoffset:1px'").unwrap();
    let alpha: Vec<_> = dashed.pixels.chunks_exact(4).map(|p| p[3]).collect();
    assert_eq!(alpha, [255, 0, 0, 255, 255, 0, 0, 255].repeat(2));
    assert!(matches!(line("stroke-dasharray='2 2'"), Err(ImageError::NotSupported(_))));
}

#[test]
fn dash_percentages_follow_the_viewbox_not_the_path_length() {
    // The normalized diagonal is 100. The second line doubles only px distances.
    let render = |list: &str, offset: &str, calibrated: &str| {
        let svg = format!("<svg width='210' height='60' viewBox='0 0 140 20' preserveAspectRatio='none'>
            <g stroke='red' stroke-width='2' stroke-dasharray='{list}' stroke-dashoffset='{offset}'>
                <path d='M4 4h80'/><path d='M4 10h80' {calibrated}/>
                <path d='M4 16h80' stroke-dasharray='8 4'/>
            </g></svg>");
        decode(svg.as_bytes()).unwrap()
    };
    let actual = render("10%, 4px 2%", "-5%", "pathLength='40'");
    let expected = render("10 4 2", "-5", "stroke-dasharray='10 8 2'");
    assert!(actual == expected);
    let actual = render("10% 5%", "2px", "pathLength='40'");
    assert!(actual == render("10 5", "2", "stroke-dashoffset='4'"));
    assert!(render("10% 5%", "5%", "pathLength='40'") == render("10 5", "5", ""));
}

#[test]
fn invalid_or_excessive_dashes_fail_without_painting_a_solid_line() {
    let render = |list: &str, offset: &str| {
        decode(format!("<svg width='10' height='4'><path stroke='red' stroke-dasharray='{list}' stroke-dashoffset='{offset}' d='M0 2H10'/></svg>").as_bytes())
    };
    for list in ["-1 2", "1,,2", "3,", ",3", "1e999", "1px2", "-2% 1", "2%%", "2px%"] {
        assert!(render(list, "0").is_err(), "{list}");
    }
    for (list, offset) in [("1em 3", "0"), ("2", "5pt"), ("1e308", "0"), ("0 1e-8", "0")] {
        assert!(matches!(render(list, offset), Err(ImageError::NotSupported(_))));
    }
}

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
fn shape_percentages_use_local_axes_before_fitting_and_clipping() {
    // A 140 by 20 viewBox has a normalized diagonal of 100.
    let relative = "<rect x='-5%' y='10%' width='40%' height='80%' rx='5%'/>
        <circle cx='50%' cy='50%' r='7%'/>
        <ellipse cx='80%' cy='40%' rx='10%' ry='25%'/>
        <line x1='5%' y1='95%' x2='105%' y2='80%'/>";
    let absolute = "<rect x='-7' y='2' width='56' height='16' rx='7' ry='7'/>
        <circle cx='70' cy='10' r='7'/>
        <ellipse cx='112' cy='8' rx='14' ry='5'/>
        <line x1='7' y1='19' x2='147' y2='16'/>";
    for fit in ["xMaxYMin meet", "xMidYMid slice", "none"] {
        let render = |body| {
            let svg = format!("<svg width='160' height='80' viewBox='3 1 140 20' preserveAspectRatio='{fit}'>
                <g transform='translate(2 1)' fill='red' stroke='blue' stroke-dasharray='5 3'>{body}</g></svg>");
            decode(svg.as_bytes()).unwrap()
        };
        let expected = render(absolute);
        assert!(expected.pixels.iter().any(|&v| v != 0));
        assert!(render(relative) == expected, "{fit}");
    }
}

#[test]
fn percentage_edges_keep_exact_scanline_ties() {
    for (height, percent, absolute) in [
        ("6.25", "7", ".4375"),
        ("25", "13.75", "3.4375"),
        ("625", ".07", ".4375"),
        ("625", "7e-2", ".4375"),
        ("6.25", "6.999", ".4374375"),
        ("6.25", "7.001", ".4375625"),
    ] {
        let render = |edge: &str| {
            let svg = format!("<svg width='8' height='{height}'><rect width='100%' height='{edge}'/></svg>");
            decode(svg.as_bytes()).unwrap()
        };
        let image = render(&format!("{percent}%"));
        assert!(image == render(absolute), "{percent}% of {height}");
        if absolute == ".4375" {
            assert_eq!(image.pixels[3], 96);
        }
    }
}

#[test]
fn percentages_use_unrounded_dimensions_and_require_a_single_number() {
    let render = |width| {
        let svg = format!("<svg width='5' height='3'><rect width='{width}' height='100%'/></svg>");
        decode_svg(svg.as_bytes(), 1.5, |_| panic!())
    };
    let image = render("5e1%").unwrap();
    assert_eq!(image, render("2.5px").unwrap());
    for invalid in ["%", "10%%", "2px%", "1 2%", "1e999%", "calc(50% - 1px)", "2em"] {
        assert!(render(invalid).is_err(), "{invalid}");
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
