use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc};

const SOURCE: &str = include_str!("../../../examples/overlay/Overlay.inui");
const CONTEXT: &[u8] = include_bytes!("../../../examples/overlay/context.json");

fn host() -> Host {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    host.set_folder(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/overlay"
    ));
    host
}

#[test]
fn signed_margins_paint_and_hit_the_later_sibling_above_a_subtree() {
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"column","spacing":0,"children":[
        {"kind":"stack","axis":"column","style":{"width":100,"height":100},"children":[
            {"kind":"button","onClick":"first","style":{"id":"earlier","width":100,"height":100,"padding":0,"cornerRadius":0,"backgroundColor":"#ff0000"}}]},
        {"kind":"button","onClick":"last","style":{"id":"later","marginTop":-100,"width":100,"height":100,"padding":0,"cornerRadius":0,"backgroundColor":"#00ff00"}}
    ]}]}"##;
    let mut host = host();
    for scale in [1., 2.] {
        for _ in 0..2 {
            let frame = host.frame(ir, b"{}", 100., 100., scale).unwrap();
            let earlier = frame.screen.find("earlier").unwrap();
            let later = frame.screen.find("later").unwrap();
            assert_eq!(frame.layout.nodes[earlier as usize].rect, frame.layout.nodes[later as usize].rect);
            let mid = 50. * scale;
            let pixel = (mid as usize * (100. * scale) as usize + mid as usize) * 4;
            assert_eq!(inuit::software(&frame)[pixel..pixel + 3], [0, 255, 0]);
            assert_eq!(frame.hit(mid, mid), Some(later));
            assert_eq!(inuit::tap_line(&frame, mid, mid, Value::Null)["event"], "last");
        }
    }
}

#[test]
fn signed_margins_keep_the_farthest_child_scrollable() {
    for (axis, before, after) in [("row", "marginLeft", "marginRight"),
        ("column", "marginTop", "marginBottom")] {
        for (leading, trailing, gap, limit) in [(-80, 0, 0, 50.), (0, -30, 0, 70.),
            (-10, 5, 8, 73.), (0, 0, 0, 70.)] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"scroll","axis":"{axis}","spacing":{gap},
                "style":{{"id":"port","width":50,"height":50}},"children":[
                {{"kind":"spacer","size":100}},
                {{"kind":"spacer","size":20,"style":{{"{before}":{leading},"{after}":{trailing}}}}}
            ]}}]}}"#);
            let mut host = host();
            for request in [0_f32, 12.5, 200., 0.] {
                let context = format!(r#"{{"inuit":{{"scroll":{{"screen/port":{request}}}}}}}"#);
                let frame = host.frame(ir.as_bytes(), context.as_bytes(), 50., 50., 1.).unwrap();
                let port = frame.layout.nodes[1];
                let offset = request.min(limit);
                assert_eq!((port.scroll, port.scroll_max), (offset, limit), "{ir}");
                let [first, last] = [2, 3].map(|i| frame.layout.nodes[i].rect);
                let start = 100. + (gap + leading) as f32 - offset;
                let positions = if axis == "row" { (first.x, last.x) } else { (first.y, last.y) };
                assert_eq!(positions, (-offset, start), "{ir}");
            }
        }
    }
}

#[test]
fn signed_margins_extend_scroll_through_wrappers_but_not_clips() {
    for (axis, before) in [("column", "marginTop"), ("row", "marginLeft")] {
        for (kind, clip, limit) in [("stack", false, 50.), ("stack", true, 0.), ("scroll", false, 0.)] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"scroll","axis":"{axis}",
                "style":{{"id":"port","width":50,"height":50}},"children":[
                {{"kind":"{kind}","axis":"{axis}","style":{{"id":"wrapper","overflowHidden":{clip}}},"children":[
                    {{"kind":"spacer","size":100,"style":{{"id":"first"}}}},
                    {{"kind":"spacer","size":20,"style":{{"{before}":-80}}}}
                ]}},
                {{"kind":"spacer","size":5,"style":{{"id":"next"}}}}
            ]}}]}}"#);
            let mut live = ScreenFrames::from_ir(host(), ir.as_bytes().to_vec(), b"{}").unwrap();
            for request in [0_f32, 12.5, 200., 200., 0.] {
                let context = format!(r#"{{"inuit":{{"scroll":{{"screen/port":{request}}}}}}}"#);
                live.handle().set_data(context.as_bytes()).unwrap();
                live.show(&[], 50., 50., 1.25, &mut |frame| {
                    let node = |id| frame.layout.nodes[frame.screen.find(id).unwrap() as usize];
                    let start = |id| if axis == "row" { node(id).rect.x } else { node(id).rect.y };
                    let offset = request.min(limit) * 1.25;
                    let port = node("port");
                    assert_eq!((port.scroll, port.scroll_max), (offset, limit * 1.25), "{ir}");
                    assert_eq!((start("first"), start("next")), (-offset, 40. * 1.25 - offset), "{ir}");
                    if kind == "scroll" {
                        assert_eq!(node("wrapper").scroll_max, 60. * 1.25);
                    }
                }).unwrap();
            }
        }
    }
}

#[test]
fn crepus_signed_margins_move_the_child_and_the_following_sibling() {
    let source = "div flex flex-col gap-6 p-4 p-[-2px]\n  div h-8\n  div #middle -mt-4 -mx-2 h-5\n  div #last h-4";
    let native: Value = serde_json::from_str(&inuit_crepus::lower(source, &serde_json::json!({})).unwrap()).unwrap();
    let root = &native["root"][0];
    assert_eq!(root["style"]["padding"], 16.0);
    assert_eq!(root["children"][1]["style"]["marginTop"], -16.0);
    assert_eq!(root["children"][1]["style"]["marginHorizontal"], -8.0);
    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    for scale in [1., 2.] {
        let mut host = host();
        let frame = host.frame(ir.as_bytes(), b"{}", 300., 240., scale).unwrap();
        let rect = |key| frame.layout.nodes[frame.screen.find(key).unwrap() as usize].rect;
        let middle = rect("middle");
        // 16 padding + 32 height + 24 gap - 16 margin; the next gap stays 24.
        assert_eq!((middle.x, middle.y), (8. * scale, 56. * scale));
        assert_eq!(rect("last").y, 100. * scale);
    }
}

#[test]
fn scrolling_content_changes_layout_at_640_points() {
    use inuit_core::{
        Kind,
        tree::{Align, Axis, Justify},
    };
    let mut host = host();
    for (tag, base, gap) in [("div", "", 0.), ("motion", "", 0.), ("pre", "flex-col gap-1", 4.)] {
        let source = format!(
            "{tag} overflow-y-auto {base} sm:flex-row sm:gap-3 sm:items-end sm:justify-center\n  span\n    \"First\"\n  span\n    \"Second\"\n"
        );
        let ir = inuit_crepus::lower_for_inuit(&source).unwrap();
        for scale in [1., 2.] {
            for width in [639., 640., 639.] {
                let frame = host
                    .frame(ir.as_bytes(), b"{}", width, 120., scale)
                    .unwrap();
                let screen = &frame.screen;
                let scroll = screen.node(1).unwrap();
                assert_eq!(
                    (scroll.kind, scroll.axis, scroll.child_count),
                    (Kind::Scroll, Axis::Column, 1)
                );
                let stack = screen.node(scroll.first_child).unwrap();
                let layout = if width >= 640. {
                    (Axis::Row, 12. * scale, Align::End, Justify::Center)
                } else {
                    (Axis::Column, gap * scale, Align::Stretch, Justify::Start)
                };
                assert_eq!(
                    (stack.axis, stack.spacing, stack.align, stack.justify),
                    layout,
                    "{tag} {width}@{scale}"
                );
                let texts: Vec<_> = stack
                    .children()
                    .map(|i| screen.node(i).unwrap().text)
                    .collect();
                assert_eq!(texts, ["First", "Second"]);
            }
        }
    }
}

#[test]
#[ignore = "requires CREPUS_ROOT pointing to Crepuscularity v0.16.5"]
fn showcase_subtitle_uses_the_native_gap_and_signed_margin() {
    let path = std::path::PathBuf::from(std::env::var_os("CREPUS_ROOT").unwrap())
        .join("examples/showcase/layout.crepus");
    let source = std::fs::read_to_string(&path).unwrap();
    let data = serde_json::json!({});
    let native: Value = serde_json::from_str(&inuit_crepus::lower(&source, &data).unwrap()).unwrap();
    let root = &native["root"][0];
    let gap = root["spacing"].as_f64().unwrap();
    let margin = root["children"][1]["style"]["marginTop"].as_f64().unwrap();
    assert_eq!((gap, margin), (32., -24.));

    let ir = inuit_crepus::lower_for_frame_at(&path, &data).unwrap();
    let mut host = host();
    let frame = host.frame(ir.as_bytes(), b"{}", 980., 1800., 1.).unwrap();
    let mut children = frame.screen.node(1).unwrap().children();
    let title = frame.layout.nodes[children.next().unwrap() as usize].rect;
    let subtitle = frame.layout.nodes[children.next().unwrap() as usize].rect;
    assert_eq!(subtitle.y - (title.y + title.h), (gap + margin) as f32);
}

#[test]
fn rounded_layout_shares_the_painted_edge_with_hits_only_when_requested() {
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"row","children":[
        {"kind":"button","onClick":"a","style":{"id":"a","width":20.5,"height":16,"cornerRadius":0,"padding":0,"backgroundColor":"#ff0000"}},
        {"kind":"button","onClick":"b","style":{"id":"b","width":20.5,"height":16,"cornerRadius":0,"padding":0,"backgroundColor":"#00ff00"}}
    ]}]}"##;
    for scale in [1., 1.5, 2.] {
        let mut plain = host();
        let frame = plain.frame(ir, b"{}", 48., 24., scale).unwrap();
        assert_eq!(frame.hit(20.75 * scale, 8. * scale), frame.screen.find("b"));
        let mut rounded = plain.with_rounded_layout();
        for _ in 0..2 {
            let frame = rounded.frame(ir, b"{}", 48., 24., scale).unwrap();
            assert_eq!(frame.hit(20.75 * scale, 8. * scale), frame.screen.find("a"));
            assert_eq!(frame.hit(21. * scale, 8. * scale), frame.screen.find("b"));
            assert_eq!(frame.key_center("b").unwrap(), [31. * scale, 8. * scale]);
            if scale == 2. {
                let pixels = inuit::software(&frame);
                let edge = (16 * 96 + 42) * 4;
                assert_eq!(pixels[edge - 4..edge - 1], [0, 0, 255]);
                assert_eq!(pixels[edge..edge + 3], [0, 255, 0]);
            }
        }
    }
}

#[test]
fn device_layout_rounds_local_offsets_but_sizes_from_absolute_edges() {
    // The second row starts at 262.5 device pixels. Its inset is 7.8125.
    // Rounding their sum would put the label and button at 270 instead of 271.
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"column","children":[
        {"kind":"stack","axis":"row","style":{"height":210}},
        {"kind":"stack","axis":"row","alignItems":"start","style":{"paddingTop":6.25},"children":[
            {"kind":"button","onClick":"go","style":{"id":"go","width":20.5,"height":9,"padding":0,"cornerRadius":0,"backgroundColor":"#ff0000"}},
            {"kind":"text","content":"H","style":{"id":"label","fontSize":17}}
        ]}
    ]}]}"##;
    let mut renderer = host().with_device_layout().with_aligned_baselines();
    for _ in 0..2 {
        let frame = renderer.frame(ir, b"{}", 80., 280., 1.25).unwrap();
        let go = frame.screen.find("go").unwrap();
        let button = frame.layout.nodes[go as usize].rect;
        let label = &frame.layout.nodes[frame.screen.find("label").unwrap() as usize];
        assert_eq!((button.x, button.y, button.w, button.h), (0., 271., 26., 12.));
        assert_eq!(label.text_origin, (26., 271.));
        let pixels = inuit::software(&frame);
        for (x, y, inside) in [(0, 270, false), (0, 271, true), (25, 282, true), (26, 282, false), (25, 283, false)] {
            assert_eq!(frame.hit(x as f32 + 0.5, y as f32 + 0.5) == Some(go), inside);
            let start = (100 * y + x) * 4;
            assert_eq!(pixels[start..start + 3] == [0, 0, 255], inside);
        }
    }
}

#[test]
fn retained_device_layout_moves_paint_and_clip_with_the_parent() {
    // The button starts at 1 in both branches before projection. Two
    // half-pixel moves put it one device pixel lower than a single whole step.
    let source = r##"vstack w-[12px] h-[7px] overflow-hidden
  if {on}
    div h-[0.5px] shrink-0
    vstack pt-[0.5px] shrink-0
      button #go w-[16px] h-[10px] rounded-none p-0 bg-[#ff0000] @click="go"
  else
    div h-[1px] shrink-0
    vstack shrink-0
      button #go w-[16px] h-[10px] rounded-none p-0 bg-[#ff0000] @click="go""##;
    let mut live = ScreenFrames::new(host().with_device_layout(), source, b"{}").unwrap();
    for (on, top) in [(true, 2), (false, 1), (false, 1), (true, 2)] {
        live.handle().set_data(format!(r#"{{"on":{on}}}"#).as_bytes()).unwrap();
        live.show(&[], 20., 16., 1., &mut |frame| {
            let go = frame.screen.find("go").unwrap();
            for (i, pixel) in inuit::software(frame).chunks_exact(4).enumerate() {
                let (x, y) = (i % 20, i / 20);
                let inside = x < 12 && (top..7).contains(&y);
                assert_eq!(pixel[..3] == [0, 0, 255], inside, "paint at {x},{y} on={on}");
                let target = frame.hit(x as f32 + 0.5, y as f32 + 0.5).and_then(|i| frame.screen.pressable(i));
                assert_eq!(target, inside.then_some(go), "hit at {x},{y} on={on}");
            }
        }).unwrap();
    }
}

#[test]
fn overflowing_controls_only_receive_hits_inside_the_viewport() {
    let mut host = host();
    let input = br#"{"version":7,"root":[{"kind":"input","bind":"query","style":{"id":"search","width":104,"height":32,"textAlign":"center"}}]}"#;
    let button = br#"{"version":7,"root":[{"kind":"button","onClick":"go","style":{"width":104,"height":32}}]}"#;
    for scale in [1., 2.] {
        let (w, h) = (73. * scale, 19. * scale);
        let outside = [(w, 0.5), (w + 0.5, 0.5), (0.5, h), (0.5, h + 0.5)];
        let frame = host.frame(input, br#"{"query":"Clock"}"#, 73., 19., scale).unwrap();
        let mut fields = inuit::Fields::new();
        assert!(fields.focus(&frame, w - 0.5, h - 0.5));
        for (x, y) in outside {
            assert_eq!(frame.hit(x, y), None, "{x},{y} at {scale}x");
            fields.focus(&frame, x, y);
            assert!(fields.field().is_none());
        }
        let frame = host.frame(button, b"{}", 73., 19., scale).unwrap();
        assert_eq!(inuit::tap_line(&frame, w - 0.5, h - 0.5, Value::Null)["type"], "event");
        for (x, y) in outside {
            assert_eq!(frame.layout.hit(x, y), None);
            assert_eq!(frame.layout.hit_pressable(&frame.screen, x, y), None);
            assert_eq!(inuit::tap_line(&frame, x, y, Value::Null)["hit"], false);
        }
    }
}

#[test]
fn nested_scroll_hits_match_painted_corners() {
    let ir = br##"{"version":7,"root":[
        {"kind":"scroll","axis":"column","style":{"id":"outer","width":48,"height":40,"cornerRadius":17},"children":[
            {"kind":"scroll","axis":"column","style":{"id":"inner","width":44,"height":48,"cornerRadius":20},"children":[
                {"kind":"button","onClick":"go","style":{"id":"go","width":44,"height":72,"cornerRadius":0,"backgroundColor":"#00ff00"}}
            ]}
        ]}
    ]}"##;
    let data = br#"{"inuit":{"scroll":{"screen/outer":4,"screen/outer/inner":9}}}"#;
    let mut host = host();
    for scale in [1., 2.] {
        let frame = host.frame(ir, data, 48., 40., scale).unwrap();
        for (key, offset) in [("outer", 4.), ("inner", 9.)] {
            let index = frame.screen.find(key).unwrap() as usize;
            assert_eq!(frame.layout.nodes[index].scroll, offset * scale);
        }
        let button = frame.screen.find("go").unwrap();
        let pixels = inuit::software(&frame);
        let width = frame.layout.width as usize;
        assert!(pixels.chunks_exact(4).any(|p| p[..3] == [0, 255, 0]));
        for (i, pixel) in pixels.chunks_exact(4).enumerate() {
            let (x, y) = ((i % width) as f32 + 0.5, (i / width) as f32 + 0.5);
            let green = pixel[..3] == [0, 255, 0];
            assert_eq!(frame.hit(x, y) == Some(button), green, "{scale}x at {x},{y}");
            let hit = frame.layout.hit_pressable(&frame.screen, x, y);
            assert_eq!(hit, green.then_some(button), "{scale}x at {x},{y}");
        }
    }
}

#[test]
fn overlay_requires_fixed_dimensions_and_nonnegative_offsets() {
    let mut host = host();
    for source in [
        SOURCE.replace("w-[336px] h-[208px]", "h-[208px]"),
        SOURCE.replace("h-[208px]", "h-full"),
    ] {
        let ir = inuit_crepus::lower_for_inuit(&source).unwrap();
        assert!(host.frame(ir.as_bytes(), CONTEXT, 384., 288., 1.).is_err());
    }
    let ir = inuit_crepus::lower_for_inuit(SOURCE).unwrap();
    let mut tree: Value = serde_json::from_str(&ir).unwrap();
    let offset = &mut tree["root"][0]["children"][1]["children"][0]["style"]["marginLeft"];
    assert_eq!(offset.as_f64(), Some(16.));
    *offset = Value::from(-1);
    assert!(
        host.frame(tree.to_string().as_bytes(), CONTEXT, 384., 288., 1.)
            .is_err()
    );
}

#[test]
fn overlay_limits_each_axis_after_padding_and_margins() {
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"overlay",
        "style":{"width":100,"height":60,"paddingLeft":3,"paddingRight":7,"paddingTop":5,"paddingBottom":9},
        "children":[
            {"kind":"stack","axis":"row","style":{"id":"fill","width":-1,"height":-1,"marginLeft":4,"marginRight":11,"marginTop":2,"marginBottom":6}},
            {"kind":"stack","axis":"column","style":{"id":"small","width":-2},"children":[{"kind":"stack","axis":"row","style":{"width":13,"height":17}}]},
            {"kind":"stack","axis":"row","style":{"id":"empty","width":-1,"height":-1,"marginLeft":95,"marginTop":55}}
        ]}]}"##;
    let mut host = host();
    for scale in [1., 1.25, 2.] {
        let frame = host.frame(ir, b"{}", 100., 60., scale).unwrap();
        let rect = |key| frame.layout.nodes[frame.screen.find(key).unwrap() as usize].rect;
        let fill = rect("fill");
        assert_eq!((fill.x, fill.y, fill.w, fill.h), (7. * scale, 7. * scale, 75. * scale, 38. * scale));
        assert_eq!((rect("small").w, rect("small").h), (13. * scale, 17. * scale));
        assert_eq!((rect("empty").w, rect("empty").h), (0., 0.));
    }
}

#[test]
fn label_paints_over_the_picture_and_the_stack_crops_its_right_edge() {
    let ir = inuit_crepus::lower_for_inuit(SOURCE).unwrap();
    let mut host = host();
    let frame = host.frame(ir.as_bytes(), CONTEXT, 384., 288., 1.).unwrap();
    let rect = |key| frame.layout.nodes[frame.screen.find(key).unwrap() as usize].rect;
    let photo = rect("landscape");
    let label = rect("route");
    assert_eq!((photo.x, photo.y, photo.w, photo.h), (40., 64., 352., 176.));
    assert_eq!((label.x, label.y, label.w, label.h), (24., 184., 200., 64.));
    assert_eq!(
        frame.layout.hit_pressable(&frame.screen, 160., 192.),
        frame.screen.find("route")
    );

    let pixels = inuit::software(&frame);
    let rgb = |x: usize, y: usize| {
        let i = (y * 384 + x) * 4;
        [pixels[i + 2], pixels[i + 1], pixels[i]]
    };
    assert_eq!(rgb(160, 192), [0xff, 0xcd, 0x87]);
    assert_eq!(rgb(359, 192), [0x27, 0x2d, 0x52]);
    assert_eq!(rgb(360, 192), [0xf7, 0xf1, 0xe6]);
}

#[test]
fn taps_follow_the_front_control_and_the_clip_when_the_journal_scrolls() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut screen = ScreenFrames::new(host(), SOURCE, CONTEXT)
        .unwrap()
        .on_event(move |line| {
            let event: Value = serde_json::from_str(line).unwrap();
            if event["type"] == "event" {
                log.borrow_mut()
                    .push(event["event"].as_str().unwrap().to_owned());
            }
        });
    let mut show = |inputs: &[Input]| screen.frame(384., 288., 1., inputs, &mut |_| {}).unwrap();
    show(&[
        Input::Tap(160., 128.),
        Input::Tap(160., 192.),
        Input::Tap(368., 192.),
    ]);
    assert_eq!(&*events.borrow(), &["enlarge", "directions"]);

    show(&[
        Input::Scroll {
            x: 160.,
            y: 128.,
            dx: 0.,
            dy: 64.,
        },
        Input::Tap(160., 128.),
        Input::Tap(160., 192.),
        Input::Tap(368., 128.),
        Input::Tap(352., 128.),
    ]);
    assert_eq!(
        &*events.borrow(),
        &["enlarge", "directions", "directions", "enlarge"]
    );
}
