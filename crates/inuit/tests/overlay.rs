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
