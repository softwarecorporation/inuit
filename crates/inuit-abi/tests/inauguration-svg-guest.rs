#[path = "common/guest.rs"]
mod guest;

use inuit_inaug::{SvgFit, Way, choose, svg_compose, svg_gradient, svg_spread, svg_view};

#[test]
fn picture_and_glyph_viewports_match_across_targets() {
    let mut file = b"INUITCG1".to_vec();
    file.extend(39u32.to_le_bytes());
    file.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    for view in [
        [7., -5., 17., 11.],
        [-1.25, 3.5, 0.75, 41.25],
        [0., 0., 10., 10.],
    ] {
        for target in [[16., 48.], [96., 32.], [13.375, 13.375]] {
            for fit in [SvgFit::Meet, SvgFit::Slice, SvgFit::Stretch] {
                for x in [0., 0.5, 1.] {
                    for y in [0., 0.5, 1.] {
                        choose(Way::Rust);
                        let expected = svg_view(view, target, [x, y], fit);
                        choose(Way::Built);
                        assert_eq!(svg_view(view, target, [x, y], fit), expected);
                        for word in view.into_iter().chain(target).chain([x, y]) {
                            file.extend(word.to_le_bytes());
                        }
                        file.extend((fit as u64).to_le_bytes());
                        for word in expected {
                            file.extend(word.to_le_bytes());
                        }
                        count += 1;
                    }
                }
            }
        }
    }
    file[12..16].copy_from_slice(&count.to_le_bytes());
    let transforms = [
        [1., 0., 0., 1., -4.75, 9.125],
        [-0.25, 0., 0., 2.5, 0., 0.],
        [1., 0., 0.5773502691896257, 1., 0., 0.],
        [1., -1.7320508075688772, 0., 1., 0., 0.],
        [0.6, 0.8, -0.8, 0.6, 3.1, -7.2],
    ];
    let mut pairs = b"INUITCG1".to_vec();
    pairs.extend(40u32.to_le_bytes());
    pairs.extend((transforms.len() as u32).pow(2).to_le_bytes());
    for parent in transforms {
        for local in transforms {
            choose(Way::Rust);
            let expected = svg_compose(parent, local);
            choose(Way::Built);
            assert_eq!(svg_compose(parent, local), expected);
            for word in parent.into_iter().chain(local).chain(expected) {
                pairs.extend(word.to_le_bytes());
            }
        }
    }
    let axes = [
        (false, [0., 0., 1., 0.]),
        (false, [-0.75, 1.25, 4., -3.]),
        (false, [2., 3., 2., 3.]),
        (true, [0.75, -0.25, 3.5, 0.]),
        (true, [1., 2., 0., 0.]),
        (true, [1., 2., f64::MAX, 0.]),
    ];
    let mut gradients = b"INUITCG1".to_vec();
    gradients.extend(41u32.to_le_bytes());
    gradients.extend(((transforms.len() * axes.len()) as u32).to_le_bytes());
    for parent in transforms {
        for (radial, axis) in axes {
            choose(Way::Rust);
            let expected = svg_gradient(parent, axis, radial);
            choose(Way::Built);
            assert_eq!(svg_gradient(parent, axis, radial), expected);
            for word in parent.into_iter().chain(axis) {
                gradients.extend(word.to_le_bytes());
            }
            gradients.extend(u64::from(radial).to_le_bytes());
            for word in expected {
                gradients.extend(word.to_le_bytes());
            }
        }
    }
    let mut spreads = b"INUITCG1".to_vec();
    spreads.extend(42u32.to_le_bytes());
    spreads.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    for edge in [0., 1., 2., 3., 4., 127., (1u64 << 52) as f64, (1u64 << 53) as f64, f64::MAX] {
        for t in [edge.next_down(), edge, edge.next_up(), edge + 0.375] {
            for position in [t, -t] {
                for reflect in [false, true] {
                    choose(Way::Rust);
                    let expected = svg_spread(position, reflect);
                    choose(Way::Built);
                    assert_eq!(svg_spread(position, reflect).to_bits(), expected.to_bits(), "{position} reflect={reflect}");
                    spreads.extend(position.to_le_bytes());
                    spreads.extend(u64::from(reflect).to_le_bytes());
                    spreads.extend(expected.to_le_bytes());
                    count += 1;
                }
            }
        }
    }
    spreads[12..16].copy_from_slice(&count.to_le_bytes());
    let mut templates = b"INUITCG1".to_vec();
    templates.extend(43u32.to_le_bytes());
    templates.extend(256u32.to_le_bytes());
    for mask in 0..=255u8 {
        let mut chain = [[0, 0]; 64];
        chain[0] = [0, mask];
        chain[1] = [1, 255];
        chain[63] = [0, 255];
        choose(Way::Rust);
        let expected = inuit_inaug::svg_inherit(&chain);
        choose(Way::Built);
        assert_eq!(inuit_inaug::svg_inherit(&chain), expected);
        templates.push(64);
        templates.extend(chain.into_iter().flatten());
        templates.extend(expected);
    }
    let mut samples = b"INUITCG1".to_vec();
    samples.extend(44u32.to_le_bytes());
    samples.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    let stops = [
        inuit_inaug::SvgStop { offset: 0.125, rgba: [0, 255, 19, 128] },
        inuit_inaug::SvgStop { offset: 0.5, rgba: [255, 0, 220, 1] },
        inuit_inaug::SvgStop { offset: 0.5, rgba: [3, 7, 12, 255] },
        inuit_inaug::SvgStop { offset: 0.875, rgba: [254, 2, 90, 0] },
    ];
    for n in 1..=stops.len() {
        let row = &stops[..n];
        for edge in -1..=65 {
            let t = edge as f64 / 64.;
            for at in [t.next_down(), t, t.next_up()] {
                choose(Way::Rust);
                let expected = inuit_inaug::svg_stop(row, at, true);
                choose(Way::Built);
                assert_eq!(inuit_inaug::svg_stop(row, at, true), expected, "{at} with {n} stops");
                samples.extend((n as u64).to_le_bytes());
                samples.extend(at.to_le_bytes());
                samples.extend(u64::from(u32::from_le_bytes(expected)).to_le_bytes());
                for stop in row {
                    samples.extend(stop.offset.to_le_bytes());
                    samples.extend(stop.rgba);
                    samples.extend([0xa5; 4]);
                }
                count += 1;
            }
        }
    }
    samples[12..16].copy_from_slice(&count.to_le_bytes());
    let mut rows = b"INUITCG1".to_vec();
    rows.extend(45u32.to_le_bytes());
    rows.extend(256u32.to_le_bytes());
    for a in 0..=255u8 {
        let ink = [a, 255 - a, 41, 255];
        let paper = [217, 18, 129, a];
        let mut coverage = [0., 8., 4., 8. / 510., 0.01, 7.999, a as f64 / 32., 2.75];
        let mut pixels = paper.repeat(8);
        rows.extend(u64::from(u32::from_le_bytes(ink)).to_le_bytes());
        rows.extend(coverage.into_iter().flat_map(f64::to_le_bytes));
        rows.extend(&pixels);
        let mut expected = pixels.clone();
        for (dst, amount) in expected.chunks_exact_mut(4).zip(coverage) {
            let alpha = amount / 8. * 255.;
            let back = a as f64 * (1. - alpha / 255.);
            let total = alpha + back;
            if total >= 0.5 {
                for k in 0..3 {
                    dst[k] = ((ink[k] as f64 * alpha + paper[k] as f64 * back) / total + 0.5) as u8;
                }
                dst[3] = (total + 0.5) as u8;
            }
        }
        let original = coverage;
        if inuit_inaug::svg_row(&mut pixels, &mut coverage, ink) {
            assert_eq!(pixels, expected, "background alpha {a}");
            assert_eq!(coverage, [0.; 8]);
        } else {
            assert_ne!(option_env!("INUIT_INAUGURATION"), Some("required"));
            assert_eq!(pixels, paper.repeat(8));
            assert_eq!(coverage, original);
        }
        rows.extend(expected);
    }
    let mut colors = b"INUITCG1".to_vec();
    colors.extend(47u32.to_le_bytes());
    let choices = ["", "InHeRiT", "unset", "initial", "currentColor", "#123456", "green"];
    colors.extend((choices.len() as u32).pow(4).to_le_bytes());
    for mut code in 0..choices.len().pow(4) {
        let values = core::array::from_fn(|_| {
            let value = choices[code % choices.len()];
            code /= choices.len();
            colors.push(value.len() as u8);
            colors.extend(value.as_bytes());
            value
        });
        choose(Way::Rust);
        let expected = inuit_inaug::svg_color(values);
        choose(Way::Built);
        assert_eq!(inuit_inaug::svg_color(values), expected, "{values:?}");
        colors.push(values.iter().position(|&s| s == expected).unwrap_or(4) as u8);
    }
    let mut columns = b"INUITCG1".to_vec();
    columns.extend(48u32.to_le_bytes());
    columns.extend(153u32.to_le_bytes());
    for (start, end) in (1..=17usize).flat_map(|start| (start..=17).map(move |end| (start, end))) {
        let mut coverage = [8.0f64; 18];
        coverage[1..start].fill(8f64.next_down());
        coverage[end..17].fill(0.25);
        let first = if start == end || start > 8 { 17 } else { start };
        let last = if end <= 9 { first } else { end.max(first) };
        let expected = [first, last, first.max(3), last.min(14)];
        let mut spans = [3, 14, 0, 0];
        let copied = inuit_inaug::svg_columns(&coverage, 1, 17, &mut spans);
        if spans != [3, 14, 0, 0] || option_env!("INUIT_INAUGURATION") == Some("required") {
            assert_eq!(spans, expected);
            assert_eq!(copied, expected[2] < expected[3]);
        }
        columns.extend(coverage.into_iter().flat_map(f64::to_le_bytes));
        columns.extend(expected.into_iter().flat_map(|x| (x as u64).to_le_bytes()));
    }
    let mut edges = b"INUITCG1".to_vec();
    edges.extend(49u32.to_le_bytes());
    edges.extend(16u32.to_le_bytes());
    let bounds = [
        (-5., 5.), (-0., 0.0625), (0.125, 2.0625), (0.9375, 1.),
        (0.9375f64.next_up(), 3.), (1., 2.0625f64.next_up()), (1., 4.), (2., 3.),
        (3., 3.01), (4., 5.), (8., 12.), (8., 11.),
    ];
    let mut path = core::array::from_fn::<_, 12, _>(|i| {
        let (y, high) = bounds[i];
        let x = i as f64;
        let wind = if i % 2 == 0 { 1i32 } else { -1 };
        for value in [x, y, -x, high] { edges.extend(value.to_le_bytes()); }
        edges.extend(wind.to_le_bytes());
        edges.extend(0u32.to_le_bytes());
        inuit_inaug::SvgEdge(x, y, -x, high, wind, 0)
    });
    path.reverse();
    let mut sweep = inuit_inaug::SvgSweep::new(&mut path, 16);
    for row in 0..16 {
        let first = row as f64 + 0.0625;
        let last = row as f64 + 0.9375;
        let mut expected = 0u64;
        for (i, &(y, high)) in bounds.iter().enumerate() {
            if y <= last && high > first { expected |= 1 << i; }
        }
        let active = sweep.row(row);
        if active.len() != bounds.len() || option_env!("INUIT_INAUGURATION") == Some("required") {
            assert_eq!(active.len(), expected.count_ones() as usize);
            assert_eq!(active.iter().fold(0u64, |mask, e| mask | (1 << e.0 as usize)), expected);
        }
        edges.extend(first.to_le_bytes());
        edges.extend(last.to_le_bytes());
        edges.extend(expected.to_le_bytes());
    }
    let mut visibility = b"INUITCG1".to_vec();
    visibility.extend(50u32.to_le_bytes());
    let values = ["", "hidden", "HIDDEN", "collapse", "visible", "Initial", "inherit", "unset", "invalid", "visible!"];
    visibility.extend((values.len() as u32 * 2).to_le_bytes());
    for parent in [false, true] {
        for value in values {
            choose(Way::Rust);
            let expected = inuit_inaug::svg_visible(value, parent);
            choose(Way::Built);
            assert_eq!(inuit_inaug::svg_visible(value, parent), expected, "{value} {parent}");
            visibility.extend([parent as u8, value.len() as u8]);
            visibility.extend(value.as_bytes());
            visibility.push(expected as u8);
        }
    }
    let mut properties = b"INUITCG1".to_vec();
    properties.extend(51u32.to_le_bytes());
    let declarations = ["", "bad", "fill:", "fill: red", "FILL : blue ! Important", "fill:green!important", "fill:!important", "fill-opacity: .2", "stroke: url(#墨)", "fill\ropacity:0", "FILL-OPACITY:1"];
    let keys = ["fill", "fill-opacity", "stroke"];
    properties.extend((declarations.len() as u32).pow(2).to_le_bytes());
    for first in declarations {
        for last in declarations {
            let style = format!("{first};\t{last} ");
            choose(Way::Rust);
            let expected = inuit_inaug::svg_properties(&style, keys);
            choose(Way::Built);
            assert_eq!(inuit_inaug::svg_properties(&style, keys), expected, "{style}");
            properties.push(style.len() as u8);
            properties.extend(style.as_bytes());
            for slot in expected {
                properties.extend(slot.map_or([0, 0], |value| {
                    let start = value.as_ptr() as usize - style.as_ptr() as usize;
                    [start as u8, (start + value.len()) as u8]
                }));
            }
        }
    }
    let mut ink = b"INUITCG1".to_vec();
    ink.extend(52u32.to_le_bytes());
    ink.extend((4096u32 + 37 * 3).to_le_bytes());
    let mut compare_ink = |rgba: &[u8], width: usize| {
        choose(Way::Rust);
        let expected = inuit_inaug::svg_ink(rgba, width);
        choose(Way::Built);
        assert_eq!(inuit_inaug::svg_ink(rgba, width), expected, "{width}: {rgba:?}");
        ink.extend([width as u8, (rgba.len() / 4 / width) as u8]);
        ink.extend(rgba);
        for edge in expected { ink.extend((edge as u64).to_le_bytes()); }
    };
    for mask in 0..4096 {
        let mut rgba = [255u8; 48];
        for (i, pixel) in rgba.chunks_exact_mut(4).enumerate() {
            pixel[3] = ((mask >> i) & 1) as u8;
        }
        compare_ink(&rgba, 6);
    }
    for i in 0..37 * 3 {
        let mut rgba = [0u8; 37 * 3 * 4];
        rgba[i * 4 + 3] = 128;
        compare_ink(&rgba, 37);
    }
    guest::compare("svg", [file, pairs, gradients, spreads, templates, samples, rows, colors, columns, edges, visibility, properties, ink].into_iter());
}
