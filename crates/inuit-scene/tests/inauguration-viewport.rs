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
fn cell_at_matches_translated_half_open_visual_cells() {
    use inuit_text::Cell;
    let Some(native) = inuit_inaug::viewport() else {
        println!("viewport.in not linked, skipping comparison");
        return;
    };
    let cell = |start, [left, right, top, bottom]: [f32; 4]| Cell {
        start, end: start + 1, glyph_end: 0, span: 0, level: 0,
        left, right, top, bottom,
    };
    // Visual order differs from byte and row order; the first overlap wins.
    let cells = [
        cell(90, [4., 10., 8., 12.]), cell(3, [-3., 5., 1., 6.]),
        cell(40, [2., 8., 4., 10.]), cell(0, [10., 14., 8., 12.]),
    ];
    let origin = (13.5, -7.25);
    for (local, expected) in [
        ([4., 8.], Some(0)),   // Inclusive left/top, overlapping rows.
        ([-3., 1.], Some(1)), ([3., 5.], Some(1)),
        ([6., 5.], Some(2)),   // Taller row beyond the earlier row's right.
        ([4., 6.], Some(2)), ([4., 7.], Some(2)),
        ([10., 8.], Some(3)), // Shared right/left edge.
        ([14., 9.], None), ([9., 12.], None), ([2., 10.], None),
        ([0., 6.], None), ([3.5, 11.], None), ([9., 7.5], None),
    ] {
        let point = [origin.0 + local[0], origin.1 + local[1]];
        assert_eq!(native.cell_at(&cells, origin, point), expected, "{local:?}");
    }
    assert_eq!(native.cell_at(&[], origin, [0., 0.]), None);

    // A marker and the preceding ink can differ by one representable step.
    let bottom = 7. * 24.1_f32;
    let row = [
        cell(0, [0., 5., 144., bottom]),
        cell(1, [0., 5., 140., bottom]),
        cell(2, [0., 5., 144., bottom.next_up()]),
        cell(3, [0., 5., 144., bottom]),
    ];
    assert_eq!(native.cell_at(&row, (0., 0.), [2., bottom]), Some(2));
    assert_eq!(native.cell_at(&row, (0., 0.), [2., bottom.next_up()]), None);

    let fractional = [cell(90, [0.1, 0.2, 0.1, 0.2])];
    // Subtracting 0.3 rounds below both edges, on either axis.
    for (point, expected) in [
        ([0.3 + 0.1, 0.45], Some(0)), ([0.3 + 0.2, 0.45], None),
        ([0.45, 0.3 + 0.1], Some(0)), ([0.45, 0.3 + 0.2], None),
    ] {
        assert_eq!(native.cell_at(&fractional, (0.3, 0.3), point), expected, "{point:?}");
    }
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

#[test]
fn clip_radii_matches_rust() {
    use inuit_core::read_view_ir;
    use inuit_core::scratch::Scratch;
    let mut bytes = vec![0; 4096];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(br#"{"version":7,"root":[]}"#, None, 1., &mut scratch).unwrap();
    let mut node = screen.nodes[0];
    let native = inuit_inaug::viewport();
    let mut count = 0;
    for case in viewport::clip_radii_cases() {
        let expected = case.expected();
        node.style.clip = case.clip;
        node.style.corners = case.corners;
        node.style.corner_radius = case.corner_radius;
        let got = inuit_scene::clip_radii(&node).map(|r| r.map(f32::to_bits));
        assert_eq!(got, expected, "scene case {count}: {case:?}");
        if let Some(native) = native {
            let direct = native
                .clip_radii(case.clip, case.corners, case.corner_radius)
                .map(|r| r.map(f32::to_bits));
            assert_eq!(direct, expected, "native case {count}: {case:?}");
        }
        count += 1;
    }
    println!("{count} clip_radii cases matched Rust");
}
