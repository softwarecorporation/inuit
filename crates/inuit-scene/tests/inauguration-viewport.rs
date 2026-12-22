#[path = "common/viewport.rs"]
mod viewport;

#[test]
fn viewport_matches_rust() {
    let Some(native) = inuit_inaug::viewport() else {
        println!("viewport.in not linked, skipping comparison");
        return;
    };
    let mut count = 0;
    for case in viewport::cases() {
        let expected = case.expected();
        let viewport::Case {
            rect,
            view,
            effects,
        } = case;
        assert_eq!(
            native.offscreen(rect, view, effects) as u64,
            expected[0],
            "{case:?}"
        );
        assert_eq!(
            native.outside(rect[1], rect[3], effects[0], view[1], view[3]) as u64,
            expected[1],
            "{case:?}"
        );
        for (i, e) in [(2, None), (7, Some(effects))] {
            let got = native.visible(rect, view, e);
            assert_eq!(got.is_some() as u64, expected[i], "{case:?}");
            if let Some(part) = got {
                assert_eq!(
                    part.map(|n| u64::from(n.to_bits())),
                    expected[i + 1..i + 5],
                    "{case:?}"
                );
            }
        }
        count += 1;
    }
    println!("{count} viewport cases matched Rust");
}

#[test]
fn rounded_clips_match_rust() {
    use inuit_scene::{DrawRecord, inside_clips, inside_rounded};
    let mut count = 0;
    for sample in viewport::samples() {
        let [x, y] = sample.point;
        assert_eq!(
            inside_rounded(sample.rect, sample.radii, x, y),
            sample.expected(),
            "case {count}: {:?} {:?} at ({x}, {y})",
            sample.rect,
            sample.radii
        );
        count += 1;
    }
    println!("{count} rounded samples matched Rust");
    let parent = DrawRecord::rounded_clip([0., 0., 10., 10.], [5.; 4], 0);
    let child = DrawRecord::rounded_clip([0., 0., 6., 6.], [0.; 4], 1);
    let clips = [parent, child];
    assert!(inside_clips(&clips, 2, 2., 1.));
    assert!(!inside_clips(&clips, 2, 1.5, 1.));
    assert!(!inside_clips(&clips, 2, 6., 5.));
    assert!(!inside_clips(&clips, 2, 5., 6.));
    assert!(!inside_clips(&clips, 3, 5., 5.));
    assert!(!inside_clips(&[child], 1, 5., 5.));
}
