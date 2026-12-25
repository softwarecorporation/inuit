#[path = "common/guest.rs"]
mod guest;

use inuit_inaug::{SvgFit, Way, choose, svg_compose, svg_view};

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
    guest::compare("svg", [file, pairs].into_iter());
}
