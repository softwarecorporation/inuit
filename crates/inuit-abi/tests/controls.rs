use inuit_abi::*;

const SCREEN: &str = include_str!("../../../examples/controls/controls.v7.json");
const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const CONTEXT: &[u8] = br#"{"query":"files","inuit":{"pressPath":"screen/row/open"}}"#;

fn request(ir: &str, scratch: &mut [u8]) -> RenderRequest {
    RenderRequest {
        view_ir: ir.as_ptr(),
        view_ir_len: ir.len() as u32,
        context: CONTEXT.as_ptr(),
        context_len: CONTEXT.len() as u32,
        width: 320.0,
        height: 200.0,
        scale: 2.0,
        font: FONT.as_ptr(),
        font_len: FONT.len() as u32,
        font_index: 0,
        scratch: scratch.as_mut_ptr(),
        scratch_len: scratch.len() as u32,
        pixels: core::ptr::null_mut(),
        stride: 0,
    }
}

fn read(req: &RenderRequest, focused: u32) -> (ControlExport, [ControlRecord; 3]) {
    let mut out = ControlExport::default();
    // SAFETY: the fixture owns all buffers for this call and the read below.
    assert_eq!(unsafe { inuit_controls(req, &mut out, focused) }, OK);
    assert_eq!((out.code, out.size, out.version), (OK, 44, CONTROL_VERSION));
    assert_eq!(out.records, 3);
    assert_eq!(out.record_offset + 3 * 64, out.text_offset);
    assert_eq!(out.text_offset + out.text_len, out.used);
    assert!(out.used <= req.scratch_len);
    // SAFETY: the records lie inside the working memory, which is alive and as long as its length says.
    let records = unsafe {
        req.scratch
            .add(out.record_offset as usize)
            .cast::<[ControlRecord; 3]>()
            .read_unaligned()
    };
    (out, records)
}

/// A string of a record, copied out of the block of text in the working memory.
fn text(req: &RenderRequest, out: &ControlExport, offset: u32, len: u32) -> Vec<u8> {
    // `read` has checked that the block of text ends inside the working memory.
    assert!(offset + len <= out.text_len);
    // SAFETY: the string lies inside the block of text.
    let bytes = unsafe { core::slice::from_raw_parts(req.scratch.add((out.text_offset + offset) as usize), len as usize) };
    bytes.to_vec()
}

fn step(req: &RenderRequest, current: u32, direction: u32, scope: u32) -> u32 {
    let mut out = FocusReport::default();
    // SAFETY: each caller keeps the fixture and its scratch alive.
    assert_eq!(
        unsafe { inuit_focus_next(req, &mut out, current, direction, scope) },
        OK
    );
    assert_eq!(out.handled, (out.id != 0) as u32);
    out.id
}

#[test]
fn a_control_names_its_path_its_key_its_name_and_its_action() {
    let mut scratch = vec![0; 128 * 1024];
    let req = request(SCREEN, &mut scratch);
    let (out, [open, locked, search]) = read(&req, 0);
    assert_eq!((out.record_size, open.version, locked.version, search.version), (64, 1, 1, 1));
    assert_eq!(text(&req, &out, open.path_offset, open.path_len), b"screen/row/open");
    assert_eq!(text(&req, &out, open.key_offset, open.key_len), b"open");
    // The text inside the button is trimmed and joined with one space.
    assert_eq!(text(&req, &out, open.name_offset, open.name_len), b"Open file");
    assert_eq!(text(&req, &out, open.action_offset, open.action_len), b"open");
    assert_eq!(text(&req, &out, locked.path_offset, locked.path_len), b"screen/row/locked");
    assert_eq!(text(&req, &out, locked.key_offset, locked.key_len), b"locked");
    assert_eq!(text(&req, &out, locked.name_offset, locked.name_len), b"Locked");
    assert_eq!(text(&req, &out, search.path_offset, search.path_len), b"screen/search");
    assert_eq!(text(&req, &out, search.key_offset, search.key_len), b"search");
    assert_eq!(text(&req, &out, search.name_offset, search.name_len), b"Search");
    assert_eq!((open.role, locked.role, search.role), (1, 1, 2));
    // The strings are packed in the order of the records, each after the last.
    assert_eq!((open.path_offset, locked.path_offset), (0, open.action_offset + open.action_len));
    assert_eq!(open.key_offset, open.path_offset + open.path_len);
    assert_eq!(open.name_offset, open.key_offset + open.key_len);
    assert_eq!(open.action_offset, open.name_offset + open.name_len);
    assert_eq!(search.path_offset, locked.name_offset + locked.name_len);
    assert_eq!(search.action_offset + search.action_len, out.text_len);
}

#[test]
fn moving_the_second_row_preserves_identity_and_document_order() {
    let mut scratch = vec![0; 128 * 1024];
    let req = request(SCREEN, &mut scratch);
    let (_, [open, locked, search]) = read(&req, 0);
    assert_eq!((open.flags, locked.flags, search.flags), (12, 10, 8));
    assert_eq!(locked.action_len, 0);
    assert_eq!(step(&req, 0, 0, 0), open.id);
    assert_eq!(step(&req, open.id, 0, 0), search.id);
    assert_eq!(step(&req, search.id, 1, 0), open.id);
    assert_eq!(step(&req, open.id, 0, 1), 0);
    assert_eq!(step(&req, 0, 1, 1), open.id, "the row holds the last control that can be used");
    assert_eq!(step(&req, search.id, 0, 0), 0);
    assert_eq!(step(&req, open.id, 1, 0), 0);
    let moved = SCREEN.replace("\"height\":40", "\"height\":60");
    let req = request(&moved, &mut scratch);
    let (_, records) = read(&req, search.id);
    let after = records[2];
    assert_eq!(
        (after.id, after.flags, after.y - search.y),
        (search.id, 9, 40.0)
    );
}

#[test]
fn ancestor_and_viewport_clips_limit_geometry_and_traversal() {
    let mut scratch = vec![0; 128 * 1024];
    let clipped = SCREEN.replace("\"width\":200", "\"width\":70");
    let mut req = request(&clipped, &mut scratch);
    req.height = 40.0;
    let (_, [open, locked, search]) = read(&req, 0);
    assert_eq!(open.w, 140.0);
    assert_eq!((locked.flags, search.flags, search.h), (2, 0, 0.0));
    assert_eq!(step(&req, 0, 1, 0), open.id);
    assert_eq!(step(&req, open.id, 0, 0), 0);
}

#[test]
fn reports_short_scratch_and_invalid_arguments() {
    let mut scratch = vec![0; 128 * 1024];
    let mut req = request(SCREEN, &mut scratch);
    let mut out = ControlExport::default();
    let mut focus = FocusReport::default();
    // SAFETY: only shorten the exclusive buffer; null is rejected before use.
    unsafe {
        assert_eq!(inuit_controls(&req, &mut out, 0), OK);
        req.scratch_len = out.used - 1;
        assert_eq!(inuit_controls(&req, &mut out, 0), NO_ROOM);
        assert_eq!(out.needed, req.scratch_len + 1);
        assert_eq!(inuit_focus_next(&req, &mut focus, 0, 2, 0), INVALID);
        assert_eq!(inuit_focus_next(&req, &mut focus, 0, 0, 999), INVALID);
        req.scratch_len = 1;
        assert_eq!(inuit_focus_next(&req, &mut focus, 0, 0, 0), NO_ROOM);
        assert!(focus.needed > 1);
        assert_eq!(inuit_controls(&req, core::ptr::null_mut(), 0), INVALID);
    }
}

#[test]
fn a_control_inside_a_disabled_box_is_disabled_and_the_focus_skips_it() {
    let mut scratch = vec![0; 128 * 1024];
    let boxed = SCREEN.replace("\"style\":{\"id\":\"row\",\"width\":200", "\"disabled\":true,\"style\":{\"id\":\"row\",\"width\":200");
    assert_ne!(boxed, SCREEN);
    let req = request(&boxed, &mut scratch);
    let (_, [open, locked, search]) = read(&req, 0);
    // A control cannot be used while a box above it is disabled, as when it is
    // disabled itself.
    assert_eq!((open.flags & 2, locked.flags & 2, search.flags & 2), (2, 2, 0));
    assert_eq!(open.action_len, 0, "disabled ancestors suppress descendant actions");
    let mut action = ActionReport::default();
    // SAFETY: the fixture still owns the scratch and both records are copies.
    assert_eq!(unsafe { inuit_action_at(&req, &mut action, &[open.x + open.w / 2., open.y + open.h / 2.]) }, OK);
    assert_eq!(action.handled, 0);
    // The focus moves to the first control that can be used, which is the input.
    assert_eq!(step(&req, 0, 0, 0), search.id);
    assert_eq!(step(&req, search.id, 1, 0), 0, "nothing before the input can be used");
}

#[test]
fn quarter_turn_swaps_axes_and_collapsed_controls_lose_focus() {
    let ir = r#"{"version":7,"root":[
        {"kind":"button","style":{"width":40,"height":20,"scaleY":0},"onClick":"hidden"},
        {"kind":"button","style":{"width":80,"height":40,"padding":0,"rotate":90},"onClick":"visible"},
        {"kind":"input","bind":"query","style":{"width":100,"height":32}}
    ]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let req = request(ir, &mut scratch);
    let (_, [hidden, visible, _]) = read(&req, 0);
    assert_eq!((hidden.flags & 8, hidden.w, hidden.h), (0, 0., 0.));
    assert_eq!((visible.x, visible.y, visible.w, visible.h), (40., 0., 80., 160.));
    assert_eq!(step(&req, 0, 0, 0), visible.id);
}

#[test]
fn viewport_alone_clips_host_and_guest_reader_bounds() {
    use inuit_window::Frames;
    let ir = r#"{"version":7,"root":[
        {"kind":"button","style":{"width":80,"height":40,"padding":0},"onClick":"first"},
        {"kind":"button","style":{"width":80,"height":40,"padding":0},"onClick":"second"},
        {"kind":"button","style":{"width":80,"height":40,"padding":0},"onClick":"third"}
    ]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let mut req = request(ir, &mut scratch);
    req.width = 64.;
    req.height = 54.;
    let mut live = inuit::ScreenFrames::from_ir(inuit::Host::new(FONT.to_vec(), 0).unwrap(), ir.as_bytes().to_vec(), CONTEXT).unwrap();
    for scale in [1., 1.25, 2.] {
        req.scale = scale;
        let (_, guest) = read(&req, 0);
        live.frame(req.width, req.height, scale, &[], &mut |_| {}).unwrap();
        assert_eq!(live.accessibility().len(), 3);
        for (i, expected) in [[0., 0., 64., 40.], [0., 40., 64., 14.], [0.; 4]].into_iter().enumerate() {
            let c = guest[i];
            assert_eq!([c.x, c.y, c.w, c.h].map(|v| v / scale), expected, "guest {i}");
            assert_eq!(live.accessibility()[i].rect, expected, "host {i}");
        }
    }
}

#[test]
fn ancestor_translation_brings_an_offscreen_button_into_both_readers() {
    use inuit_window::Frames;
    // The scales cancel, but their origins differ. The inner stack doubles
    // about y=60 and the outer halves about y=0, moving each row up 30.
    let ir = r#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"width":80,"height":120,"scaleY":0.5,"classes":["origin-top-left"]},"children":[
            {"kind":"stack","axis":"column","style":{"width":80,"height":120,"scaleY":2},"children":[
                {"kind":"button","style":{"width":80,"height":40,"padding":0},"onClick":"first"},
                {"kind":"button","style":{"width":80,"height":40,"padding":0},"onClick":"second"},
                {"kind":"button","style":{"width":80,"height":40,"padding":0},"onClick":"third"}
            ]}
        ]}
    ]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let mut req = request(ir, &mut scratch);
    req.height = 54.25;
    let mut live = inuit::ScreenFrames::from_ir(inuit::Host::new(FONT.to_vec(), 0).unwrap(), ir.as_bytes().to_vec(), CONTEXT).unwrap();
    for scale in [1., 1.25, 2.] {
        req.scale = scale;
        let (_, guest) = read(&req, 0);
        live.frame(req.width, req.height, scale, &[], &mut |_| {}).unwrap();
        for (i, expected) in [[0., 0., 80., 10.], [0., 10., 80., 40.], [0., 50., 80., 4.25]].into_iter().enumerate() {
            let c = guest[i];
            assert_eq!([c.x, c.y, c.w, c.h].map(|v| v / scale), expected, "guest {i}");
            assert_eq!(live.accessibility()[i].rect, expected, "host {i}");
        }
    }
}

#[test]
fn an_excluded_corner_has_no_geometry_or_focus() {
    let ir = r#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"width":100,"height":100,"cornerRadius":50,"overflowHidden":true},"children":[
            {"kind":"button","style":{"width":8,"height":8,"padding":0},"onClick":"hidden"},
            {"kind":"button","style":{"width":100,"height":24,"padding":0},"onClick":"visible"}]},
        {"kind":"input","bind":"query","style":{"width":100,"height":32}}
    ]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let req = request(ir, &mut scratch);
    let (_, [hidden, visible, _]) = read(&req, 0);
    assert_eq!((hidden.flags & 8, hidden.w, hidden.h), (0, 0., 0.));
    assert_eq!(step(&req, 0, 0, 0), visible.id);
    assert!(visible.x > 0. && visible.w < 200.);
}

#[test]
fn fractional_scroll_between_the_arcs_still_uses_pixel_centres() -> Result<(), String> {
    fn open_rect(tree: &serde_json::Value) -> Option<&serde_json::Value> {
        tree.get("accessibility")?.as_array()?.iter()
            .find(|c| c.get("path").and_then(serde_json::Value::as_str) == Some("screen/rows/#1"))?
            .get("rect")
    }

    let ir = r##"{"version":7,"root":[
        {"kind":"scroll","axis":"column","style":{"id":"rows","width":40,"height":32,"cornerRadius":6},"children":[
            {"kind":"stack","axis":"row","style":{"height":10}},
            {"kind":"button","onClick":"open","style":{"width":24,"height":6,"padding":0,"overflowHidden":true,"cornerRadius":0,"backgroundColor":"#ff0000"}},
            {"kind":"stack","axis":"row","style":{"height":30}}]}
    ]}"##;
    let data = br#"{"inuit":{"scroll":{"screen/rows":1.25}}}"#;
    let mut scratch = vec![0; 128 * 1024];
    let mut req = request(ir, &mut scratch);
    req.scale = 1.;
    req.context = data.as_ptr();
    req.context_len = data.len() as u32;
    let (_, [button]) = accessibility(&req);
    let mut host = inuit::Host::new(FONT.to_vec(), 0)?;
    let frame = host.frame(ir.as_bytes(), data, req.width, req.height, req.scale).map_err(|e| e.to_string())?;
    let pixels = inuit::software(&frame);
    for y in 8..16 {
        let at = (y * 320 + 10) * 4;
        let tap = inuit::tap_line(&frame, 10.5, y as f32 + 0.5, serde_json::Value::Null);
        let Some([green, red]) = pixels.get(at + 1..=at + 2) else { return Err(format!("missing row {y}")); };
        assert_eq!(red > green, (9..15).contains(&y), "row {y}");
        assert_eq!(tap.get("event").and_then(serde_json::Value::as_str) == Some("open"), (9..15).contains(&y));
    }
    let r = button.base;
    assert_eq!([r.x, r.y, r.w, r.h], [0., 9., 24., 6.]);
    let tree = inuit::tree_json(&frame);
    assert_eq!(open_rect(&tree), Some(&serde_json::json!([0., 9., 24., 6.])));

    // At exactly 8.5 the top pixel enters and the bottom one leaves.
    for (scroll, top) in [(1.499, 9.), (1.5, 8.), (1.501, 8.)] {
        let data = format!(r#"{{"inuit":{{"scroll":{{"screen/rows":{scroll}}}}}}}"#);
        req.context = data.as_ptr();
        req.context_len = data.len() as u32;
        for (width, height, expected) in [
            (320., 200., [0., top, 24., 6.]),
            (21.75, 14.75, [0., top, 21., 14. - top]),
        ] {
            let (_, [button]) = accessibility(&RenderRequest { width, height, ..req });
            let r = button.base;
            assert_eq!([r.x, r.y, r.w, r.h], expected, "guest {scroll} at {width}");
            let frame = host.frame(ir.as_bytes(), data.as_bytes(), width, height, 1.).map_err(|e| e.to_string())?;
            let tree = inuit::tree_json(&frame);
            assert_eq!(open_rect(&tree), Some(&serde_json::json!(expected)), "host {scroll} at {width}");
        }
    }
    Ok(())
}

#[test]
fn fractional_viewport_separates_software_pixels_from_live_centres() {
    use inuit_window::Frames;
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for turn in [0, 30] {
        let ir = r##"{"version":7,"root":[
            {"kind":"stack","axis":"column","style":{"width":28,"height":24,"cornerRadius":9,"overflowHidden":true},"children":[
                {"kind":"stack","axis":"column","style":{"width":24,"height":20,"cornerRadius":6,"overflowHidden":true,"rotate":TURN},"children":[
                    {"kind":"button","onClick":"open","style":{"width":24,"height":20,"padding":0,"cornerRadius":0,"backgroundColor":"#ff0000"}}]}]}
        ]}"##.replace("TURN", &turn.to_string());
        let mut live = inuit::ScreenFrames::from_ir(inuit::Host::new(FONT.to_vec(), 0).unwrap(), ir.as_bytes().to_vec(), CONTEXT).unwrap();
        for scale in [1., 2.] {
            for (w, h) in [
                (21.25, 14.), (21.5, 14.), (21.75, 14.),
                (21., 14.25), (21., 14.5), (21., 14.75),
                (21.25, 14.25), (21.5, 14.5), (21.75, 14.5),
                (21.75, 14.75), (22., 15.), (21.75, 14.75), (21., 14.),
            ] {
                let (width, height) = (w / scale, h / scale);
                let frame = host.frame(ir.as_bytes(), CONTEXT, width, height, scale).unwrap();
                let pixels = inuit::software(&frame);
                let (_, [button]) = accessibility(&RenderRequest { width, height, scale, ..request(&ir, &mut scratch) });
                live.frame(width, height, scale, &[], &mut |_| {}).unwrap();
                // Dropping the last row can move the left edge of a rounded clip.
                let mut painted = [22, 15, 0, 0];
                let mut active = painted;
                for y in 0..15 {
                    for x in 0..22 {
                        let at = (y * w as usize + x) * 4;
                        let red = x < w as usize && y < h as usize && pixels[at + 2] > pixels[at + 1];
                        let tap = inuit::tap_line(&frame, x as f32 + 0.5, y as f32 + 0.5, serde_json::Value::Null);
                        for (bounds, inside) in [(&mut painted, red), (&mut active, tap["event"] == "open")] {
                            if inside {
                                let [l, t, r, b] = *bounds;
                                *bounds = [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)];
                            }
                        }
                    }
                }
                let rect = |[l, t, r, b]: [usize; 4]| [l, t, r - l, b - t].map(|v| v as f32 / scale);
                let c = button.base;
                assert_eq!([c.x, c.y, c.w, c.h].map(|v| v / scale), rect(painted));
                assert_eq!(inuit::tree_json(&frame)["accessibility"][0]["rect"], serde_json::json!(rect(painted)));
                assert_eq!(live.accessibility()[0].rect, rect(active), "{turn}° {w} × {h} at {scale}×");
            }
        }
    }
}

#[test]
fn last_column_between_rounded_arcs_needs_an_eligible_centre() {
    use inuit_window::Frames;
    let ir = br#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"width":28,"height":24,"cornerRadius":4,"overflowHidden":true},"children":[
            {"kind":"button","onClick":"open","style":{"marginLeft":21,"marginTop":6,"width":0.75,"height":2,"padding":0,"cornerRadius":0}}]}
    ]}"#;
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let mut live = inuit::ScreenFrames::from_ir(inuit::Host::new(FONT.to_vec(), 0).unwrap(), ir.to_vec(), CONTEXT).unwrap();
    for width in [21.5, 21.75] {
        let frame = host.frame(ir, CONTEXT, width, 14., 1.).unwrap();
        assert_eq!(inuit::tree_json(&frame)["accessibility"][0]["rect"], serde_json::json!([0., 0., 0., 0.]));
        live.frame(width, 14., 1., &[], &mut |_| {}).unwrap();
        let tap = inuit::tap_line(&frame, 21.5, 6.5, serde_json::Value::Null);
        assert_eq!(tap["event"] == "open", width > 21.5);
        assert_eq!(live.accessibility()[0].rect, if width > 21.5 { [21., 6., 1., 2.] } else { [0.; 4] });
    }
}

#[test]
fn rounded_reader_rows_match_the_pixel_centres_inside_both_clips() {
    let ir = r#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"width":40,"height":40,"cornerRadius":20,"overflowHidden":true},"children":[
            {"kind":"stack","axis":"column","style":{"width":30,"height":30,"cornerRadius":15,"overflowHidden":true},"children":[
                {"kind":"button","style":{"width":30,"height":6,"padding":0},"onClick":"first"},
                {"kind":"button","style":{"width":30,"height":18,"padding":0},"onClick":"second"},
                {"kind":"button","style":{"width":30,"height":6,"padding":0},"onClick":"third"}]}]}
    ]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let mut req = request(ir, &mut scratch);
    for scale in [1., 1.25, 1.5, 2.] {
        req.scale = scale;
        let (_, buttons) = read(&req, 0);
        for (button, (start, end)) in buttons.into_iter().zip([(0., 6.), (6., 24.), (24., 30.)]) {
            let mut bounds = [60, 60, 0, 0];
            for y in 0..60 {
                let cy = y as f32 + 0.5;
                if !(start * scale..end * scale).contains(&cy) { continue; }
                for x in 0..60 {
                    let cx = x as f32 + 0.5;
                    if [15. * scale, 20. * scale].into_iter().all(|r| (cx - r).powi(2) + (cy - r).powi(2) <= r * r) {
                        let [l, t, r, b] = bounds;
                        bounds = [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)];
                    }
                }
            }
            let [l, t, r, b] = bounds.map(|v| v as f32);
            assert_eq!([button.x, button.y, button.w, button.h], [l, t, r - l, b - t], "scale {scale}");
        }
    }
}

fn accessibility<const N: usize>(req: &RenderRequest) -> (ControlExport, [ControlRecordV2; N]) {
    let mut out = ControlExport::default();
    // SAFETY: the caller keeps the fixture and exclusive scratch alive.
    assert_eq!(unsafe { inuit_controls(req, &mut out, ACCESSIBILITY) }, OK);
    assert_eq!((out.size, out.version, out.record_size), (44, 2, 136));
    assert_eq!(out.records as usize, N);
    assert_eq!(size_of::<ControlRecordV2>(), 136);
    assert_eq!(out.record_offset + out.records * out.record_size, out.text_offset);
    assert_eq!(out.text_offset + out.text_len, out.used);
    assert!(out.used <= req.scratch_len);
    // SAFETY: the checked record block fits in the fixture's scratch.
    let records = unsafe {
        req.scratch
            .add(out.record_offset as usize)
            .cast::<[ControlRecordV2; N]>()
            .read_unaligned()
    };
    assert!(records.iter().all(|r| r.base.version == 2));
    (out, records)
}

#[test]
fn mesh_controls_follow_visible_pixels_and_skip_a_fully_covered_object() {
    use inuit_window::{Frames, Input, Key};
    let mesh = include_str!("../../../examples/effects/mesh.v7.json");
    let rotated = mesh.replace("\"cornerRadius\":16", "\"cornerRadius\":16,\"rotate\":90");
    let tied = mesh.replace("-6,4,4,3,2,2,0,-5,4", "-3,-2,2,6,-4,4,0,5,4");
    let mut scratch = vec![0; 128 * 1024];
    // Tight device-pixel bounds of the two colours in the rendered fixture.
    for (ir, scale, expected) in [
        (mesh, 1., [[16., 22., 128., 77.], [16., 41., 128., 77.]]),
        (mesh, 2., [[33., 44., 254., 155.], [33., 81., 254., 155.]]),
        (rotated.as_str(), 1., [[51., 6., 77., 128.], [32., 6., 77., 128.]]),
        (tied.as_str(), 1., [[16., 22., 128., 96.], [0.; 4]]),
    ] {
        let mut req = request(ir, &mut scratch);
        (req.width, req.height, req.scale) = (160., 140., scale);
        let (_, records) = accessibility::<2>(&req);
        let [first, last] = records.map(|r| r.base);
        let mut live = inuit::ScreenFrames::from_ir(inuit::Host::new(FONT.to_vec(), 0).unwrap(), ir.as_bytes().to_vec(), CONTEXT).unwrap();
        live.frame(req.width, req.height, scale, &[], &mut |_| {}).unwrap();
        for (i, rect) in expected.into_iter().enumerate() {
            let c = records[i].base;
            assert_eq!([c.x, c.y, c.w, c.h], rect, "guest object {i} at {scale}x");
            assert_eq!(c.flags & 8 != 0, rect[2] != 0.);
            assert_eq!(live.accessibility()[i].rect, rect.map(|v| v / scale), "host object {i}");
        }
        let covered = expected[1] == [0.; 4];
        assert_eq!(step(&req, 0, 1, 0), if covered { first.id } else { last.id });
        assert_eq!(step(&req, first.id, 0, 0), if covered { 0 } else { last.id });
        live.frame(req.width, req.height, scale, &[Input::Key(Key::BackTab)], &mut |_| {}).unwrap();
        assert!(live.accessibility()[usize::from(!covered)].focused);
    }
}

#[test]
fn picker_readers_follow_resolved_keys_and_checked_state() {
    use inuit_window::Frames;
    let ir = inuit_crepus::lower_for_inuit(r#"picker bind=mode aria-label={title}
  span "{first}"
  option label={second}"#).unwrap();
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 256 * 1024];
    for (data, keys, selected) in [
        (r#"{"title":"Mode","first":"Dynamic","second":"Manual","mode":"dynamic"}"#, ["dynamic", "manual"], 0),
        (r#"{"title":"Mode","first":"Slow","second":"Fast / Mode!","mode":"fast_mode"}"#, ["slow", "fast_mode"], 1),
    ] {
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 320., 200., 2.).unwrap();
        let tree = inuit::tree_json(&frame);
        let entries = tree["accessibility"].as_array().unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0]["name"], "Mode");
        assert_eq!(entries[0]["role"], "radiogroup");
        let mut live = inuit::ScreenFrames::from_ir(
            inuit::Host::new(FONT.to_vec(), 0).unwrap(), ir.as_bytes().to_vec(), data.as_bytes(),
        ).unwrap();
        live.frame(320., 200., 2., &[], &mut |_| {}).unwrap();
        assert_eq!(live.accessibility()[0].name, "Mode");
        let mut req = request(&ir, &mut scratch);
        req.context = data.as_ptr();
        req.context_len = data.len() as u32;
        let (out, [group, first, second]) = accessibility::<3>(&req);
        assert_eq!(text(&req, &out, group.base.name_offset, group.base.name_len), b"Mode");
        for (i, record) in [first, second].into_iter().enumerate() {
            let base = record.base;
            assert_eq!(text(&req, &out, base.key_offset, base.key_len), keys[i].as_bytes());
            let tap = inuit::tap_line(&frame, base.x + base.w / 2., base.y + base.h / 2., serde_json::Value::Null);
            assert_eq!(tap["key"], keys[i]);
            assert_eq!(tap["event"], "mode");
            assert_eq!(entries[i + 1]["role"], "radio");
            assert_eq!(entries[i + 1]["pressed"], i == selected);
            let option = &live.accessibility()[i + 1];
            assert_eq!(option.semantics.role, "radio");
            assert_eq!(option.pressed, i == selected);
            assert_eq!(text(&req, &out, record.role_offset, record.role_len), b"radio");
            assert_eq!(record.base.flags & 4 != 0, i == selected);
        }
    }
}

#[test]
fn progress_reports_the_drawn_numbers_and_one_label_to_all_readers() {
    use inuit_window::Frames;
    let ir = inuit_crepus::lower_for_inuit(
        r#"progress value={amount + 5} max={total} label="Transfer""#,
    ).unwrap();
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for (data, value, max) in [
        (r#"{"amount":25}"#, "30", "100"),
        (r#"{"amount":"7.5","total":"20"}"#, "12.5", "20"),
        (r#"{"amount":null,"total":null}"#, "0", "100"),
        ("{}", "0", "100"),
    ] {
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 320., 200., 2.).unwrap();
        let tree = inuit::tree_json(&frame);
        let entries = tree["accessibility"].as_array().unwrap();
        assert_eq!(entries[0]["value"], value);
        assert_eq!(entries[0]["max"], max);
        assert_eq!(entries[0]["name"], "Transfer");
        assert_eq!(entries[0]["role"], "progressbar");
        assert_eq!(entries.len(), 1);

        let mut live = inuit::ScreenFrames::from_ir(
            inuit::Host::new(FONT.to_vec(), 0).unwrap(), ir.as_bytes().to_vec(), data.as_bytes(),
        ).unwrap();
        live.frame(320., 200., 2., &[], &mut |_| {}).unwrap();
        assert_eq!(live.accessibility().len(), 1);
        let bar = &live.accessibility()[0];
        assert_eq!(bar.name, "Transfer");
        assert_eq!(bar.semantics.role, "progressbar");
        assert_eq!(bar.semantics.value, value);
        assert_eq!(bar.semantics.max, max);

        let mut req = request(&ir, &mut scratch);
        req.context = data.as_ptr();
        req.context_len = data.len() as u32;
        let (out, [bar]) = accessibility::<1>(&req);
        let get = |offset, len| text(&req, &out, offset, len);
        assert_eq!(get(bar.base.name_offset, bar.base.name_len), b"Transfer");
        assert_eq!(get(bar.role_offset, bar.role_len), b"progressbar");
        assert_eq!(get(bar.value_offset, bar.value_len), value.as_bytes());
        assert_eq!(get(bar.max_offset, bar.max_len), max.as_bytes());
    }
}

#[test]
fn progress_owns_only_its_generated_caption_in_all_readers() {
    let bar = r#"{"version":7,"root":[
        {"kind":"progress","value":1,"max":2,"label":"Transfer","style":{"ariaLabel":"Download"}}
    ]}"#;
    check_readers(bar, [("progressbar", "Download")]);

    let stack = r#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"role":"progressbar","ariaLabel":"Status"},
         "children":[{"kind":"text","content":"Status"}]}
    ]}"#;
    check_readers(stack, [("progressbar", "Status"), ("text", "Status")]);
}

#[test]
fn list_metadata_reaches_host_and_guest_without_adding_focus_stops() {
    use inuit_window::Frames;
    let ir = inuit_crepus::lower_for_inuit(
        "ul required=true aria-invalid=true\n  li required=true aria-invalid={bad}\n    span\n      \"Item\"",
    ).unwrap();
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 128 * 1024];
    for bad in [false, true] {
        let data = format!(r#"{{"bad":{bad}}}"#);
        let frame = host
            .frame(ir.as_bytes(), data.as_bytes(), 320., 200., 2.)
            .unwrap();
        let tree = inuit::tree_json(&frame);
        let mut live = inuit::ScreenFrames::from_ir(
            inuit::Host::new(FONT.to_vec(), 0).unwrap(),
            ir.as_bytes().to_vec(),
            data.as_bytes(),
        )
        .unwrap();
        live.frame(320., 200., 2., &[], &mut |_| {}).unwrap();
        let mut req = request(&ir, &mut scratch);
        req.context = data.as_ptr();
        req.context_len = data.len() as u32;
        for (i, invalid) in [true, bad].into_iter().enumerate() {
            let entry = &tree["accessibility"][i];
            assert_eq!(entry["required"], true);
            assert_eq!(entry["invalid"], invalid);
            let reader = &live.accessibility()[i];
            assert_eq!(entry["path"], reader.path);
            let role = ["list", "listitem"][i];
            assert_eq!(entry["role"], role);
            assert_eq!(reader.semantics.role, role);
            assert!(reader.semantics.required);
            assert_eq!(reader.semantics.invalid, invalid);
        }
        let (out, [list, item, _]) = accessibility::<3>(&req);
        for (i, record) in [list.base, item.base].into_iter().enumerate() {
            let name = &live.accessibility()[i].name;
            assert!(name.is_empty());
            assert_eq!(tree["accessibility"][i]["name"], name.as_str());
            assert_eq!(
                text(&req, &out, record.name_offset, record.name_len),
                name.as_bytes()
            );
        }
        for (record, role, invalid) in [(list, "list", true), (item, "listitem", bad)] {
            assert_eq!(
                text(&req, &out, record.role_offset, record.role_len),
                role.as_bytes()
            );
            assert_ne!(record.base.flags & 16, 0);
            assert_eq!(record.base.flags & 32 != 0, invalid);
        }
        assert_eq!(step(&req, 0, 0, 0), 0);
    }
}

#[test]
fn list_button_has_one_named_record_in_all_readers() {
    let ir = inuit_crepus::lower_for_inuit(
        "ul\n  li\n    button @click=\"save\"\n      span\n        \"Save\"",
    )
    .unwrap();
    check_readers(&ir, [("button", "Save")]);
}

#[test]
fn nested_titles_and_buttons_keep_their_own_reader_records() {
    let ir = r#"{"version":7,"root":[
        {"kind":"button","onClick":"open","style":{"ariaLabel":"Open"},"children":[
            {"kind":"stack","axis":"column","children":[
                {"kind":"text","content":"Details"},
                {"kind":"button","onClick":"save","label":"Save"}
            ]}
        ]}
    ]}"#;
    check_readers(
        ir,
        [("button", "Open"), ("text", "Details"), ("button", "Save")],
    );
}

fn check_readers<const N: usize>(ir: &str, expected: [(&str, &str); N]) {
    check_readers_with_context(ir, CONTEXT, expected);
}

fn check_readers_with_context<const N: usize>(
    ir: &str,
    context: &[u8],
    expected: [(&str, &str); N],
) {
    use inuit_window::Frames;
    let mut scratch = vec![0; 128 * 1024];
    let req = RenderRequest {
        context: context.as_ptr(),
        context_len: context.len() as u32,
        ..request(ir, &mut scratch)
    };
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let frame = host
        .frame(ir.as_bytes(), context, req.width, req.height, req.scale)
        .unwrap();
    let tree = inuit::tree_json(&frame);
    let json: Vec<_> = tree["accessibility"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["role"].as_str().unwrap(), e["name"].as_str().unwrap()))
        .collect();
    let mut live = inuit::ScreenFrames::from_ir(
        inuit::Host::new(FONT.to_vec(), 0).unwrap(),
        ir.as_bytes().to_vec(),
        context,
    )
    .unwrap();
    live.frame(req.width, req.height, req.scale, &[], &mut |_| {})
        .unwrap();
    let host: Vec<_> = live
        .accessibility()
        .iter()
        .map(|entry| {
            let role = match entry.semantics.role.as_str() {
                "" => inuit::role_name(entry.role),
                explicit => explicit,
            };
            (role, entry.name.as_str())
        })
        .collect();
    let (out, records) = accessibility::<N>(&req);
    let get = |offset, len| String::from_utf8(text(&req, &out, offset, len)).unwrap();
    let guest = records.map(|r| {
        let role = if r.role_len == 0 {
            ["", "button", "input", "image", "text"][r.base.role as usize].to_owned()
        } else {
            get(r.role_offset, r.role_len)
        };
        (role, get(r.base.name_offset, r.base.name_len))
    });
    assert_eq!(host, expected);
    assert_eq!(json, expected);
    assert_eq!(guest, expected.map(|(r, n)| (r.to_owned(), n.to_owned())));
}

fn list_override(component: &str, case: &str) -> String {
    let dir = std::env::temp_dir().join(format!("inuit-{case}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("li.crepus"), component).unwrap();
    let file = dir.join("screen.inui");
    std::fs::write(&file, "ul\n  li").unwrap();
    let result = inuit_crepus::lower_for_inuit_at(&file);
    std::fs::remove_dir_all(dir).unwrap();
    result.unwrap()
}

#[test]
fn raw_label_group_in_all_readers() {
    let ir =
        inuit_crepus::lower_for_inuit("label for=\"qty\"\n  {\"Quantity\"}\ninput #qty bind=count")
            .unwrap();
    check_readers(
        &ir,
        [
            ("group", "Quantity"),
            ("text", "Quantity"),
            ("input", "Quantity"),
        ],
    );
}

#[test]
fn explicit_label_group_name_wins_over_child_text() {
    let ir = inuit_crepus::lower_for_inuit(
        "label for=\"qty\" aria-label=\"Amount\"\n  {\"Quantity\"}\ninput #qty bind=count",
    )
    .unwrap();
    check_readers(
        &ir,
        [
            ("group", "Amount"),
            ("text", "Quantity"),
            ("input", "Amount"),
        ],
    );
}

#[test]
fn label_group_trims_bound_names_without_changing_the_text() {
    let ir = inuit_crepus::lower_for_inuit("label for=\"qty\"\n  {caption}\ninput #qty bind=count")
        .unwrap();
    check_readers_with_context(
        &ir,
        br#"{"caption":" "}"#,
        [("group", ""), ("text", " "), ("input", "qty")],
    );
    check_readers_with_context(
        &ir,
        br#"{"caption":" Qty "}"#,
        [("group", "Qty"), ("text", " Qty "), ("input", "Qty")],
    );
}

#[test]
fn label_group_does_not_choose_between_two_text_children() {
    let ir = r#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"htmlFor":"qty"},"children":[
            {"kind":"text","content":"Order"}, {"kind":"text","content":"Quantity"}
        ]},
        {"kind":"input","style":{"id":"qty"},"bind":"count"}
    ]}"#;
    check_readers(
        ir,
        [
            ("group", ""),
            ("text", "Order"),
            ("text", "Quantity"),
            ("input", "qty"),
        ],
    );
}

#[test]
fn empty_list_labels_keep_unnamed_records_in_all_readers() {
    let ir = inuit_crepus::lower_for_inuit("ul aria-label=\"\"\n  li aria-label=\"\"").unwrap();
    check_readers(&ir, [("list", ""), ("listitem", "")]);
    let group = list_override("div aria-label=\"\"", "empty-label");
    check_readers(&group, [("group", "")]);
}

#[test]
fn named_list_override_in_all_readers() {
    let ir = list_override("div aria-label=Choices\n  span\n    \"Item\"", "named-div");
    check_readers(&ir, [("group", "Choices"), ("text", "Item")]);
}

#[test]
fn guest_keeps_inline_link_text_and_the_full_button_name() {
    let ir = inuit_crepus::lower_for_inuit(
        r#"<button onClick="open"><span>Open</span><a href="/help">Help</a></button>"#,
    )
    .unwrap();
    let mut scratch = vec![0; 128 * 1024];
    let req = request(&ir, &mut scratch);
    let (out, [button, link]) = accessibility::<2>(&req);
    let name = |r: ControlRecordV2| text(&req, &out, r.base.name_offset, r.base.name_len);
    assert_eq!(
        [button, link].map(|r| (r.base.role, r.role_len)),
        [(1, 0), (4, 0)]
    );
    assert_eq!(name(button), b"Open Help");
    assert_eq!(name(link), b"Help");
}

#[test]
fn nested_list_buttons_in_all_readers() {
    let ir = inuit_crepus::lower_for_inuit(
        r#"ul
  li
    button @click="open"
      span
        "Open"
      button @click="save"
        span
          "Save""#,
    )
    .unwrap();
    check_readers(&ir, [("button", "Open Save"), ("button", "Save")]);
}

#[test]
fn unnamed_group_does_not_borrow_its_child_name() {
    let ir = list_override("div role=group\n  span\n    \"Item\"", "group");
    check_readers(&ir, [("group", ""), ("text", "Item")]);
}

#[test]
fn list_override_keeps_button_role_in_all_readers() {
    let ir = list_override(
        "button aria-invalid=false @click=\"save\"\n  span\n    \"Save\"",
        "save",
    );
    check_readers(&ir, [("button", "Save")]);
}

#[test]
fn list_override_scroll_has_list_role_for_false_state() {
    let ir = list_override("scroll aria-label=Choices aria-invalid=false", "scroll");
    check_readers(&ir, [("list", "Choices")]);
    let plain = list_override("scroll aria-invalid=false", "plain-scroll");
    check_readers(&plain, [("list", "")]);
    let explicit = list_override("scroll aria-invalid=false role=listbox", "listbox");
    check_readers(&explicit, [("listbox", "")]);
}

#[test]
fn list_override_div_has_group_role_for_false_state() {
    let plain = list_override("div aria-invalid=false", "plain-div");
    check_readers(&plain, [("group", "")]);
    let ir = list_override("div aria-label=Choices aria-invalid=false", "div");
    check_readers(&ir, [("group", "Choices")]);
}

#[test]
fn plain_lists_leave_only_their_text_in_all_three_readers() {
    use inuit_window::Frames;
    let ir = inuit_crepus::lower_for_inuit("ul\n  li\n    span\n      \"Item\"").unwrap();
    let mut scratch = vec![0; 128 * 1024];
    let req = request(&ir, &mut scratch);
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let frame = host
        .frame(ir.as_bytes(), CONTEXT, req.width, req.height, req.scale)
        .unwrap();
    let tree = inuit::tree_json(&frame);
    assert!(
        tree["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "listItem")
    );
    assert_eq!(tree["accessibility"].as_array().unwrap().len(), 1);
    assert_eq!(tree["accessibility"][0]["name"], "Item");
    assert_eq!(tree["accessibility"][0]["role"], "text");
    let mut live = inuit::ScreenFrames::from_ir(
        inuit::Host::new(FONT.to_vec(), 0).unwrap(),
        ir.as_bytes().to_vec(),
        CONTEXT,
    )
    .unwrap();
    live.frame(req.width, req.height, req.scale, &[], &mut |_| {})
        .unwrap();
    assert_eq!(live.accessibility().len(), 1);
    assert_eq!(live.accessibility()[0].name, "Item");
    assert_eq!(inuit::role_name(live.accessibility()[0].role), "text");
    assert!(live.accessibility()[0].semantics.role.is_empty());
    let (out, [item]) = accessibility::<1>(&req);
    assert_eq!((item.base.role, item.role_len), (4, 0));
    assert_eq!(
        text(&req, &out, item.base.name_offset, item.base.name_len),
        b"Item"
    );
}

#[test]
fn labelled_lists_export_implicit_roles_unless_overridden() {
    use inuit_window::Frames;
    let mut scratch = vec![0; 128 * 1024];
    for (attrs, roles) in [
        (("", ""), ["list", "listitem"]),
        (("role=listbox", "role=option"), ["listbox", "option"]),
    ] {
        let ir = inuit_crepus::lower_for_inuit(&format!(
            "ul aria-label=Choices {}\n  li aria-label=First {}",
            attrs.0, attrs.1
        ))
        .unwrap();
        let req = request(&ir, &mut scratch);
        let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
        let frame = host
            .frame(ir.as_bytes(), CONTEXT, req.width, req.height, req.scale)
            .unwrap();
        let tree = inuit::tree_json(&frame);
        let mut live = inuit::ScreenFrames::from_ir(
            inuit::Host::new(FONT.to_vec(), 0).unwrap(),
            ir.as_bytes().to_vec(),
            CONTEXT,
        )
        .unwrap();
        live.frame(req.width, req.height, req.scale, &[], &mut |_| {})
            .unwrap();
        let (out, records) = accessibility::<2>(&req);
        for (i, name) in ["Choices", "First"].into_iter().enumerate() {
            let role = roles[i];
            let record = &records[i];
            let reader = &live.accessibility()[i];
            let effective = match reader.semantics.role.as_str() {
                "" => inuit::role_name(reader.role),
                explicit => explicit,
            };
            assert_eq!(tree["accessibility"][i]["role"], role);
            assert_eq!(tree["accessibility"][i]["name"], name);
            assert_eq!(effective, role);
            assert_eq!(reader.name, name);
            assert_eq!(
                text(&req, &out, record.base.name_offset, record.base.name_len),
                name.as_bytes()
            );
            assert_eq!(
                text(&req, &out, record.role_offset, record.role_len),
                role.as_bytes()
            );
        }
    }
}

#[test]
fn accessibility_includes_labels_and_named_images_without_extra_focus_stops() {
    let ir = r#"{"version":7,"root":[
        {"kind":"text","content":"Quantity","style":{"htmlTag":"label","htmlFor":"qty"}},
        {"kind":"input","bind":"query","placeholder":"Count","style":{"id":"qty","formName":"units",
            "inputType":"number","formMin":"1","formMax":"9","formStep":"2","required":true,"invalid":true,"role":"spinbutton"}},
        {"kind":"image","style":{"alt":"","width":12,"height":12}},
        {"kind":"image","style":{"alt":"Cart","width":12,"height":12}},
        {"kind":"text","content":"Total"},
        {"kind":"button","onClick":"pay","style":{"ariaLabel":"Check out"},"children":[
            {"kind":"text","content":"Pay"},{"kind":"image","style":{"alt":"Card","width":12,"height":12}}]}
    ]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let req = request(ir, &mut scratch);
    let (out, [label, input, image, total, button]) = accessibility::<5>(&req);
    let get = |offset, len| text(&req, &out, offset, len);
    let name = |r: ControlRecordV2| get(r.base.name_offset, r.base.name_len);
    assert_eq!([label, input, image, total, button].map(|r| r.base.role), [4, 2, 3, 4, 1]);
    assert_eq!(name(label), b"Quantity");
    assert_eq!(name(input), b"Quantity");
    assert_eq!(label.label_for, input.base.id);
    assert_eq!(input.labelled_by, label.base.id);
    assert_eq!(get(label.html_for_offset, label.html_for_len), b"qty");
    assert_eq!(get(input.form_name_offset, input.form_name_len), b"units");
    assert_eq!(get(input.input_type_offset, input.input_type_len), b"number");
    assert_eq!(get(input.min_offset, input.min_len), b"1");
    assert_eq!(get(input.max_offset, input.max_len), b"9");
    assert_eq!(get(input.step_offset, input.step_len), b"2");
    assert_ne!(input.base.flags & 16, 0);
    assert_ne!(input.base.flags & 32, 0);
    assert_eq!(get(input.role_offset, input.role_len), b"spinbutton");
    assert_eq!(name(image), b"Cart");
    assert_eq!(name(total), b"Total");
    assert_eq!(name(button), b"Check out");
    assert_eq!(get(button.base.action_offset, button.base.action_len), b"pay");
    assert_eq!(step(&req, 0, 0, 0), input.base.id);
    assert_eq!(step(&req, input.base.id, 0, 0), button.base.id);
}

#[test]
fn accessibility_values_hide_secrets_and_omit_placeholders() {
    let ir = r#"{"version":7,"root":[
        {"kind":"input","bind":"query","secure":true,"style":{"formValue":"files"}},
        {"kind":"input","bind":"missing","placeholder":"Search"}
    ]}"#;
    let mut scratch = vec![0; 128 * 1024];
    let req = request(ir, &mut scratch);
    let (out, [secret, empty]) = accessibility::<2>(&req);
    assert_eq!(text(&req, &out, secret.value_offset, secret.value_len), "•••••".as_bytes());
    assert_eq!(empty.value_len, 0);
    assert!(!text(&req, &out, 0, out.text_len).windows(5).any(|w| w == b"files"));
}

#[test]
fn accessibility_reports_the_missing_byte_and_retries_with_the_same_header() {
    let mut scratch = vec![0; 128 * 1024];
    let mut req = request(SCREEN, &mut scratch);
    let (mut out, [open, _, input]) = accessibility::<3>(&req);
    assert_eq!(text(&req, &out, open.base.name_offset, open.base.name_len), b"Open file");
    assert_eq!(text(&req, &out, input.value_offset, input.value_len), b"files");
    let used = out.used;
    // SAFETY: both lengths fit the original exclusive scratch buffer.
    unsafe {
        req.scratch_len = used - 1;
        assert_eq!(inuit_controls(&req, &mut out, ACCESSIBILITY), NO_ROOM);
        assert_eq!((out.version, out.needed, out.records), (2, used, 0));
        req.scratch_len = out.needed;
        assert_eq!(inuit_controls(&req, &mut out, ACCESSIBILITY), OK);
        assert_eq!((out.version, out.used, out.records), (2, used, 3));
        assert_eq!(inuit_controls(&req, &mut out, 0), OK);
        assert_eq!((out.version, out.record_size), (1, 64));
    }
}
