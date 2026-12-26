//! Layout against the bundled Instrument Sans font.

use inuit_core::scratch::Scratch;
use inuit_core::{read_view_ir, Screen};
use inuit_layout::{layout, WarningKind};
use inuit_text::{Face, SingleFace};

type Laid = (Screen<'static>, inuit_layout::Layout<'static>);

fn leak(bytes: Vec<u8>) -> &'static mut [u8] {
    Box::leak(bytes.into_boxed_slice())
}

fn laid(ir: &str, context: &str, width: f32, height: f32) -> Laid {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Box::leak(Box::new(Face::new(font, 0, 400).unwrap()));
    let scratch = Box::leak(Box::new(Scratch::new(leak(vec![0u8; 256 * 1024]))));
    let screen = read_view_ir(leak(ir.as_bytes().to_vec()), Some(leak(context.as_bytes().to_vec())), 1.0, scratch).unwrap();
    let layout = layout(&screen, width, height, &mut SingleFace(face), scratch).unwrap();
    (screen, layout)
}

#[test]
fn caller_supplied_images_match_by_value_even_when_one_node_shares_the_name() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"start","children":[
        {"kind":"image","src":"photo"},{"kind":"image","src":"photo"}
    ]}]}"#;
    let mut bytes = [0; 32768];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, None, 1., &mut scratch).unwrap();
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let copied = screen.nodes[2].src.to_owned();
    for name in [copied.as_str(), screen.nodes[2].src] {
        let images = [inuit_core::tree::Image { name, width: 2, height: 1, pixels: &[255; 8] }];
        let view = Screen { images: &images, ..screen };
        let laid = layout(&view, 100., 40., &mut SingleFace(&face), &mut scratch).unwrap();
        assert_eq!([2, 3].map(|i| laid.nodes[i].rect.w), [2., 2.]);
    }
}

#[test]
fn uncapped_growth_preserves_proportions_at_extreme_scales() {
    for (first, second, room, widths) in [
        ("1", "2", 150., [50., 100.]),
        ("1e38", "2e38", 150., [50., 100.]),
        ("1.7014117e38", "3.4028234e38", 150., [50., 100.]),
        ("3.4028234e38", "3.4028234e38", 1., [0.5, 0.5]),
        ("1", "3", 0.5, [0.125, 0.375]),
        // One and three times the smallest positive f32.
        ("1.4e-45", "4.2e-45", 0.5, [0.125, 0.375]),
    ] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"row","children":[
            {{"kind":"spacer","style":{{"width":0,"flexGrow":{first}}}}},
            {{"kind":"spacer","style":{{"width":0,"flexGrow":{second}}}}}
        ]}}]}}"#);
        let (_, layout) = laid(&ir, "{}", room, 40.);
        let [a, b] = [2, 3].map(|i| layout.nodes[i].rect);
        assert_eq!([a.w, b.w], widths, "grow {first}:{second}");
        assert_eq!(b.x, a.w);
    }
}

fn capped_pair(axis: &str) {
    let (size, max, before, after) = if axis == "row" {
        ("width", "maxWidth", "marginLeft", "marginRight")
    } else {
        ("height", "maxHeight", "marginTop", "marginBottom")
    };
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"{axis}","spacing":10,
        "children":[
          {{"kind":"spacer","style":{{"{size}":20,"flexGrow":1,"{max}":50,"{before}":3,"{after}":7}}}},
          {{"kind":"spacer","style":{{"{size}":20,"flexGrow":1,"{before}":4,"{after}":6}}}}
        ]}}]}}"#);
    let (_, layout) = laid(&ir, "{}", 200., 200.);
    let along = |i: usize| {
        let r = layout.nodes[i].rect;
        if axis == "row" { (r.x, r.w) } else { (r.y, r.h) }
    };
    assert_eq!((along(2), along(3)), ((3., 50.), (74., 120.)));
    assert!(layout.warnings.is_empty());
}

#[test]
fn row_redistributes_capped_growth() {
    capped_pair("row");
}

#[test]
fn column_redistributes_capped_growth() {
    capped_pair("column");
}

#[test]
fn growth_freezes_in_rounds_then_shares_by_factor() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"row","children":[
        {"kind":"spacer","style":{"width":10,"flexGrow":1,"maxWidth":20}},
        {"kind":"spacer","style":{"width":10,"flexGrow":1,"maxWidth":42}},
        {"kind":"spacer","style":{"width":10,"flexGrow":2}},
        {"kind":"spacer","style":{"width":10,"flexGrow":1}},
        {"kind":"stack","axis":"column","style":{"width":15}}
    ]}]}"#;
    // Of 150 spare pixels the first child takes 10. The second now
    // reaches its cap at 32. The remaining 108 split 72:36.
    let (_, layout) = laid(ir, "{}", 205., 40.);
    assert_eq!([2, 3, 4, 5, 6].map(|i| layout.nodes[i].rect.w), [20., 42., 82., 46., 15.]);
}

#[test]
fn justification_gets_the_room_no_child_can_take() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":10,"justifyContent":"center","children":[
        {"kind":"spacer","style":{"width":10,"flexGrow":1,"maxWidth":10}},
        {"kind":"spacer","style":{"width":10,"flexGrow":1,"maxWidth":40}}
    ]}]}"#;
    let (_, layout) = laid(ir, "{}", 200., 40.);
    assert_eq!([2, 3].map(|i| layout.nodes[i].rect.x), [70., 90.]);
}

#[test]
fn grid_reserves_later_cells_before_placing_rows_and_auto_spans() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-4","grid-cols-0","grid-rows-3","gap-x-1","gap-y-2"]},
        "children":[
          {"kind":"spacer","style":{"classes":["col-span-2","col-span-0"]}},
          {"kind":"spacer","style":{"classes":["row-start-1","row-start-0"]}},
          {"kind":"spacer","style":{"classes":["col-start--3","col-end--1","row-span-2","row-start-1"]}},
          {"kind":"spacer","style":{"classes":["col-span-full","row-start-2","row-start-auto"]}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 172., 106.);
    let rect = |i: usize| {
        let r = layout.nodes[i].rect;
        (r.x, r.y, r.w, r.h)
    };
    assert_eq!(rect(2), (0., 38., 84., 30.));
    assert_eq!(rect(3), (0., 0., 40., 30.));
    assert_eq!(rect(4), (88., 0., 84., 68.));
    assert_eq!(rect(5), (0., 76., 172., 30.));
}

#[test]
fn grid_revisits_short_gaps_for_narrower_row_items() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-8","grid-rows-1"]},"children":[
          {"kind":"spacer","style":{"classes":["row-start-1","col-span-2"]}},
          {"kind":"spacer","style":{"classes":["row-start-1"]}},
          {"kind":"spacer","style":{"classes":["row-start-1","col-span-2"]}},
          {"kind":"spacer","style":{"classes":["row-start-1"]}},
          {"kind":"spacer","style":{"classes":["row-start-1","col-start-2"]}},
          {"kind":"spacer","style":{"classes":["row-start-1","col-start-4"]}},
          {"kind":"spacer","style":{"classes":["row-start--2","col-start--6"]}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 80., 20.);
    assert_eq!([2, 3, 4, 5, 6, 7, 8].map(|i| layout.nodes[i].rect.x), [40., 0., 60., 20., 10., 30., 30.]);
}

#[test]
fn grid_rechecks_reversed_reservations_across_multiple_windows() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-577","grid-rows-1"]},"children":[
          {"kind":"spacer","style":{"classes":["row-start-1","col-span-129"]}},
          {"kind":"spacer","style":{"classes":["row-start-1","col-span-128"]}},
          {"kind":"spacer","style":{"classes":["row-start-1","col-start-385","col-end-449"]}},
          {"kind":"spacer","style":{"classes":["row-start-1","col-start-193","col-end-257"]}},
          {"kind":"spacer","style":{"classes":["row-start-1","col-start-1","col-end-65"]}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 577., 10.);
    assert_eq!([2, 3].map(|i| layout.nodes[i].rect.x), [448., 64.]);
}

#[test]
fn grid_resumes_at_first_opening_then_wraps_after_a_partial_row() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-2","grid-rows-5"]},"children":[
          {"kind":"spacer"},{"kind":"spacer"},
          {"kind":"spacer","style":{"classes":["col-start-1","row-start-1","row-end-3"]}},
          {"kind":"spacer","style":{"classes":["col-start-2","row-start-1","row-end-5"]}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 40., 100.);
    for (i, y) in [(2, 40.), (3, 60.)] {
        let r = layout.nodes[i].rect;
        assert_eq!((r.x, r.y), (0., y));
    }
}

#[test]
fn grid_stretches_auto_but_only_limits_fit_to_the_cell() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-3","grid-rows-1"]},"children":[
          {"kind":"stack","axis":"row","style":{"marginLeft":2,"marginRight":5,"marginTop":3,"marginBottom":9}},
          {"kind":"stack","axis":"row","style":{"width":-2,"height":-2},"children":[
            {"kind":"spacer","style":{"width":11,"height":6}}]},
          {"kind":"spacer","style":{"width":55,"height":-1,"marginTop":40}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 120., 30.);
    for (i, expected) in [(2, (2., 3., 33., 18.)), (3, (40., 0., 11., 6.)), (4, (80., 40., 55., 0.))] {
        let r = layout.nodes[i].rect;
        assert_eq!((r.x, r.y, r.w, r.h), expected);
    }
}

#[test]
fn grid_fractions_keep_their_proportions_at_extreme_scales() {
    for tracks in ["1fr_2fr", "1e37fr_2e37fr", "1.2e38fr_2.4e38fr", "2e-38fr_4e-38fr"] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column",
            "style":{{"classes":["grid","grid-cols-[{tracks}]","grid-rows-[{tracks}]","gap-x-1","gap-y-2"]}},
            "children":[{{"kind":"spacer"}},{{"kind":"spacer","style":{{"classes":["col-start-2","row-start-2"]}}}}]}}]}}"#);
        let (_, layout) = laid(&ir, "{}", 124., 98.);
        let last = layout.nodes[3].rect;
        assert_eq!((last.x, last.y, last.w, last.h), (44., 38., 80., 60.), "{tracks}");
        assert_eq!(layout.hit(44., 38.), Some(3));

        let fit = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"overlay",
            "style":{{"width":124,"height":98}},"children":[
            {{"kind":"stack","axis":"column","style":{{"classes":["grid","grid-cols-[{tracks}]","grid-rows-[{tracks}]"]}},
             "children":[{{"kind":"spacer","style":{{"width":18,"height":12}}}}]}}
        ]}}]}}"#);
        let (_, layout) = laid(&fit, "{}", 124., 98.);
        let grid = layout.nodes[2].rect;
        assert_eq!((grid.w, grid.h), (54., 36.), "{tracks}");
    }
}

#[test]
fn constrained_stacks_use_their_visible_size_for_placement() {
    for (axis, wrap, x, y) in [("row", false, 11., 11.), ("column", false, 11., 11.), ("row", true, 11., 0.)] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"{axis}",
            "alignItems":"center","justifyContent":"center",
            "style":{{"width":100,"height":80,"maxWidth":42,"maxHeight":32,
                "overflowHidden":true,"flexWrap":{wrap}}},
            "children":[{{"kind":"spacer","style":{{"width":12,"minWidth":20,"height":18,"maxHeight":10}}}}]}},
            {{"kind":"spacer","style":{{"height":8}}}}]}}"#);
        let (_, layout) = laid(&ir, "{}", 100., 100.);
        let child = layout.nodes[3].rect;
        assert_eq!((child.x, child.y), (x, y), "{axis}, wrap={wrap}");
        assert_eq!(layout.hit(x + 1., y + 1.), Some(3));
        assert_eq!(layout.nodes[2].rect.y, 32.);
    }
}

#[test]
fn clipped_stacks_confine_children_to_the_final_box() {
    for wrap in [false, true] {
        let row = format!(r#"{{"kind":"stack","axis":"row",
            "style":{{"width":100,"height":80,"maxWidth":42,"maxHeight":32,
                "overflowHidden":true,"flexWrap":{wrap}}},
            "children":[{{"kind":"spacer","style":{{"width":80,"height":60}}}}]}}"#);
        let ir = format!(r#"{{"version":7,"root":[{row}]}}"#);
        let (_, layout) = laid(&ir, "{}", 100., 80.);
        let viewport = layout.nodes[1].rect;
        assert_eq!((viewport.w, viewport.h), (42., 32.));
        assert_eq!(layout.nodes[2].clip, Some(viewport), "wrap={wrap}");
        assert_eq!(layout.hit(41., 31.), Some(2));
        assert_eq!(layout.hit(42., 31.), Some(0));
        assert_eq!(layout.hit(41., 32.), Some(0));

        let scroll = format!(r#"{{"version":7,"root":[{{"kind":"scroll","axis":"column",
            "style":{{"id":"port","width":57,"height":40}},
            "children":[{row},{{"kind":"spacer","style":{{"height":100}}}}]}}]}}"#);
        for offset in [13, 32, 55] {
            let context = format!(r#"{{"inuit":{{"scroll":{{"screen/port":{offset}}}}}}}"#);
            let (_, moved) = laid(&scroll, &context, 100., 80.);
            assert_eq!(moved.nodes[1].scroll, offset as f32);
            assert_eq!(moved.nodes[4].clip, moved.nodes[2].clip, "wrap={wrap}, offset={offset}");
        }
    }
}

#[test]
fn grid_auto_tracks_use_constrained_sizes_before_margins_and_gaps() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-[auto_1fr]","grid-rows-[auto_1fr]","gap-x-1","gap-y-2"]},
        "children":[
          {"kind":"spacer","style":{"width":60,"maxWidth":20,"height":10,"minHeight":24,
            "marginRight":3,"marginBottom":2}},
          {"kind":"spacer","style":{"classes":["col-start-2","row-start-2"]}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 100., 80.);
    let next = layout.nodes[3].rect;
    assert_eq!((next.x, next.y, next.w, next.h), (27., 34., 73., 46.));
    assert_eq!(layout.hit(27., 34.), Some(3));
    assert_eq!(layout.hit(68., 33.), Some(1));
}

#[test]
fn grid_scroll_uses_its_axis_and_clamped_viewport() {
    for (axis, max, origin) in [("row", 52., (-50., 2.)), ("column", 22., (2., -20.))] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"scroll","axis":"{axis}",
            "style":{{"id":"tiles","width":100,"height":80,"maxWidth":42,"maxHeight":32,"padding":2,
                "classes":["grid","grid-cols-[60px_30px]","grid-rows-[50px]"]}},
            "children":[{{"kind":"spacer"}},{{"kind":"spacer"}}]}}]}}"#);
        let (_, layout) = laid(&ir, r#"{"inuit":{"scroll":{"screen/tiles":200}}}"#, 100., 80.);
        let viewport = layout.nodes[1];
        let cell = layout.nodes[2];
        assert_eq!((viewport.rect.w, viewport.rect.h), (42., 32.));
        assert_eq!((viewport.scroll, viewport.scroll_max), (max, max), "{axis}");
        assert_eq!((cell.rect.x, cell.rect.y), origin);
        assert_eq!(cell.clip, Some(viewport.rect));
        assert_eq!(layout.hit(20., 10.), Some(if axis == "row" { 3 } else { 2 }));
        assert_eq!(layout.hit(44., 10.), Some(0));
    }
}

#[test]
fn grid_normalizes_reversed_equal_and_end_anchored_lines() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-4","grid-rows-3"]},"children":[
          {"kind":"spacer","style":{"classes":["col-start-4","col-end-2","row-start-1"]}},
          {"kind":"spacer","style":{"classes":["col-start-3","col-end-3","row-start-2"]}},
          {"kind":"spacer","style":{"classes":["col-span-3","col-end--1","row-start-3"]}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 160., 90.);
    for (i, x, width) in [(2, 40., 80.), (3, 80., 40.), (4, 40., 120.)] {
        let rect = layout.nodes[i].rect;
        assert_eq!((rect.x, rect.w), (x, width));
    }
}

#[test]
fn pixel_templates_still_size_implicit_tracks_from_spanning_children() {
    for (tracks, expected) in [("20px_5px", (25., 25.)), ("20px", (37., 29.)), ("20px_auto", (37., 29.))] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column","style":{{"classes":["grid","grid-cols-1"]}},
            "children":[{{"kind":"stack","axis":"column","style":{{"width":-2,"height":-2,
                "classes":["grid","grid-cols-[{tracks}]","grid-rows-[{tracks}]"]}},
                "children":[{{"kind":"spacer","style":{{"width":37,"height":29,"classes":["col-span-2","row-span-2"]}}}}]}}]}}]}}"#);
        let (_, layout) = laid(&ir, "{}", 120., 100.);
        let grid = layout.nodes[2].rect;
        let child = layout.nodes[3].rect;
        assert_eq!((grid.w, grid.h), expected, "{tracks}");
        assert_eq!((child.w, child.h), (37., 29.));
    }
}

#[test]
fn overlapping_auto_spans_share_one_base_size_in_a_nested_grid() {
    let first = r#"{"kind":"spacer","style":{"width":80,"height":120,"classes":["col-start-1","col-end-3","row-start-1","row-end-3"]}}"#;
    let second = r#"{"kind":"spacer","style":{"width":120,"height":80,"classes":["col-start-2","col-end-4","row-start-2","row-end-4"]}}"#;
    for (a, b) in [(first, second), (second, first)] {
        for (request, extra) in [(0, 0.), (190, 10.)] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"overlay","style":{{"width":240,"height":240}},"children":[
                {{"kind":"stack","axis":"column","style":{{"classes":["grid","grid-cols-[auto]","grid-rows-[auto]"]}},"children":[
                    {{"kind":"stack","axis":"column","style":{{"width":-2,"height":-2,"classes":["grid","grid-cols-[auto_auto_auto]","grid-rows-[auto_auto_auto]"]}},
                     "children":[{{"kind":"spacer","style":{{"width":{request},"height":{request},"classes":["col-start-1","col-end-4","row-start-1","row-end-4"]}}}},
                        {a},{b},{{"kind":"spacer","style":{{"classes":["col-start-2","row-start-2"]}}}}]}}
                ]}}
            ]}}]}}"#);
            let (_, layout) = laid(&ir, "{}", 240., 240.);
            // The two spans propose 40 and 60 for the middle track. The longer
            // span shares only its remaining shortfall across all three tracks.
            let extent = 160. + 3. * extra;
            for node in &layout.nodes[2..=3] {
                assert_eq!((node.rect.w, node.rect.h), (extent, extent));
            }
            let middle = layout.nodes[7].rect;
            assert_eq!((middle.x, middle.y, middle.w, middle.h), (40. + extra, 60. + extra, 60. + extra, 60. + extra));
        }
    }
}

#[test]
fn intrinsic_grid_counts_spanning_auto_content_before_sharing_the_remainder() {
    let long = r#"{"kind":"spacer","style":{"width":60,"height":60,"classes":["col-start-1","row-start-1","col-end-4","row-end-4"]}}"#;
    let short = r#"{"kind":"spacer","style":{"width":20,"height":20,"classes":["col-start-1","row-start-1","col-end-3","row-end-3"]}}"#;
    for (first, second) in [(long, short), (short, long)] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"overlay","style":{{"width":200,"height":200}},"children":[
            {{"kind":"stack","axis":"column","style":{{"classes":["grid","grid-cols-[auto_auto_1fr_1fr]","grid-rows-[auto_auto_1fr_1fr]"]}},
             "children":[{first},{second},{{"kind":"spacer","style":{{"classes":["col-start-4","row-start-4"]}}}}]}}
        ]}}]}}"#);
        let (_, layout) = laid(&ir, "{}", 200., 200.);
        // The first two tracks cover 20 points. Each fraction needs only 60 - 20.
        let grid = layout.nodes[2].rect;
        let last = layout.nodes[5].rect;
        assert_eq!((grid.w, grid.h), (100., 100.));
        assert_eq!((last.x, last.y, last.w, last.h), (60., 60., 40., 40.));
    }
}

#[test]
fn intrinsic_grid_distributes_its_minimum_inside_padding() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"classes":["grid","grid-cols-1"]},
        "children":[{"kind":"stack","axis":"column","style":{"width":-2,"height":-2,"minWidth":112,"minHeight":72,
            "padding":4,"classes":["grid","grid-cols-[1fr_3fr]","grid-rows-[auto_auto]","gap-x-1","gap-y-2"]},
            "children":[{"kind":"spacer","style":{"width":20,"height":8,"classes":["col-span-2"]}},
                        {"kind":"spacer"},{"kind":"spacer"}]}]}]}"#;
    let (_, layout) = laid(ir, "{}", 180., 120.);
    let grid = layout.nodes[2].rect;
    assert_eq!((grid.w, grid.h), (112., 72.));
    // 100 points split 1:3. Each row gains half the 48 points left after content and gap.
    let last = layout.nodes[5].rect;
    assert_eq!((last.x, last.y, last.w, last.h), (33., 44., 75., 24.));
}

#[test]
fn grid_minimum_overrides_a_smaller_maximum_for_box_and_tracks() {
    for size in [-2, -1, 64, 180] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column","style":{{"classes":["grid","grid-cols-1"]}},
            "children":[{{"kind":"stack","axis":"column","style":{{"width":{size},"height":{size},
                "minWidth":136,"maxWidth":104,"minHeight":96,"maxHeight":72,
                "paddingLeft":3,"paddingRight":9,"paddingTop":5,"paddingBottom":11,
                "classes":["grid","grid-cols-2","grid-rows-2","gap-x-1","gap-y-2"]}},
                "children":[{{"kind":"spacer","style":{{"classes":["col-start-2","row-start-2"]}}}}]}}]}}]}}"#);
        let (_, layout) = laid(&ir, "{}", 200., 160.);
        let grid = layout.nodes[2].rect;
        let cell = layout.nodes[3].rect;
        assert_eq!((grid.w, grid.h), (136., 96.));
        assert_eq!((cell.x, cell.y, cell.w, cell.h), (67., 49., 60., 36.));
    }
}

#[test]
fn grid_measures_content_rows_at_the_final_column_width() {
    let text = r#"{"kind":"text","content":"The long journey home across the frozen sea","style":{"fontSize":16}}"#;
    let grid = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column",
        "style":{{"classes":["grid","grid-cols-[32px_auto]","gap-x-2","gap-y-1"]}},
        "children":[{{"kind":"spacer"}},{text},{{"kind":"spacer","style":{{"height":14}}}}]}}]}}"#);
    let plain = format!(r#"{{"version":7,"root":[{text}]}}"#);
    for width in [89., 151.] {
        let (_, reference) = laid(&plain, "{}", width, 300.);
        let expected = reference.nodes[1].text.unwrap();
        assert!(expected.lines > 1);
        let (_, layout) = laid(&grid, "{}", width + 40., expected.height + 18.);
        let cell = layout.nodes[3];
        let actual = cell.text.unwrap();
        assert_eq!((cell.rect.x, cell.rect.w), (40., width));
        assert_eq!(actual.lines, expected.lines);
        assert_eq!(actual.glyphs, expected.glyphs);
        assert!((layout.nodes[4].rect.y - expected.height - 4.).abs() < 0.01);
    }
}

#[test]
fn grid_reuses_the_span_index_for_both_axes() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let measure = |varied: bool, capacity: usize| {
        let mut ir = String::from(r#"{"version":7,"root":[{"kind":"stack","axis":"column",
            "style":{"classes":["grid","grid-cols-[auto]","grid-rows-[auto]"]},"children":["#);
        for length in (2..=65).rev() {
            let end = if varied { length + 1 } else { 66 };
            ir.push_str(&format!(r#"{{"kind":"spacer","style":{{"width":64,"height":64,
                "classes":["col-start-{end}","col-end-1","row-start-1","row-end-{end}"]}}}},"#));
        }
        ir.push_str(r#"{"kind":"spacer","style":{"classes":["col-start-66","row-start-66"]}}]}]}"#);
        let mut input = vec![0; 512 * 1024];
        let screen = read_view_ir(ir.as_bytes(), None, 1., &mut Scratch::new(&mut input)).unwrap();
        let mut memory = vec![0; capacity];
        let mut scratch = Scratch::new(&mut memory);
        let result = layout(&screen, 130., 130., &mut SingleFace(&face), &mut scratch)?;
        if varied {
            // The shortest span takes 64 points. All 66 autos share the remaining 66.
            let last = result.nodes.last().unwrap().rect;
            assert_eq!((last.x, last.y, last.w, last.h), (129., 129., 1., 1.));
        }
        Ok::<_, inuit_core::scratch::Full>(scratch.used())
    };
    let budget = measure(false, 65536).unwrap() + 64 * 4;
    assert_eq!(measure(true, budget - 1).unwrap_err().needed, budget);
    assert_eq!(measure(true, budget).unwrap(), budget);
}

#[test]
fn repeated_grid_probes_need_only_one_column_table() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let measure = |cols: usize, capacity: usize| {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column",
            "children":[{{"kind":"stack","axis":"column","style":{{"classes":["grid","grid-cols-{cols}"]}},
            "children":[{{"kind":"spacer","style":{{"height":4}}}}]}}]}}]}}"#);
        let mut input = [0; 16384];
        let screen = read_view_ir(ir.as_bytes(), None, 1., &mut Scratch::new(&mut input)).unwrap();
        let mut memory = vec![0; capacity];
        let mut scratch = Scratch::new(&mut memory);
        let laid = layout(&screen, 4096., 100., &mut SingleFace(&face), &mut scratch)?;
        assert_eq!(laid.nodes[3].rect.w, 4096. / cols as f32);
        Ok::<_, inuit_core::scratch::Full>(scratch.used())
    };
    let budget = measure(2048, 65536).unwrap();
    assert!(budget <= measure(8, 65536).unwrap() + 32 * 8);
    assert_eq!(measure(2048, budget - 1).unwrap_err().needed, budget);
    assert_eq!(measure(2048, budget).unwrap(), budget);
}

#[test]
fn sparse_equal_tracks_keep_far_offsets_with_a_small_loan() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-65535","grid-rows-65535"]},"children":[
        {"kind":"spacer","style":{"classes":["col-start--2","row-start--2"]}},
        {"kind":"spacer","style":{"classes":["col-span-4","col-start-63","row-start-65"]}}
    ]}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut input = [0; 16384];
    let screen = read_view_ir(ir, None, 1., &mut Scratch::new(&mut input)).unwrap();
    let mut memory = vec![0; 24 * 1024];
    let result = layout(&screen, 1234.5, 678.25, &mut SingleFace(&face), &mut Scratch::new(&mut memory)).unwrap();
    let offset = |extent: f32, n| (0..n).fold(0f32, |x, _| x + extent / 65535.);
    let last = result.nodes[2].rect;
    assert_eq!((last.x, last.y), (offset(1234.5, 65534), offset(678.25, 65534)));
    let span = result.nodes[3].rect;
    assert_eq!((span.x, span.y), (offset(1234.5, 62), offset(678.25, 64)));
    assert_eq!(span.w, offset(1234.5, 65) - span.x + 1234.5 / 65535.);
}

#[test]
fn missing_grid_child_does_not_shift_implicit_rows_without_gaps() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid"]},"children":[
        {"kind":"spacer","style":{"classes":["row-start-1"]}},
        {"kind":"spacer","style":{"classes":["row-start-128"]}},
        {"kind":"spacer"},{"kind":"spacer"}]}]}"#;
    let mut input = [0; 16384];
    let mut screen = read_view_ir(ir, None, 1., &mut Scratch::new(&mut input)).unwrap();
    screen.nodes = &screen.nodes[..5];
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut memory = [0; 16384];
    let placed = layout(&screen, 2031.75, 1997.5, &mut SingleFace(&face), &mut Scratch::new(&mut memory)).unwrap();
    let row = 1997.5 / 128.;
    assert_eq!(placed.nodes[2].rect.y, 0.);
    assert_eq!(placed.nodes[3].rect.y, 127. * row);
    assert_eq!(placed.nodes[4].rect.y, row);
}

#[test]
fn missing_grid_child_does_not_add_a_leading_gap_to_sparse_tracks() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-3","gap-x-1"]},"children":[
        {"kind":"spacer","style":{"classes":["col-start-32767"]}},
        {"kind":"spacer"},{"kind":"spacer"}]}]}"#;
    let mut input = [0; 16384];
    let mut screen = read_view_ir(ir, None, 1., &mut Scratch::new(&mut input)).unwrap();
    screen.nodes = &screen.nodes[..4];
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut memory = vec![0; 512 * 1024];
    let result = layout(&screen, 120., 60., &mut SingleFace(&face), &mut Scratch::new(&mut memory));
    // The linked row preflight rejects the missing child's zero span.
    if inuit_inaug::layout().is_some() {
        assert_eq!(result.err().unwrap().needed, usize::MAX);
    } else {
        let placed = result.unwrap();
        assert_eq!(placed.nodes[2].rect.x, 32766. * 4.);
        assert_eq!(placed.nodes[3].rect.x, 0.);
    }
}

#[test]
fn sparse_implicit_tracks_preserve_the_template_and_report_short_loans() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid","grid-cols-65535"]},"children":[
        {"kind":"spacer","style":{"classes":["col-start--1"]}}]}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf"), 0, 400).unwrap();
    let mut input = [0; 16384];
    let screen = read_view_ir(ir, None, 1., &mut Scratch::new(&mut input)).unwrap();
    let measure = |capacity| {
        let mut memory = vec![0; capacity];
        let mut scratch = Scratch::new(&mut memory);
        let result = layout(&screen, 100., 50., &mut SingleFace(&face), &mut scratch)?;
        let end = (0..65535).fold(0f32, |x, _| x + 100. / 65535.);
        assert_eq!(result.nodes[2].rect.x, end);
        Ok::<_, inuit_core::scratch::Full>(scratch.used())
    };
    let budget = measure(4096).unwrap();
    assert_eq!(measure(budget - 1).unwrap_err().needed, budget);
    assert_eq!(measure(budget).unwrap(), budget);
}

#[test]
fn sparse_implicit_axes_share_empty_tracks_but_keep_both_span_edges() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"classes":["grid"]},"children":[
        {"kind":"spacer","style":{"classes":["col-start-32767","row-start-32767"]}},
        {"kind":"spacer","style":{"classes":["col-span-30000","row-span-20000","col-start-3","row-start-2"]}}
    ]}]}"#;
    let mut input = [0; 16384];
    let screen = read_view_ir(ir, None, 1., &mut Scratch::new(&mut input)).unwrap();
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut memory = [0; 4096];
    let result = layout(&screen, 1234.5, 678.25, &mut SingleFace(&face), &mut Scratch::new(&mut memory)).unwrap();
    let offset = |extent: f32, n| (0..n).fold(0f32, |x, _| x + extent / 32767.);
    let last = result.nodes[2].rect;
    assert_eq!((last.x, last.y), (offset(1234.5, 32766), offset(678.25, 32766)));
    let span = result.nodes[3].rect;
    assert_eq!((span.x, span.y), (offset(1234.5, 2), offset(678.25, 1)));
    assert_eq!(span.w, offset(1234.5, 30001) - span.x + 1234.5 / 32767.);
    assert_eq!(span.h, offset(678.25, 20000) - span.y + 678.25 / 32767.);
}

const KEYCAP: &str = r##"{"version":7,"root":[{"kind":"if","condition":"selected","thenChildren":[{"kind":"stack","axis":"row","alignItems":"center","justifyContent":"center","style":{"backgroundColor":"#e4e4e7","cornerRadius":4.0},"children":[{"kind":"text","content":"","bind":"title","style":{"fontSize":12.0,"foregroundColor":"#18181b"}}]}],"elseChildren":[{"kind":"stack","axis":"row","alignItems":"center","justifyContent":"center","style":{"backgroundColor":"#414147","cornerRadius":4.0},"children":[{"kind":"text","content":"","bind":"title","style":{"fontSize":12.0,"foregroundColor":"#ededf0"}}]}]}]}"##;

#[test]
fn the_keycap_fills_its_viewport_and_its_text_is_centred() {
    let (screen, layout) = laid(KEYCAP, r#"{"selected":true,"title":"Ctrl"}"#, 64.0, 24.0);
    assert_eq!(layout.nodes[0].rect.w, 64.0);
    let stack = layout.nodes[1].rect;
    assert_eq!((stack.x, stack.y, stack.w, stack.h), (0.0, 0.0, 64.0, 24.0));
    let text = layout.nodes[2];
    let width = text.text.unwrap().width;
    assert!(width > 18.0 && width < 30.0, "{width}");
    assert!((text.rect.x - (64.0 - width) / 2.0).abs() < 0.01, "{:?}", text.rect);
    let height = text.rect.h;
    assert!((text.rect.y - (24.0 - height) / 2.0).abs() < 0.01, "{:?}", text.rect);
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
    assert_eq!(screen.find("screen/#0"), None);
}

/// Lays out a wrapping row whose children are `children`, with nothing bound
/// to `rows`. The row has nothing to place: it fills the screen, as the one
/// view of a screen does, and it warns of nothing.
fn empty_wrapping_row(children: &str) {
    let ir = format!(r#"{{"version":7,"root":[
        {{"kind":"stack","axis":"row","style":{{"flexWrap":true}},"children":[{children}]}}
    ]}}"#);
    let (_, layout) = laid(&ir, r#"{"rows":[]}"#, 120.0, 100.0);
    assert_eq!(layout.nodes.len(), 2, "{:?}", layout.nodes);
    assert_eq!((layout.nodes[1].rect.w, layout.nodes[1].rect.h), (120.0, 100.0));
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
}

#[test]
fn wrapped_rows_fit_the_same_arena_with_one_break_record_per_line() {
    let children = [r#"{"kind":"spacer","style":{"width":12.125,"height":6.375}}"#; 65].join(",");
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"row","spacing":0.25,
        "style":{{"flexWrap":true}},"children":[{children}]}}]}}"#);
    let mut input = vec![0; 512 * 1024];
    let screen = read_view_ir(ir.as_bytes(), None, 1., &mut Scratch::new(&mut input)).unwrap();
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut memory = vec![0; 65536];
    let mut scratch = Scratch::new(&mut memory);
    let wide = layout(&screen, 1000., 500., &mut SingleFace(&face), &mut scratch).unwrap();
    assert_eq!(wide.nodes.last().unwrap().rect.y, 0.);
    let budget = scratch.used() + 2048;
    let mut narrow = Scratch::new(&mut memory[..budget]);
    let placed = layout(&screen, 16., 500., &mut SingleFace(&face), &mut narrow).unwrap();
    assert_eq!(placed.nodes.last().unwrap().rect.y, 64. * (6.375 + 0.25));
    let used = narrow.used();
    let mut exact = Scratch::new(&mut memory[..used]);
    layout(&screen, 16., 500., &mut SingleFace(&face), &mut exact).unwrap();
    let mut short = Scratch::new(&mut memory[..used - 1]);
    assert_eq!(layout(&screen, 16., 500., &mut SingleFace(&face), &mut short).err().unwrap().needed, used);
}

#[test]
fn wrapped_auto_width_keeps_the_fractional_break_and_inner_width() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":0.1,
        "style":{"flexWrap":true},"children":[
            {"kind":"spacer","style":{"width":0.1,"height":2}},
            {"kind":"stack","axis":"row","style":{"height":2,"marginLeft":0.125},
             "children":[{"kind":"spacer","style":{"width":0.375,"height":1}}]}
    ]}]}"#;
    // The width offered to the row plus its tolerance rounds to exactly
    // (0.1 + 0.1) + 0.5. Grouping the last two terms would move the child.
    for (room, y) in [(0.69f32, 0.), (0.69f32.next_down(), 2.1)] {
        let (_, layout) = laid(ir, "{}", room, 10.);
        let child = layout.nodes[3].rect;
        assert_eq!((child.w, child.y), (0.375, y));
    }
}

#[test]
fn wrapped_rows_recompute_growth_after_the_parent_shrinks_them() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"row","children":[
        {"kind":"stack","axis":"row","style":{"flexWrap":true,"flexShrink":1},"children":[
            {"kind":"spacer","style":{"width":10,"height":10,"flexGrow":1}},
            {"kind":"spacer","style":{"width":20,"height":10}}
        ]},
        {"kind":"spacer","style":{"width":40,"height":10}}
    ]}]}"#;
    let (_, layout) = laid(ir, "{}", 100., 40.);
    let rect = |i: usize| layout.nodes[i].rect;
    assert_eq!((rect(2).w, rect(4).w, rect(5).x, rect(5).y), (60., 40., 40., 0.));
}

#[test]
fn wrapped_rows_keep_asymmetric_margins_when_aligning_each_line() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"center",
        "style":{"flexWrap":true},"children":[
          {"kind":"button","style":{"width":40,"height":40}},
          {"kind":"button","style":{"width":20,"height":10,"marginTop":3,"marginBottom":7,"marginLeft":2,"marginRight":8}},
          {"kind":"button","style":{"width":40,"height":30}},
          {"kind":"button","style":{"width":30,"height":10,"alignSelf":"end","marginBottom":4}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 70., 100.);
    let rect = |i: usize| layout.nodes[i].rect;
    assert_eq!((rect(3).x, rect(3).y), (42., 13.));
    assert_eq!((rect(4).x, rect(4).y), (0., 40.));
    assert_eq!((rect(5).x, rect(5).y), (40., 56.));
    assert_eq!([rect(2).h, rect(3).h, rect(4).h, rect(5).h], [40., 10., 30., 10.]);
}

#[test]
fn wrapped_rows_fit_their_lines_inside_limits() {
    for (limits, width, height) in [
        (r#""maxWidth":110"#, 94., 45.),
        (r#""minWidth":100,"maxWidth":110,"minHeight":50"#, 100., 50.),
        (r#""maxWidth":94,"maxHeight":40"#, 94., 40.),
        (r#""width":-1,"maxWidth":110,"height":-1"#, 110., 90.),
    ] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"row","alignItems":"start","children":[
          {{"kind":"stack","axis":"row","justifyContent":"end","style":{{"flexWrap":true,"padding":3,
            "classes":["gap-x-2","gap-y-1"],{limits}}},"children":[
            {{"kind":"stack","axis":"row","style":{{"width":20,"minWidth":40,"height":12,"marginLeft":2,"marginRight":4,"marginBottom":4}}}},
            {{"kind":"stack","axis":"row","style":{{"width":60,"maxWidth":30,"height":10,"marginRight":4}}}},
            {{"kind":"stack","axis":"row","style":{{"width":34,"height":14,"marginRight":2,"marginTop":5}}}}
          ]}}
        ]}}]}}"#);
        let (_, layout) = laid(&ir, "{}", 130., 90.);
        let rect = |i: usize| layout.nodes[i].rect;
        // The first line takes 46 + 8 + 34. The two lines take 16 + 4 + 19.
        assert_eq!((rect(2).w, rect(2).h), (width, height), "{limits}");
        assert_eq!((rect(3).x, rect(3).w), (width - 89., 40.));
        assert_eq!((rect(4).x, rect(4).w), (width - 37., 30.));
        assert_eq!((rect(5).x, rect(5).y), (width - 39., 28.));
    }
}

#[test]
fn wrapping_uses_the_rows_own_width_bounds_and_reserves_margins() {
    for (parent, bounds) in [
        (r#""kind":"stack","axis":"column""#, r#""minWidth":100"#),
        (r#""kind":"scroll","axis":"row""#, r#""maxWidth":100"#),
    ] {
        let ir = format!(r#"{{"version":7,"root":[{{{parent},"alignItems":"start","children":[
          {{"kind":"stack","axis":"row","spacing":4,"style":{{"flexWrap":true,{bounds}}},"children":[
            {{"kind":"stack","axis":"row","style":{{"width":48,"height":12}}}},
            {{"kind":"stack","axis":"row","style":{{"width":48,"height":10}}}},
            {{"kind":"stack","axis":"row","style":{{"width":-1,"height":14,"marginLeft":3,"marginRight":7}}}}
          ]}}
        ]}}]}}"#);
        let (_, layout) = laid(&ir, "{}", 80., 90.);
        let rect = |i: usize| layout.nodes[i].rect;
        assert_eq!((rect(2).w, rect(2).h), (100., 30.), "{parent}");
        assert_eq!((rect(4).x, rect(4).y), (52., 0.));
        assert_eq!((rect(5).x, rect(5).y, rect(5).w), (3., 16., 90.));
    }
}

#[test]
fn wrapped_stretch_only_expands_automatic_heights() {
    let ir = r#"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"stretch",
        "style":{"flexWrap":true},"children":[
          {"kind":"stack","axis":"row","style":{"width":30,"height":20}},
          {"kind":"stack","axis":"row","style":{"width":30,"height":8}},
          {"kind":"stack","axis":"row","style":{"width":30,"marginTop":2,"marginBottom":3}},
          {"kind":"stack","axis":"row","style":{"width":30,"height":11,"alignSelf":"start"}}
        ]}]}"#;
    let (_, layout) = laid(ir, "{}", 90., 100.);
    let rect = |i: usize| layout.nodes[i].rect;
    assert_eq!([rect(2).h, rect(3).h, rect(4).h, rect(5).h], [20., 8., 15., 11.]);
    assert_eq!(rect(5).y, 20.);
}

#[test]
fn a_wrapping_row_with_no_children_draws_nothing() {
    empty_wrapping_row("");
}

#[test]
fn a_wrapping_row_whose_loop_has_no_rows_draws_nothing() {
    empty_wrapping_row(r#"{"kind":"forEach","bind":"rows","itemBody":[{"kind":"text","content":"item"}]}"#);
}

#[test]
fn a_sole_view_that_grows_takes_the_screen_once() {
    // A screen gives its one view the whole screen when the view does not
    // name its own size. The view also grows, which must not give it the
    // room a second time.
    let ir = r#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"flexGrow":1},"children":[
            {"kind":"stack","axis":"column","style":{"height":20}}
        ]}
    ]}"#;
    let (_, layout) = laid(ir, "{}", 120.0, 100.0);
    assert_eq!(layout.nodes[1].rect.h, 100.0);
}

#[test]
fn a_column_stacks_stretched_children_with_a_gap() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"column","spacing":8.0,"style":{"padding":20.0},"children":[{"kind":"text","content":"One"},{"kind":"text","content":"Two"}]}]}"##;
    let (_, layout) = laid(ir, "{}", 390.0, 200.0);
    let first = layout.nodes[2].rect;
    let second = layout.nodes[3].rect;
    assert_eq!((first.x, first.w), (20.0, 350.0));
    assert_eq!((second.x, second.w), (20.0, 350.0));
    assert!((second.y - first.bottom() - 8.0).abs() < 0.01, "{first:?} {second:?}");
    // Instrument Sans has 970 units above the baseline and 250 below per em.
    assert!((first.h - 17.0 * 1.22).abs() < 0.01, "{first:?}");
}

#[test]
fn a_spacer_pushes_the_tag_to_the_right_edge_of_a_row() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":12.0,"style":{"padding":16.0},"children":[{"kind":"text","content":"Lake trail"},{"kind":"spacer"},{"kind":"text","content":"day_hike"}]}]}"##;
    let (_, layout) = laid(ir, "{}", 350.0, 60.0);
    let label = layout.nodes[2].rect;
    let spacer = layout.nodes[3].rect;
    let tag = layout.nodes[4].rect;
    assert_eq!(label.x, 16.0);
    assert!((tag.right() - 334.0).abs() < 0.01, "{tag:?}");
    assert!((spacer.x - label.right() - 12.0).abs() < 0.01 && spacer.w > 100.0, "{spacer:?}");
}

#[test]
fn text_that_cannot_fit_is_reported_and_a_press_finds_its_button() {
    let ir = r##"{"version":7,"root":[{"kind":"button","label":"Ridge map","onClick":"choose:1","style":{"width":20.0,"height":20.0}}]}"##;
    let (screen, layout) = laid(ir, "{}", 100.0, 100.0);
    assert_eq!(layout.nodes[1].rect.w, 20.0);
    assert!(layout.warnings.iter().any(|w| w.node == 2 && w.kind == WarningKind::TextWiderThanBox), "{:?}", layout.warnings);
    let hit = layout.hit_pressable(&screen, 10.0, 10.0).unwrap();
    assert_eq!(hit, 1);
    assert_eq!(screen.node(hit).unwrap().event, "choose:1");
    assert_eq!(layout.hit(150.0, 10.0), None);
}

#[test]
fn a_box_that_cuts_its_content_off_confines_what_is_inside() {
    let ir = r##"{"version":7,"root":[{"kind":"scroll","axis":"column","style":{"height":30.0},"children":[{"kind":"text","content":"Line one"},{"kind":"text","content":"Line two"},{"kind":"text","content":"Line three"}]}]}"##;
    let (_, layout) = laid(ir, "{}", 200.0, 400.0);
    let scroll = layout.nodes[1];
    assert_eq!(scroll.rect.h, 30.0);
    assert_eq!(scroll.clip, Some(scroll.rect));
    let third = layout.nodes[4];
    assert!(third.rect.y > 30.0, "{:?}", third.rect);
    assert_eq!(third.clip, Some(scroll.rect));
    assert!(!layout.warnings.iter().any(|w| w.kind == WarningKind::Overflows), "{:?}", layout.warnings);
}

#[test]
fn retained_measurements_leave_more_scratch_for_layout() {
    use inuit_layout::{Memo, layout_cached};
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"row","children":[
        {"kind":"text","content":"One"},{"kind":"text","content":"Two words"}]}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf"), 0, 400).unwrap();
    let mut bytes = vec![0; 128 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, None, 1., &mut scratch).unwrap();
    let expected = layout(&screen, 88., 100., &mut SingleFace(&face), &mut scratch).unwrap();
    let used = |count| {
        let mut room = vec![0; 128 * 1024];
        let mut scratch = Scratch::new(&mut room);
        let mut memo = vec![Memo::default(); count];
        let actual = layout_cached(&screen, 88., 100., &mut SingleFace(&face), &mut scratch, &mut memo, &[]).unwrap();
        assert_eq!(actual, expected);
        scratch.used()
    };
    let n = screen.nodes.len();
    assert!(used(n) < used(n / 2));
    assert!(used(n / 2) < used(0));
    assert_eq!(used(n + 1), used(n));
}

#[test]
fn clipped_rows_keep_their_geometry_and_warnings_across_fractional_scrolls() {
    use inuit_layout::{Memo, layout_cached, layout_cached_borrowed};

    let row = r#"{"kind":"stack","axis":"row","style":{"height":24.3,"padding":1.1},"children":[
        {"kind":"button","label":"Ridge map","onClick":"choose:1","style":{"width":20,"height":20}},
        {"kind":"text","content":"Label","style":{"height":4}}]}"#;
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"scroll","axis":"column","style":{{"height":24}},
        "children":[{row},{row},{row},{row}]}}]}}"#);
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let mut text = SingleFace(&face);
    let mut memory = vec![0; 2 * 1024 * 1024];
    let mut scratch = Scratch::new(&mut memory);
    let screen = read_view_ir(ir.as_bytes(), None, 1., &mut scratch).unwrap();
    let mut memo = vec![Memo::default(); screen.nodes.len()];
    let mut last = layout_cached(&screen, 160., 100., &mut text, &mut scratch, &mut memo, &[]).unwrap();
    assert!(!last.warnings.is_empty());
    for scroll in [1.7, 50.2, 72.9, 0.] {
        let mut nodes = screen.nodes.to_vec();
        nodes[1].scroll = scroll;
        let moved = Screen { nodes: &nodes, ..screen };
        memo[..2].fill(Memo::default());
        let expected = layout(&moved, 160., 100., &mut text, &mut scratch).unwrap();
        let mut copied = memo.clone();
        let owned = layout_cached(&moved, 160., 100., &mut text, &mut scratch, &mut copied, last.nodes).unwrap();
        let next = layout_cached_borrowed(&moved, 160., 100., &mut text, &mut scratch, &mut memo, last.nodes).unwrap();
        assert_eq!(owned, expected);
        assert_eq!(next, expected);
        assert_eq!(next.hit_pressable(&moved, 10., 10.), expected.hit_pressable(&moved, 10., 10.));
        assert!(!memo[2].reused(), "a translated row cannot reuse draw records");
        let label = next.nodes.iter().position(|n| n.text.is_some_and(|t| !t.glyphs.is_empty())).unwrap();
        let glyphs = |frame: inuit_layout::Layout<'_>| frame.nodes[label].text.unwrap().glyphs.as_ptr();
        assert_eq!(glyphs(next), glyphs(last));
        assert_ne!(glyphs(owned), glyphs(last));
        last = next;
    }
}

#[test]
fn a_scroll_box_in_a_column_is_no_taller_than_the_room_left() {
    // A column 100 points tall holds a title of 20 points and a scroll box
    // whose rows are each 20 points tall.
    let column = |style: &str, rows: usize| {
        let rows = (0..rows).map(|_| r#"{"kind":"stack","axis":"column","style":{"height":20}}"#).collect::<Vec<_>>().join(",");
        format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column","style":{{"height":100.0}},"children":[
            {{"kind":"stack","axis":"column","style":{{"height":20}}}},
            {{"kind":"scroll","axis":"column","style":{{{style}}},"children":[{rows}]}}
        ]}}]}}"#)
    };
    // Ten rows do not fit under the title: the box is as tall as the room that
    // is left and scrolls the rest.
    let (_, layout) = laid(&column("", 10), "{}", 120.0, 100.0);
    assert_eq!((layout.nodes[3].rect.h, layout.nodes[3].scroll_max), (80.0, 120.0));
    // A box that asks for all the room of the column is as tall as the room,
    // also when its rows fit in it.
    let (_, layout) = laid(&column(r#""height":-1.0"#, 2), "{}", 120.0, 100.0);
    assert_eq!((layout.nodes[3].rect.h, layout.nodes[3].scroll_max), (80.0, 0.0));
}

#[test]
fn a_text_keeps_one_copy_of_its_glyphs_however_deep_it_lies() {
    // The same long text under the root and inside two stacks. Each stack
    // around a text measures it again, and that must not lay it out again.
    let text = "a".repeat(2000);
    let under = format!(r#"{{"version":7,"root":[{{"kind":"text","content":"{text}"}}]}}"#);
    let deep = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column","children":[{{"kind":"stack","axis":"column","children":[{{"kind":"text","content":"{text}"}}]}}]}}]}}"#);
    let used = |ir: &str| {
        let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
        let face = Box::leak(Box::new(Face::new(font, 0, 400).unwrap()));
        let scratch = Box::leak(Box::new(Scratch::new(leak(vec![0u8; 4 * 1024 * 1024]))));
        let screen = read_view_ir(leak(ir.as_bytes().to_vec()), Some(leak(b"{}".to_vec())), 1.0, scratch).unwrap();
        layout(&screen, 200.0, 400.0, &mut SingleFace(face), scratch).unwrap();
        scratch.used()
    };
    let (under, deep) = (used(&under), used(&deep));
    assert!(deep <= under + 4096, "under the root {under} bytes, inside two stacks {deep} bytes");
}

#[test]
fn clamped_blank_link_keeps_custom_measurer_stops() {
    use inuit_layout::{Memo, layout_cached};
    struct GlyphsOnly<'a>(SingleFace<'a, 'a>);
    impl inuit_text::TextMeasurer for GlyphsOnly<'_> {
        fn measure<'a>(
            &mut self, text: &str, px: f32, weight: u16, family: inuit_core::tree::Family, room: f32, scratch: &mut Scratch<'a>,
        ) -> Result<inuit_text::TextLayout<'a>, inuit_core::scratch::Full> {
            self.0.measure(text, px, weight, family, room, scratch)
        }
    }
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"text","style":{"lineClamp":1},"parts":[
        {"kind":"literal","value":" \t","link":"one","onClick":"/one"}]}]}"#;
    let mut bytes = vec![0; 128 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, None, 1., scratch).unwrap();
    let mut text = GlyphsOnly(SingleFace(&face));
    let mut memo = vec![Memo::default(); screen.nodes.len()];
    let first = layout_cached(&screen, 160., 100., &mut text, scratch, &mut memo, &[]).unwrap();
    let next = layout_cached(&screen, 160., 100., &mut text, scratch, &mut memo, first.nodes).unwrap();
    for frame in [first, next] {
        let cells = frame.nodes[1].cells();
        assert_eq!(cells.len(), 2);
        assert!(cells[0].right > 0.);
        assert_eq!(cells[1].right, 5. * cells[0].right);
    }
}

#[test]
fn path_measurement_supplies_only_missing_dimensions() {
    struct Trace;
    impl inuit_text::TextMeasurer for Trace {
        fn measure<'a>(
            &mut self, _: &str, _: f32, _: u16, _: inuit_core::tree::Family, _: f32, _: &mut Scratch<'a>,
        ) -> Result<inuit_text::TextLayout<'a>, inuit_core::scratch::Full> {
            unreachable!("the fixture has no text")
        }

        fn image_size(&mut self, name: &str) -> Option<(f32, f32)> {
            assert_eq!(name, "path:v1:M 1 2 L 3 4");
            Some((53., 29.))
        }
    }
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"start","children":[
        {"kind":"image","src":"path:v1:M 1 2 L 3 4","style":{"maxWidth":47}},
        {"kind":"image","src":"path:v1:M 1 2 L 3 4","style":{"width":17}},
        {"kind":"image","src":"path:v1:M 1 2 L 3 4","style":{"height":13}},
        {"kind":"image","src":"path:v1:M 0 0 L 1 1","style":{"width":7,"height":9}}
    ]}]}"#;
    let mut bytes = [0; 65536];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, None, 1., &mut scratch).unwrap();
    let measured = layout(&screen, 250., 100., &mut Trace, &mut scratch).unwrap();
    let rects = [2, 3, 4, 5].map(|i| measured.nodes[i].rect);
    assert_eq!(rects.map(|r| (r.x, r.w, r.h)), [(0., 47., 29.), (47., 17., 29.), (64., 53., 13.), (117., 7., 9.)]);
    let (_, plain) = laid(core::str::from_utf8(ir).unwrap(), "{}", 250., 100.);
    assert_eq!((plain.nodes[2].rect.w, plain.nodes[2].rect.h), (0., 0.));
}

#[test]
fn scroll_offsets_scale_and_clamp_without_moving_the_hit_clip() {
    struct NoText;
    impl inuit_text::TextMeasurer for NoText {
        fn measure<'a>(
            &mut self, _: &str, _: f32, _: u16, _: inuit_core::tree::Family, _: f32, _: &mut Scratch<'a>,
        ) -> Result<inuit_text::TextLayout<'a>, inuit_core::scratch::Full> {
            unreachable!("the fixture has no text")
        }
    }

    let ir = br#"{"version":7,"root":[
        {"kind":"list","spacing":2,"style":{"id":"rows","height":20},"children":[
            {"kind":"listItem","style":{"height":20}},
            {"kind":"listItem","style":{"height":20}}]},
        {"kind":"scroll","axis":"row","style":{"id":"strip","width":20,"height":20},"children":[
            {"kind":"stack","axis":"column","style":{"width":50}}]},
        {"kind":"stack","axis":"column","style":{"id":"plain","height":20},"children":[
            {"kind":"stack","axis":"column","style":{"height":50}}]}
    ]}"#;
    for (points, offset, hit) in [(-1, 0.0, 0), (10, 20.0, 1), (100, 44.0, 1)] {
        let context = format!(r#"{{"inuit":{{"scroll":{{"screen/rows":{points},"screen/strip":8,"screen/plain":8}}}}}}"#);
        let mut arena = [0; 64 * 1024];
        let mut scratch = Scratch::new(&mut arena);
        let screen = read_view_ir(ir, Some(context.as_bytes()), 2.0, &mut scratch).unwrap();
        let layout = layout(&screen, 200.0, 200.0, &mut NoText, &mut scratch).unwrap();
        let rows = layout.nodes[1];
        assert_eq!(screen.nodes[1].scroll, points as f32 * 2.0);
        assert_eq!((rows.scroll, rows.scroll_max), (offset, 44.0));
        let first = screen.nodes[1].first_child;
        assert_eq!(layout.nodes[first as usize].rect.y, -offset);
        assert_eq!(layout.nodes[first as usize + 1].clip, Some(rows.rect));
        assert_eq!(layout.hit(10.0, 30.0), Some(first + hit));
        assert_eq!(layout.hit(60.0, 50.0), Some(0), "outside both clips");
        let strip = layout.nodes[2];
        assert_eq!((strip.scroll, strip.scroll_max), (16.0, 60.0));
        assert_eq!(layout.nodes[screen.nodes[2].first_child as usize].rect.x, -16.0);
        let plain = layout.nodes[3];
        assert_eq!((plain.scroll, plain.scroll_max), (0.0, 0.0));
        assert_eq!(layout.nodes[screen.nodes[3].first_child as usize].rect.y, plain.rect.y);
    }
}

#[test]
fn text_in_a_row_wraps_to_the_room_left_in_the_row() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":8.0,"style":{"padding":10.0},"children":[{"kind":"text","content":"Favicon"},{"kind":"text","content":"A long line of text that cannot fit beside the first text and must wrap."}]}]}"##;
    let (_, layout) = laid(ir, "{}", 300.0, 200.0);
    let first = layout.nodes[2].rect;
    let second = layout.nodes[3].rect;
    assert!((first.w - 59.5).abs() < 3.0, "the first text keeps its own width: {first:?}");
    // Instrument Sans shapes the fi in the wrapped text as a ligature.
    assert!((second.w - 193.647).abs() < 0.01, "the widest line excludes the word that moved: {second:?}");
    assert!(second.w <= 280.0 - first.w - 8.0 + 0.01, "{second:?}");
    let lines = layout.nodes[3].text.map_or(0, |text| text.lines);
    assert!(lines > 1, "the second text wraps inside the row: {lines} lines");
}

#[test]
fn a_row_that_wraps_continues_on_a_second_line() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":4.0,"style":{"flexWrap":true,"padding":0.0},"children":[{"kind":"stack","axis":"column","style":{"width":120.0,"height":20.0},"children":[]},{"kind":"stack","axis":"column","style":{"width":120.0,"height":30.0},"children":[]},{"kind":"stack","axis":"column","style":{"width":100.0,"height":10.0},"children":[]}]}]}"##;
    let (_, layout) = laid(ir, "{}", 260.0, 200.0);
    assert_eq!(layout.nodes[0].rect.h, 200.0, "the screen keeps its own height");
    assert_eq!((layout.nodes[2].rect.x, layout.nodes[2].rect.y), (0.0, 0.0));
    assert_eq!((layout.nodes[3].rect.x, layout.nodes[3].rect.y), (124.0, 0.0));
    assert_eq!((layout.nodes[4].rect.x, layout.nodes[4].rect.y), (0.0, 34.0), "the third child starts the second line");
    assert!(layout.warnings.iter().all(|w| w.kind != WarningKind::Overflows), "{:?}", layout.warnings);

    for (mode, expected) in [("between", [0., 140., 0.]), ("center", [8., 132., 80.]), ("end", [16., 140., 160.])] {
        let justified = ir.replace("\"spacing\":4.0", &format!(r#""spacing":4.0,"justifyContent":"{mode}""#));
        let (_, wrapped) = laid(&justified, "{}", 260., 200.);
        assert_eq!([2, 3, 4].map(|i| wrapped.nodes[i].rect.x), expected, "{mode}");
    }
}

#[test]
fn a_pill_that_does_not_fit_moves_whole_to_the_next_line_with_its_text() {
    let pill = |label: &str| {
        format!(
            r##"{{"kind":"stack","axis":"column","alignItems":"center","style":{{"paddingHorizontal":12.0,"paddingVertical":4.0,"backgroundColor":"#e4e4e7","cornerRadius":13.0}},"children":[{{"kind":"text","content":"{label}","style":{{"fontSize":14.0}}}}]}}"##
        )
    };
    let pills = ["Alpha", "Beta", "Gamma", "A longer label", "Delta"].map(pill).join(",");
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"row","spacing":8.0,"alignItems":"center","style":{{"flexWrap":true}},"children":[{pills}]}}]}}"#);
    let (_, layout) = laid(&ir, "{}", 204.0, 400.0);
    // The nodes, in order: the screen, the row, the five pills and the text of each.
    let pill = |at: usize| layout.nodes[2 + at].rect;
    let text = |at: usize| layout.nodes[7 + at].text.unwrap();
    assert_eq!((pill(0).x, pill(0).y), (0.0, 0.0), "the first pill starts the first line");
    assert_eq!(pill(1).y, 0.0, "the second pill is on the first line");
    assert_eq!(pill(1).x, pill(0).w + 8.0);
    // The third pill does not fit on the first line: it starts the second one
    // with its own width and height, and its text on one line inside it.
    assert_eq!(pill(2).x, 0.0, "the third pill starts the second line");
    assert!(pill(2).y >= pill(0).h, "below the first line: {:?}", pill(2));
    assert_eq!(text(2).lines, 1, "its text is on one line: {:?}", text(2));
    assert!((pill(2).w - text(2).width - 24.0).abs() < 0.01, "the pill is as wide as its text and its padding: {:?} {:?}", pill(2), text(2));
    assert!((pill(2).h - text(2).height - 8.0).abs() < 0.01, "and as tall: {:?} {:?}", pill(2), text(2));
    // The fourth pill fits beside the third.
    assert_eq!(pill(3).y, pill(2).y, "the fourth pill is on the second line");
    assert_eq!(pill(3).x, pill(2).w + 8.0);
    assert_eq!(text(3).lines, 1, "{:?}", text(3));
    // The fifth does not, and starts a third line whole.
    assert!(pill(4).y >= pill(2).y + pill(2).h, "{:?}", pill(4));
    assert_eq!(text(4).lines, 1, "{:?}", text(4));
    assert!(layout.warnings.iter().all(|warning| warning.kind != WarningKind::Overflows && warning.kind != WarningKind::TextWiderThanBox), "{:?}", layout.warnings);
}

#[test]
fn a_button_beside_another_is_as_wide_as_its_label_and_fills_only_when_it_is_told_to() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"start","spacing":8.0,"children":[{"kind":"button","label":"One","style":{"padding":8.0}},{"kind":"button","label":"Two","style":{"padding":8.0}},{"kind":"button","label":"Three","style":{"padding":8.0,"width":-1.0}}]}]}"##;
    let (_, layout) = laid(ir, "{}", 300.0, 100.0);
    // The buttons come first and the labels after them, each in its own order.
    let (one, two, three) = (layout.nodes[2].rect, layout.nodes[3].rect, layout.nodes[4].rect);
    let (label_one, label_two) = (layout.nodes[7].text.unwrap(), layout.nodes[6].text.unwrap());
    assert!((one.w - (label_one.width + 16.0)).abs() < 0.5, "the first button is as wide as its label and its padding: {one:?}");
    assert!((one.h - (label_one.height + 16.0)).abs() < 0.5, "and as tall: {one:?}");
    assert!((two.x - (one.right() + 8.0)).abs() < 0.01, "the second button follows the first and is not squeezed: {two:?}");
    assert!((two.w - (label_two.width + 16.0)).abs() < 0.5, "{two:?}");
    assert!((three.x - (two.right() + 8.0)).abs() < 0.01 && (three.right() - 300.0).abs() < 0.01, "a button that asks for all the room takes what is left: {three:?}");
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
}

#[test]
fn a_button_in_a_column_hugs_its_label_unless_the_column_stretches_it() {
    let hug = r##"{"version":7,"root":[{"kind":"stack","axis":"column","alignItems":"start","children":[{"kind":"button","label":"Open","style":{"padding":8.0}}]}]}"##;
    let (_, hugged) = laid(hug, "{}", 300.0, 100.0);
    let label = hugged.nodes[3].text.unwrap().width;
    assert!((hugged.nodes[2].rect.w - (label + 16.0)).abs() < 0.5, "a column that keeps each child at its width leaves the button its label's width: {:?}", hugged.nodes[2].rect);
    let stretch = r##"{"version":7,"root":[{"kind":"stack","axis":"column","alignItems":"stretch","children":[{"kind":"button","label":"Open","style":{"padding":8.0}}]}]}"##;
    let (_, stretched) = laid(stretch, "{}", 300.0, 100.0);
    assert_eq!(stretched.nodes[2].rect.w, 300.0, "a stretched button fills the column");
    let fill = r##"{"version":7,"root":[{"kind":"stack","axis":"column","alignItems":"start","children":[{"kind":"button","label":"Open","style":{"padding":8.0,"width":-1.0}}]}]}"##;
    let (_, filled) = laid(fill, "{}", 300.0, 100.0);
    assert_eq!(filled.nodes[2].rect.w, 300.0, "a button that asks for all the room fills the column");
    for ir in [stretch, fill] {
        let inset = ir.replace(r#""padding":8.0"#, r#""padding":8.0,"marginLeft":3.5,"marginRight":11.0"#);
        let (_, layout) = laid(&inset, "{}", 300., 100.);
        let button = layout.nodes[2].rect;
        assert_eq!((button.x, button.w), (3.5, 285.5));
    }
}

#[test]
fn a_button_centres_its_label_when_it_is_told_to() {
    let ir = r##"{"version":7,"root":[{"kind":"button","justifyContent":"center","style":{"width":200.0,"height":36.0,"padding":0.0},"children":[{"kind":"text","content":"Open"}]}]}"##;
    let (_, layout) = laid(ir, "{}", 200.0, 60.0);
    let label = layout.nodes[2];
    let width = label.text.unwrap().width;
    assert!((label.rect.x - (200.0 - width) / 2.0).abs() < 0.01, "the label is centred across the button: {:?}", label.rect);
    assert!((label.rect.y - (36.0 - label.rect.h) / 2.0).abs() < 0.01, "and down it: {:?}", label.rect);
    let plain = r##"{"version":7,"root":[{"kind":"button","style":{"width":200.0,"height":36.0,"padding":0.0},"children":[{"kind":"text","content":"Open"}]}]}"##;
    let (_, layout) = laid(plain, "{}", 200.0, 60.0);
    assert_eq!(layout.nodes[2].rect.x, 0.0, "a button that is told nothing starts its content at the left");
}

#[test]
fn a_button_with_only_a_label_is_centred_as_a_native_control_centres_it() {
    let ir = r##"{"version":7,"root":[{"kind":"button","label":"Open","style":{"width":200.0,"height":36.0,"padding":0.0}}]}"##;
    let (_, layout) = laid(ir, "{}", 200.0, 60.0);
    let label = layout.nodes[2];
    let width = label.text.unwrap().width;
    assert!((label.rect.x - (200.0 - width) / 2.0).abs() < 0.01, "{:?}", label.rect);
    assert!((label.rect.y - (36.0 - label.rect.h) / 2.0).abs() < 0.01, "{:?}", label.rect);
}

#[test]
fn a_group_inside_a_row_keeps_its_own_width_and_the_tag_stays_at_the_right_edge() {
    // The row of a command: a tile, a title, the keycaps as one group, a
    // spacer and a tag at the right end.
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"center","spacing":12.0,"style":{"padding":16.0},"children":[{"kind":"stack","axis":"column","style":{"width":24.0,"height":24.0},"children":[]},{"kind":"text","content":"Edit trail"},{"kind":"stack","axis":"row","spacing":4.0,"alignItems":"center","children":[{"kind":"stack","axis":"column","style":{"width":48.0,"height":20.0},"children":[]},{"kind":"stack","axis":"column","style":{"width":48.0,"height":20.0},"children":[]},{"kind":"stack","axis":"column","style":{"width":20.0,"height":20.0},"children":[]}]},{"kind":"spacer"},{"kind":"text","content":"Map","style":{"fontSize":12.0}}]}]}"##;
    let (_, layout) = laid(ir, "{}", 360.0, 100.0);
    // The row, its tile, its title and its group come first, then the spacer,
    // the tag and the three keycaps of the group.
    let group = layout.nodes[4].rect;
    let spacer = layout.nodes[5].rect;
    let tag = layout.nodes[6].rect;
    assert!((group.w - (48.0 + 4.0 + 48.0 + 4.0 + 20.0)).abs() < 0.01, "the group is as wide as its keycaps and no wider: {group:?}");
    assert!((spacer.x - (group.right() + 12.0)).abs() < 0.01 && spacer.w > 0.0, "the spacer follows the group: {spacer:?}");
    assert!((tag.x - spacer.right() - 12.0).abs() < 0.01, "the spacer fills the room up to the tag: {spacer:?}");
    assert!((tag.right() - 344.0).abs() < 0.01, "the tag ends at the right edge of the row: {tag:?}");
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
}

#[test]
fn a_tag_with_no_room_in_a_row_moves_whole_to_its_own_line() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"center","spacing":12.0,"style":{"padding":16.0},"children":[{"kind":"text","content":"See the latest trail report"},{"kind":"spacer"},{"kind":"text","content":"read_only","style":{"fontSize":14.0}}]}]}"##;
    let (_, narrow) = laid(ir, "{}", 300.0, 100.0);
    let (label, spacer, tag) = (narrow.nodes[2], narrow.nodes[3], narrow.nodes[4]);
    assert_eq!(tag.text.unwrap().lines, 1, "the tag stays whole: {:?}", tag.text);
    assert!((tag.rect.w - tag.text.unwrap().width).abs() < 0.01, "{:?}", tag.rect);
    assert!(spacer.rect.w < 0.01, "nothing is left for the spacer: {:?}", spacer.rect);
    assert!((tag.rect.y - (label.rect.bottom() + 12.0)).abs() < 0.01, "the tag is on a line of its own under the label: {:?} {:?}", label.rect, tag.rect);
    assert!((tag.rect.x - 16.0).abs() < 0.01, "at the start of the row: {:?}", tag.rect);
    assert!(narrow.warnings.is_empty(), "{:?}", narrow.warnings);
    // Where the label leaves the tag room, the tag stays on the row, at its
    // right end.
    let (_, wide) = laid(ir, "{}", 350.0, 100.0);
    let (label, spacer, tag) = (wide.nodes[2], wide.nodes[3], wide.nodes[4]);
    let middle = |node: inuit_layout::LayoutNode<'_>| node.rect.y + node.rect.h / 2.0;
    assert!((middle(tag) - middle(label)).abs() < 0.01, "on the label's line: {:?} {:?}", label.rect, tag.rect);
    assert!(spacer.rect.w > 30.0, "{:?}", spacer.rect);
    assert!((tag.rect.right() - 334.0).abs() < 0.01, "{:?}", tag.rect);
}

#[test]
fn a_clip_that_does_not_meet_a_box_is_empty_and_not_absent() {
    // A box that cuts off its content lies outside the clip of the box that
    // cuts off its own content. Nothing of it can be drawn.
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"overflowHidden":true,"width":40.0,"height":40.0},"children":[{"kind":"stack","axis":"column","style":{"marginTop":100.0,"width":40.0,"height":40.0,"overflowHidden":true},"children":[{"kind":"text","content":"x"}]}]}]}"##;
    let (_, layout) = laid(ir, "{}", 100.0, 200.0);
    let inner = layout.nodes[2];
    let clip = inner.clip.expect("the inner box is still confined");
    assert!(clip.w <= 0.0 || clip.h <= 0.0, "the clip is empty and does not open again: {clip:?}");
    let text = layout.nodes[3];
    let clip = text.clip.expect("the text is confined too");
    assert!(clip.w <= 0.0 || clip.h <= 0.0, "nothing of the text is drawn: {clip:?}");
}

#[test]
fn an_input_places_its_caret_after_a_character_and_keeps_it_in_view() {
    let ir = r##"{"version":7,"root":[{"kind":"input","bind":"query","placeholder":"Search","style":{"width":80.0}}]}"##;
    let (_, layout) = laid(ir, r##"{"query":"files","inuit":{"fields":{"#0":{"caret":2,"anchor":0,"marked":[0,2]}}}}"##, 200.0, 60.0);
    let input = layout.nodes[1];
    let caret = input.caret.expect("the context says where the caret is");
    let width = |text: &str| laid(ir, &format!(r#"{{"query":"{text}"}}"#), 200.0, 60.0).1.nodes[1].text.unwrap().width;
    assert!((caret.anchor_x - 12.0).abs() < 0.01 && (caret.x - 12.0 - width("fi")).abs() < 0.5, "the selection starts at the padding and the caret follows the second character: {caret:?}");
    assert_eq!(caret.marked, Some((12.0, caret.x)), "the text being composed runs from the start to the caret");
    assert!((caret.top - 8.0).abs() < 0.01 && caret.bottom > caret.top, "the caret is as tall as the line: {caret:?}");
    assert!((input.text_origin.0 - 12.0).abs() < 0.01, "a text that fits is not shifted: {:?}", input.text_origin);

    // A text wider than the field is shifted so that the caret stays at its right edge.
    let (_, layout) = laid(ir, r##"{"query":"a query much longer than the field","inuit":{"fields":{"#0":{"caret":35}}}}"##, 200.0, 60.0);
    let input = layout.nodes[1];
    let caret = input.caret.unwrap();
    assert!(input.text.unwrap().width > 56.0, "the text does not fit");
    assert!((caret.x - 68.0).abs() < 0.01, "the caret is at the right edge inside the padding: {caret:?}");
    assert!(input.text_origin.0 < 12.0, "the text is shifted left to bring the caret into view: {:?}", input.text_origin);
    assert_eq!(caret.marked, None);
    let (_, layout) = laid(ir, r#"{"query":"files"}"#, 200.0, 60.0);
    assert_eq!(layout.nodes[1].caret, None, "an input without a state in the context has no caret");
}

#[test]
fn a_plain_textarea_wraps_and_scrolls_to_the_empty_last_row() {
    let ir = r#"{"version":7,"root":[{"kind":"input","bind":"notes","multiline":true,"style":{"width":90,"height":60,"fontSize":16}}]}"#;
    let (_, layout) = laid(ir, r##"{"notes":"one two three four five six\n","inuit":{"fields":{"#0":{"caret":28}}}}"##, 90., 60.);
    let field = layout.nodes[1];
    let text = field.text.unwrap();
    assert!(text.lines >= 4 && text.width <= 66.01);
    let caret = field.caret.unwrap();
    assert!(field.text_origin.1 < 0.);
    assert!((caret.x - 12.).abs() < 0.01 && (caret.bottom - 52.).abs() < 0.01, "{caret:?}");
    assert!((caret.bottom - caret.top - text.height / text.lines as f32).abs() < 0.01);
}

#[test]
fn a_child_that_grows_fills_the_room_a_later_child_leaves() {
    use inuit_core::tree::Kind;
    // A growing button contains a spacer. Its neighbour fits its label.
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":8.0,"alignItems":"center","style":{"width":300.0,"padding":0.0},"children":[{"kind":"button","style":{"padding":8.0,"flexGrow":1.0,"flexShrink":1.0},"children":[{"kind":"text","content":"Allow?","style":{"fontSize":12.0}},{"kind":"spacer"},{"kind":"text","content":"args","style":{"fontSize":12.0}}]},{"kind":"button","label":"Deny","style":{"padding":8.0}}]}]}"##;
    let (screen, layout) = laid(ir, "{}", 300.0, 100.0);
    let node = |fits: &dyn Fn(&inuit_core::Node<'_>) -> bool| screen.nodes.iter().zip(layout.nodes).find(|(node, _)| fits(node)).map(|(_, laid)| laid).unwrap();
    let width = |content: &str| node(&|node| node.text == content).text.unwrap().width;
    let allow = node(&|node| node.kind == Kind::Button && node.child_count == 3).rect;
    let deny = node(&|node| node.kind == Kind::Button && node.child_count == 1).rect;
    assert!((deny.w - width("Deny") - 16.0).abs() < 0.01, "`Deny` is as wide as its label and its padding: {deny:?}");
    assert!((deny.h - (node(&|node| node.text == "Deny").text.unwrap().height + 16.0)).abs() < 0.01, "and its label stays on one line: {deny:?}");
    assert!((deny.x - (allow.right() + 8.0)).abs() < 0.01 && (deny.right() - 300.0).abs() < 0.01, "`Deny` ends the row: {allow:?} {deny:?}");
    let spacer = node(&|node| node.kind == Kind::Spacer).rect;
    assert!((spacer.w - (300.0 - 8.0 - deny.w - 16.0 - width("Allow?") - width("args"))).abs() < 0.5, "the spacer inside the growing button takes the room it grew by: {spacer:?}");
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
}

#[test]
fn a_border_takes_room_from_its_box_and_holds_its_content_inside() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"column","alignItems":"start","style":{"padding":0.0},"children":[{"kind":"button","label":"Open","style":{"padding":11.0,"borderWidth":1.0,"borderColor":"#e4e4e7ff","classes":["border"]}},{"kind":"stack","axis":"column","alignItems":"start","style":{"width":48.0,"height":20.0,"padding":0.0,"borderWidth":1.0,"borderColor":"#e4e4e7ff"},"children":[{"kind":"stack","axis":"column","style":{"width":10.0,"height":10.0}}]}]}]}"##;
    let (_, layout) = laid(ir, "{}", 200.0, 200.0);
    // The screen, the column, the button, the box and its child come first,
    // and the label of the button after them.
    let (button, label) = (layout.nodes[2].rect, layout.nodes[5]);
    let line = label.text.unwrap().height;
    assert!((button.h - (line + 22.0 + 2.0)).abs() < 0.01, "a box as tall as its content is taller by its border: {button:?}");
    assert!((label.rect.x - 12.0).abs() < 0.01 && (label.rect.y - 12.0).abs() < 0.01, "the label starts inside the border and the padding: {:?}", label.rect);
    let (fixed, inner) = (layout.nodes[3].rect, layout.nodes[4].rect);
    assert_eq!((fixed.w, fixed.h), (48.0, 20.0), "a size the template names is kept");
    assert_eq!((inner.x - fixed.x, inner.y - fixed.y), (1.0, 1.0), "and the content of the box starts inside its border: {inner:?} in {fixed:?}");
}
