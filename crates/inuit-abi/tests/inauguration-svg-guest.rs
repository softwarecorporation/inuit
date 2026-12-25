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
    guest::compare("svg", [file, pairs, gradients, spreads, templates, samples].into_iter());
}
