use inuit::{Host, tap_line};
use inuit_abi::*;
use serde_json::Value;

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const LINKS: &str = r#"{"version":7,"root":[{"kind":"text",
    "style":{"id":"route","width":128,"fontSize":16,"lineHeight":20},"parts":[
    {"kind":"literal","value":"See "},
    {"kind":"expr","value":"a","link":"one","onClick":"/one"},
    {"kind":"expr","value":"b","link":"two","onClick":"/two"}]}]}"#;
const DATA: &[u8] = br#"{"a":"East","b":"West"}"#;

fn request(ir: &str, context: &[u8], scratch: &mut [u8]) -> RenderRequest {
    RenderRequest {
        view_ir: ir.as_ptr(),
        view_ir_len: ir.len() as u32,
        context: context.as_ptr(),
        context_len: context.len() as u32,
        width: 160.,
        height: 120.,
        scale: 1.,
        font: FONT.as_ptr(),
        font_len: FONT.len() as u32,
        font_index: 0,
        scratch: scratch.as_mut_ptr(),
        scratch_len: scratch.len() as u32,
        pixels: core::ptr::null_mut(),
        stride: 0,
    }
}

fn text(req: &RenderRequest, out: &ActionReport, offset: u32, len: u32) -> String {
    let end = offset.checked_add(len).unwrap();
    assert!(end <= out.used && out.used <= req.scratch_len);
    // SAFETY: the absolute scratch range was checked and the caller owns it.
    let bytes = unsafe { core::slice::from_raw_parts(req.scratch.add(offset as usize), len as usize) };
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn matches_host(req: &RenderRequest, frame: &inuit::Frame<'_>, x: f32, y: f32) -> Value {
    let expected = tap_line(frame, x, y, Value::Null);
    let mut out = ActionReport::default();
    // SAFETY: each fixture keeps its inputs and exclusive scratch alive.
    assert_eq!(unsafe { inuit_action_at(req, &mut out, &[x, y]) }, OK);
    assert_eq!((out.code, out.needed), (OK, 0));
    assert!(out.used <= req.scratch_len);
    assert_eq!(out.handled, u32::from(expected["type"] == "event"));
    if out.handled != 0 {
        assert_eq!(
            text(req, &out, out.key_offset, out.key_len),
            expected["key"].as_str().unwrap()
        );
        assert_eq!(
            text(req, &out, out.path_offset, out.path_len),
            expected["path"].as_str().unwrap()
        );
        assert_eq!(
            text(req, &out, out.action_offset, out.action_len),
            expected["event"].as_str().unwrap()
        );
    } else {
        assert_eq!((out.key_len, out.path_len, out.action_len), (0, 0, 0));
    }
    expected
}

#[test]
fn fractional_scroll_clips_pixels_and_actions_together() {
    let ir = r##"{"version":7,"root":[
        {"kind":"scroll","axis":"column","style":{"id":"outer","width":40,"height":32,"cornerRadius":16},"children":[
            {"kind":"scroll","axis":"column","style":{"id":"inner","width":36,"height":40,"cornerRadius":18},"children":[
                {"kind":"stack","axis":"overlay","style":{"width":36,"height":56},"children":[
                    {"kind":"button","onClick":"back","style":{"width":36,"height":56,"cornerRadius":0,"backgroundColor":"#ff000080"}},
                    {"kind":"button","onClick":"front","style":{"width":36,"height":56,"cornerRadius":0,"backgroundColor":"#0000ff80"}}
                ]}
            ]},
            {"kind":"stack","axis":"column","style":{"width":36,"height":40}}
        ]}
    ]}"##;
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for scale in [1., 1.25, 2.] {
        for offset in [3.25, 7.5, 40.5] {
            let data = serde_json::json!({"inuit":{"scroll":{"screen/outer":offset,"screen/outer/inner":7.5}}}).to_string();
            let frame = host.frame(ir.as_bytes(), data.as_bytes(), 40., 32., scale).unwrap();
            for (id, scroll) in [("outer", offset), ("inner", 7.5)] {
                assert_eq!(frame.layout.nodes[frame.screen.find(id).unwrap() as usize].scroll, scroll * scale);
            }
            let width = (40. * scale) as usize;
            let mut pixels = vec![0; width * (32. * scale) as usize * 4];
            let req = RenderRequest {
                width: 40., height: 32., scale, pixels: pixels.as_mut_ptr(), stride: width as u32 * 4,
                ..request(ir, data.as_bytes(), &mut scratch)
            };
            // SAFETY: both buffers cover the scaled frame and remain live through the call.
            assert_eq!(unsafe { inuit_render(&req, &mut RenderReport::default()) }, OK);
            assert_eq!(pixels, inuit::software(&frame));
            for (i, pixel) in pixels.chunks_exact(4).enumerate() {
                let x = (i % width) as f32 + 0.5;
                let y = (i / width) as f32 + 0.5;
                // Each viewport is a capsule. Measure from its centre segment.
                let outer = (x - x.clamp(16. * scale, 24. * scale)).powi(2) + (y - 16. * scale).powi(2);
                let local = y + offset * scale;
                let inner = (x - 18. * scale).powi(2) + (local - local.clamp(18. * scale, 22. * scale)).powi(2);
                let visible = x < 36. * scale && local < 40. * scale
                    && outer <= (16. * scale).powi(2) && inner <= (18. * scale).powi(2);
                // Half-blue over half-red on the white screen, in BGRX order.
                assert_eq!(pixel, if visible { [191, 63, 127, 255] } else { [255; 4] }, "{x},{y} at {scale}x");
                let tap = matches_host(&req, &frame, x, y);
                assert_eq!(tap["event"].as_str(), visible.then_some("front"), "{x},{y} at {scale}x");
            }
        }
    }
}

#[test]
fn linked_text_and_adjacent_edges_match_host_taps_before_focus() {
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for scale in [1., 1.25, 2.] {
        let mut req = request(LINKS, DATA, &mut scratch);
        req.scale = scale;
        let frame = host
            .frame(LINKS.as_bytes(), DATA, req.width, req.height, scale)
            .unwrap();
        let laid = &frame.layout.nodes[frame.screen.find("route").unwrap() as usize];
        let (ox, oy) = laid.text_origin;
        let west = laid.cells().iter().find(|c| c.span == 2).unwrap();
        let edge = ox + west.left;
        let y = oy + (west.top + west.bottom) / 2.;
        for (x, event) in [(edge - 0.25, "/one"), (edge, "/two")] {
            let answer = matches_host(&req, &frame, x, y);
            assert_eq!(answer["event"], event);
            assert_eq!(answer["key"], if event == "/one" { "one" } else { "two" });
        }
        for x in [ox + 1., ox + laid.cells().last().unwrap().right, 150. * scale] {
            assert_eq!(matches_host(&req, &frame, x, y)["hit"], false);
        }
    }
}

#[test]
fn rotated_links_keep_shared_pivots_and_half_open_edges() {
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    let data = br#"{"a":"M","b":"M"}"#;
    for (angle, outer, inner, align, scale) in [
        (70, "origin-top-left", "origin-top-left", "start", 1.5),
        (60, "origin-center", "origin-center", "center", 1.),
        (-17, "origin-top-left", "origin-center", "center", 1.),
        (17, "origin-center", "origin-top-left", "center", 1.),
    ] {
        let ir = serde_json::json!({"version":7,"root":[
            {"kind":"button","onClick":"parent","style":{"width":48,"height":20,"padding":0,
                "marginLeft":8,"marginTop":8,"cornerRadius":0,"overflowHidden":true,
                "rotate":angle,"classes":[outer]},"children":[
                {"kind":"text","style":{"id":"row","width":48,"height":20,"fontSize":12,
                    "lineHeight":20,"textAlign":align,"rotate":-angle,"classes":[inner]},"parts":[
                    {"kind":"expr","value":"a","link":"a","onClick":"left"},
                    {"kind":"expr","value":"b","link":"b","onClick":"right"}]}
            ]}
        ]}).to_string();
        let req = RenderRequest { scale, ..request(&ir, data, &mut scratch) };
        let frame = host.frame(ir.as_bytes(), data, req.width, req.height, scale).unwrap();
        let tap = |x, y| matches_host(&req, &frame, x, y)["event"].take();
        if outer != inner {
            // Opposite turns about different pivots translate the row.
            assert_eq!(tap(32., 18.), "left", "{angle}");
        } else if align == "start" {
            assert_eq!(tap(12., 12.), "left");
            assert_eq!(tap(12.03125, 12.125), "left");
        } else {
            let row = &frame.layout.nodes[frame.screen.find("row").unwrap() as usize];
            let far = row.text_origin.0 + row.cells()[1].right;
            assert_eq!(tap(31.96875, 18.), "left");
            assert_eq!(tap(32., 18.), "right");
            assert_eq!(tap(far - 0.03125, 18.), "right");
            assert_eq!(tap(far, 18.), "parent");
        }
    }
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn overlapping_rtl_links_follow_visual_order() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let font = std::fs::read(path).unwrap();
    let mut host = Host::new(font.clone(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for (a, b, x, expected) in [
        ("א", "i.", 16.5, "/two"), ("א.", "i", 16., "/two"),
        ("אA.", ",", 12., "/one"), ("א1.", "1", 8.5, "/one"), ("א1.", "1", 8.75, "/two"),
    ] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"text",
            "style":{"width":20,"fontSize":12,"lineHeight":16,"letterSpacing":-4},"parts":[
            {"kind":"literal","value":a,"link":"one","onClick":"/one"},
            {"kind":"literal","value":b,"link":"two","onClick":"/two"}]}]}).to_string();
        let req = RenderRequest { font: font.as_ptr(), font_len: font.len() as u32, ..request(&ir, b"{}", &mut scratch) };
        let frame = host.frame(ir.as_bytes(), b"{}", req.width, req.height, 1.).unwrap();
        assert_eq!(matches_host(&req, &frame, x, 8.)["event"], expected);
    }
}

#[test]
fn backwards_tracking_preserves_link_edges_and_excludes_the_marker() {
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for (tail, width, clamp) in [("i", 12, 0), ("Wide", 18, 1), (" Wi", 12, 2)] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"text",
            "style":{"width":width,"fontSize":20,"letterSpacing":-5,"lineClamp":clamp},"parts":[
            {"kind":"literal","value":"a.","link":"one","onClick":"/one"},
            {"kind":"literal","value":tail,"link":"two","onClick":"/two"}]}]}).to_string();
        let req = request(&ir, b"{}", &mut scratch);
        let frame = host.frame(ir.as_bytes(), b"{}", req.width, req.height, 1.).unwrap();
        let laid = frame.layout.nodes[1].text.unwrap();
        if clamp == 1 {
            let marker = laid.glyphs.last().unwrap().x;
            assert_eq!(matches_host(&req, &frame, marker - 0.01, 13.)["event"], "/one");
            assert_eq!(matches_host(&req, &frame, marker, 13.)["hit"], false);
            continue;
        }
        let edge = laid.cells[0].right;
        assert!(laid.cells[1].right < edge);
        assert_eq!(matches_host(&req, &frame, 6., 13.)["event"], "/one");
        assert_eq!(matches_host(&req, &frame, edge, 13.)["event"], "/two");
        assert_eq!(matches_host(&req, &frame, laid.cells[2].right, 13.)["hit"], false);
        if clamp == 2 {
            assert_eq!(laid.lines, 2);
            assert_eq!(matches_host(&req, &frame, 6., 39.)["hit"], false);
        }
    }
}

#[test]
fn hidden_leading_blanks_do_not_activate_a_link_when_the_marker_cannot_fit() {
    let ir = r#"{"version":7,"root":[{"kind":"text","style":{"width":10,"fontSize":20,"lineClamp":1},"parts":[
        {"kind":"expr","value":"a","link":"one","onClick":"/one"},
        {"kind":"literal","value":"Wide"}]}]}"#;
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for data in [r#"{"a":" "}"#, r#"{"a":"\t"}"#, r#"{"a":" \t"}"#] {
        let req = request(ir, data.as_bytes(), &mut scratch);
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), req.width, req.height, 1.).unwrap();
        assert!(frame.layout.nodes[1].text.unwrap().glyphs.is_empty());
        assert_eq!(matches_host(&req, &frame, 1., 10.)["hit"], false);
    }
}

#[test]
fn blank_only_link_keeps_whole_rows_before_an_empty_clamp() {
    let ir = r#"{"version":7,"root":[{"kind":"text","style":{"width":10,"fontSize":20,"lineHeight":26,"lineClamp":2},"parts":[
        {"kind":"literal","value":" \t ","link":"one","onClick":"/one"}]}]}"#;
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    let req = request(ir, b"{}", &mut scratch);
    let frame = host.frame(ir.as_bytes(), b"{}", req.width, req.height, 1.).unwrap();
    assert_eq!(matches_host(&req, &frame, 1., 13.)["event"], "/one");
    assert_eq!(matches_host(&req, &frame, 1., 39.)["hit"], false);
}

#[test]
fn clamped_link_keeps_its_blank_row_but_not_the_ellipsis() {
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let ir = r#"{"version":7,"root":[{"kind":"text","style":{"width":12,"fontSize":20,"lineClamp":3},"parts":[
        {"kind":"expr","value":"a","link":"one","onClick":"/one"},
        {"kind":"literal","value":"de"}]}]}"#;
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for data in [r#"{"a":"a  "}"#, r#"{"a":"a\t "}"#, r#"{"a":"a \t"}"#] {
        let mut req = request(ir, data.as_bytes(), &mut scratch);
        req.font = font.as_ptr();
        req.font_len = font.len() as u32;
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), req.width, req.height, 1.).unwrap();
        assert_eq!(matches_host(&req, &frame, 6., 13.)["event"], "/one");
        assert_eq!(matches_host(&req, &frame, 6., 39.)["event"], "/one");
        assert_eq!(matches_host(&req, &frame, 6., 65.)["hit"], false);
    }
}

#[test]
fn every_wrapped_link_cell_keeps_the_same_action() {
    let ir = LINKS.replace("\"width\":128", "\"width\":64");
    let data = br#"{"a":"guide to night trains across the Alps","b":""}"#;
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for scale in [1., 2.] {
        let mut req = request(&ir, data, &mut scratch);
        req.scale = scale;
        req.height = 240.;
        let frame = host.frame(ir.as_bytes(), data, req.width, req.height, scale).unwrap();
        let laid = &frame.layout.nodes[frame.screen.find("route").unwrap() as usize];
        let (ox, oy) = laid.text_origin;
        let mut rows = Vec::new();
        for cell in laid.cells().iter().filter(|c| c.span == 1 && c.right > c.left) {
            if !rows.contains(&cell.top) {
                rows.push(cell.top);
            }
            let answer = matches_host(
                &req,
                &frame,
                ox + (cell.left + cell.right) / 2.,
                oy + (cell.top + cell.bottom) / 2.,
            );
            assert_eq!(answer["event"], "/one");
            assert_eq!(answer["path"], "screen/route/one");
        }
        assert!(rows.len() >= 2);
    }
}

#[test]
fn disabled_text_and_disabled_ancestors_suppress_link_actions() {
    let disabled = LINKS.replace("\"kind\":\"text\"", "\"kind\":\"text\",\"disabled\":true");
    let boxed = format!(
        r#"{{"version":7,"root":[{{"kind":"stack","axis":"column","disabled":true,"children":{}}}]}}"#,
        serde_json::from_str::<Value>(LINKS).unwrap()["root"]
    );
    let mut scratch = vec![0; 128 * 1024];
    for ir in [&disabled, &boxed] {
        let req = request(ir, DATA, &mut scratch);
        let mut host = Host::new(FONT.to_vec(), 0).unwrap();
        let frame = host
            .frame(ir.as_bytes(), DATA, req.width, req.height, req.scale)
            .unwrap();
        let laid = &frame.layout.nodes[frame.screen.find("route").unwrap() as usize];
        let (ox, oy) = laid.text_origin;
        let cell = laid.cells().iter().find(|c| c.span == 1).unwrap();
        assert_eq!(
            matches_host(
                &req,
                &frame,
                ox + (cell.left + cell.right) / 2.,
                oy + (cell.top + cell.bottom) / 2.
            )["hit"],
            false
        );
    }
}

#[test]
fn button_children_report_the_button_action_and_identity() {
    let ir = r#"{"version":7,"root":[{"kind":"button","onClick":"open:7",
        "style":{"id":"open","width":100,"height":40,"padding":0},"children":[
        {"kind":"text","content":"Open","style":{"id":"label","fontSize":16}}]}]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let req = request(ir, b"{}", &mut scratch);
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let frame = host
        .frame(ir.as_bytes(), b"{}", req.width, req.height, req.scale)
        .unwrap();
    let child = frame.layout.nodes[frame.screen.find("label").unwrap() as usize].rect;
    let answer = matches_host(&req, &frame, child.x + child.w / 2., child.y + child.h / 2.);
    assert_eq!(
        (
            answer["key"].as_str(),
            answer["path"].as_str(),
            answer["event"].as_str()
        ),
        (Some("open"), Some("screen/open"), Some("open:7"))
    );
}

#[test]
fn viewport_edges_are_half_open_in_device_pixels() {
    let ir = r#"{"version":7,"root":[{"kind":"button","onClick":"open",
        "style":{"width":100,"height":100,"padding":0}}]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    for scale in [1., 1.25, 2.] {
        let mut req = request(ir, b"{}", &mut scratch);
        req.width = 64.;
        req.height = 32.;
        req.scale = scale;
        let frame = host.frame(ir.as_bytes(), b"{}", req.width, req.height, scale).unwrap();
        let (w, h) = (req.width * scale, req.height * scale);
        for (x, y) in [(0., 0.), (w - 0.25, h - 0.25)] {
            assert_eq!(matches_host(&req, &frame, x, y)["event"], "open");
        }
        for (x, y) in [(-0.25, 1.), (1., -0.25), (w, 1.), (1., h), (w + 1., h + 1.)] {
            assert_eq!(matches_host(&req, &frame, x, y)["hit"], false);
        }
    }
}

#[test]
fn transformed_corner_needs_room_inside_both_clips() {
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    let events = [(120, -60), (-60, 60)].map(|(parent, child)| {
        let ir = serde_json::json!({"version":7,"root":[
            {"kind":"stack","axis":"overlay","style":{"width":24,"height":24,
                "marginLeft":8,"marginTop":8,"overflowHidden":true},"children":[
                {"kind":"button","onClick":"back","style":{"width":24,"height":24,"cornerRadius":0}},
                {"kind":"stack","axis":"overlay","style":{"width":16,"height":16,
                    "overflowHidden":true,"rotate":parent,"classes":["origin-top-left"]},"children":[
                    {"kind":"button","onClick":"front","style":{"width":0.25,"height":8,"padding":0,
                        "cornerRadius":0,"rotate":child,"classes":["origin-top-left"]}}
                ]}
            ]}
        ]}).to_string();
        let req = request(&ir, b"{}", &mut scratch);
        let frame = host.frame(ir.as_bytes(), b"{}", req.width, req.height, req.scale).unwrap();
        matches_host(&req, &frame, 8., 8.)["event"].take()
    });
    // At 120° the two clips share only the pivot. The opposite turns leave
    // a quarter-pixel strip starting there, too narrow to cover a pixel centre.
    assert_eq!(events, ["back", "front"]);
}

#[test]
fn short_scratch_reports_room_and_can_be_retried() {
    let mut scratch = vec![0; 128 * 1024];
    let mut req = request(LINKS, DATA, &mut scratch);
    let mut out = ActionReport::default();
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let frame = host
        .frame(LINKS.as_bytes(), DATA, req.width, req.height, req.scale)
        .unwrap();
    let laid = &frame.layout.nodes[frame.screen.find("route").unwrap() as usize];
    let cell = laid.cells().iter().find(|c| c.span == 1).unwrap();
    let (x, y) = (
        laid.text_origin.0 + (cell.left + cell.right) / 2.,
        laid.text_origin.1 + (cell.top + cell.bottom) / 2.,
    );
    // SAFETY: all lengths below fit the original exclusive scratch allocation.
    unsafe {
        assert_eq!(inuit_action_at(&req, &mut out, &[x, y]), OK);
        assert_eq!(out.handled, 1);
        let used = out.used;
        req.scratch_len = used - 1;
        assert_eq!(inuit_action_at(&req, &mut out, &[x, y]), NO_ROOM);
        assert_eq!((out.code, out.needed, out.handled), (NO_ROOM, used, 0));
        req.scratch_len = out.needed;
        assert_eq!(inuit_action_at(&req, &mut out, &[x, y]), OK);
        assert_eq!((out.used, out.handled), (used, 1));
        assert_eq!(text(&req, &out, out.action_offset, out.action_len), "/one");
        req.scratch_len = 1;
        assert_eq!(inuit_action_at(&req, &mut out, &[x, y]), NO_ROOM);
        assert!(out.needed > 1);
        assert_eq!(out.handled, 0);
    }
}

#[test]
fn non_finite_coordinates_and_null_arguments_are_invalid() {
    assert_eq!(core::mem::size_of::<ActionReport>(), 44);
    let mut scratch = vec![0; 128 * 1024];
    let req = request(LINKS, DATA, &mut scratch);
    let mut out = ActionReport::default();
    // SAFETY: the fixture owns every non-null buffer; nulls must be rejected.
    unsafe {
        for (x, y) in [
            (f32::NAN, 1.),
            (1., f32::NAN),
            (f32::INFINITY, 1.),
            (1., f32::INFINITY),
            (f32::NEG_INFINITY, 1.),
            (1., f32::NEG_INFINITY),
        ] {
            assert_eq!(inuit_action_at(&req, &mut out, &[x, y]), INVALID);
            assert_eq!((out.code, out.handled), (INVALID, 0));
        }
        assert_eq!(inuit_action_at(core::ptr::null(), &mut out, &[1., 1.]), INVALID);
        assert_eq!(inuit_action_at(&req, core::ptr::null_mut(), &[1., 1.]), INVALID);
        assert_eq!(inuit_action_at(&req, &mut out, core::ptr::null()), INVALID);
    }
}
