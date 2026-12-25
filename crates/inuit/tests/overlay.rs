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
