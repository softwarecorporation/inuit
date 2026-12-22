use inuit::{BorrowedHost, ScreenFrames};

#[test]
fn live_branches_update_grid_tracks_gaps_and_placement_in_both_directions() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let off = r#"{"on":false}"#;
    let on = r#"{"on":true}"#;
    for (parent, child, base, before, after) in [
        ("grid grid-cols-3", "", "grid grid-cols-2", 60., 40.),
        ("grid grid-cols-2 gap-x-2", "", "grid grid-cols-2", 60., 56.),
        ("grid grid-cols-2", "col-span-2", "grid grid-cols-2", 60., 120.),
        ("grid grid-cols-2", "", "", 120., 60.),
    ] {
        let source = format!("if {{on}}\n  div {parent}\n    div {child}\nelse\n  div {base}\n    div\n");
        let host = BorrowedHost::new(font.to_vec(), 0).unwrap();
        let mut live = ScreenFrames::new(host, &source, off.as_bytes()).unwrap();
        for (data, expected) in [(off, before), (on, after), (off, before)] {
            live.handle().set_data(data.as_bytes()).unwrap();
            live.show(&[], 120., 40., 1., &mut |frame| {
                assert_eq!(frame.layout.nodes[2].rect.w, expected, "{source} {data}");
            }).unwrap();
        }
    }
}

#[test]
fn two_hundred_cells_match_the_guest_export_geometry() {
    let mut ir = String::from(
        r#"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"width":600,"classes":["grid","grid-cols-12","gap-px"]},"children":["#,
    );
    for i in 0..200 {
        if i != 0 {
            ir.push(',');
        }
        ir.push_str(&format!(r##"{{"kind":"stack","axis":"column","children":[],"style":{{"height":20,"backgroundColor":"#3366{i:02x}"}}}}"##));
    }
    ir.push_str("]}]}");
    let mut host = BorrowedHost::from_font(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 600., 400., 1.).unwrap();
    assert!(frame.warnings().is_empty());
    assert_eq!(frame.layout.nodes.len(), 202);
    for (i, cell) in frame.layout.nodes[2..].iter().enumerate() {
        let r = cell.rect;
        assert!((r.x - (i % 12) as f32 * 601. / 12.).abs() < 0.001);
        assert!((r.y - (i / 12) as f32 * 401. / 17.).abs() < 0.001);
        assert!((r.w - 589. / 12.).abs() < 0.001);
        assert_eq!(r.h, 20.);
    }
}

#[test]
fn fixed_and_fractional_columns_scale_once_and_a_spacer_reserves_both() {
    let ir = inuit_crepus::lower_for_inuit(
        "div grid grid-cols-[20px_1fr_2fr] grid-rows-2 gap-x-1\n  spacer col-span-2\n  div bg-[#ff0000]\n  div bg-[#00ff00]",
    ).unwrap();
    let mut host = BorrowedHost::from_font(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 118., 50., 2.).unwrap();
    let red = frame.layout.nodes[3].rect;
    let green = frame.layout.nodes[4].rect;
    assert_eq!((red.x, red.y, red.w, red.h), (116., 0., 120., 50.));
    assert_eq!((green.x, green.y, green.w, green.h), (0., 50., 40., 50.));
}

#[test]
fn grid_tiles_span_internal_gaps_and_skip_occupied_cells() {
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/grid/Grid.inui")).unwrap();
    let mut host = BorrowedHost::from_font(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 376.0, 296.0, 1.0).unwrap();
    let pixels = inuit::software(&frame);
    let rgb = |x: usize, y: usize| {
        let at = (y * 376 + x) * 4;
        [pixels[at + 2], pixels[at + 1], pixels[at]]
    };

    // Each track is 80 points. Only gaps outside the coral tile show the background.
    let coral = [0xff, 0x79, 0x5e];
    let background = [0x18, 0x24, 0x37];
    assert_eq!(rgb(100, 102), coral);
    assert_eq!(rgb(183, 56), coral);
    for x in 184..192 {
        assert_eq!(rgb(x, 56), background, "column gap at x={x}");
    }
    assert_eq!(rgb(56, 187), coral);
    for y in 188..200 {
        assert_eq!(rgb(56, y), background, "row gap at y={y}");
    }

    assert_eq!(rgb(232, 56), [0xff, 0xce, 0x55]);
    assert_eq!(rgb(320, 102), [0x61, 0xc6, 0xae]);
    assert_eq!(rgb(232, 148), [0xff, 0xf1, 0xd6]);
    assert_eq!(rgb(56, 240), [0x61, 0xc6, 0xae]);
    assert_eq!(rgb(188, 240), [0x75, 0x9d, 0xfa]);
    assert_eq!(rgb(320, 240), [0xff, 0xce, 0x55]);
}
