use inuit_core::{Screen, read_view_ir, scratch::Scratch};
use inuit_layout::{Layout, layout, motion::*};
use inuit_scene::{DrawRecord, ImageSource, build};
use inuit_soft::{Target, paint};
use inuit_text::{Face, SingleFace, atlas::Atlas};

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const VIEW: &[u8] = br##"{"version":7,"root":[
  {"kind":"stack","axis":"column","alignItems":"start","style":{"id":"port","width":76,"height":28,"overflowHidden":true},"children":[
    {"kind":"stack","axis":"column","style":{"id":"row","width":12,"height":10},"children":[
      {"kind":"button","onClick":"pick","label":"","style":{"id":"dot","padding":0,"width":12,"height":10,"cornerRadius":0,"backgroundColor":"#ff0000"}}
    ]}
  ]}
]}"##;
const ROW: Translation = Translation {
    path: "screen/port/row",
    x: 0,
    y: 1,
};

struct Empty;
impl ImageSource for Empty {
    fn image(&mut self, _: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

fn render(screen: &Screen<'_>, frame: &Layout<'_>) -> Vec<u8> {
    let mut bytes = [0; 8192];
    let mut records = [DrawRecord::end(); 16];
    let count = build(
        screen,
        frame,
        &mut Atlas::new(FONT, 0, 256),
        &mut Empty,
        &mut Scratch::new(&mut bytes),
        &mut records,
    )
    .unwrap();
    let mut pixels = vec![0; 96 * 32 * 4];
    paint(
        &records[..count],
        &[],
        &[],
        &mut Target {
            pixels: &mut pixels,
            stride: 96 * 4,
            width: 96,
            height: 32,
        },
    );
    pixels
}

fn check(screen: &Screen<'_>, frame: &Layout<'_>, x: usize, y: usize, hit: bool) {
    let pixels = render(screen, frame);
    let at = (y * 96 + x) * 4;
    assert_eq!(
        &pixels[at..at + 4],
        if hit { &[0, 0, 255, 255] } else { &[255; 4] },
        "pixel {x},{y}"
    );
    let pressed = frame.hit_pressable(screen, x as f32 + 0.5, y as f32 + 0.5);
    assert_eq!(pressed.map(|i| screen.nodes[i as usize].event), hit.then_some("pick"));
}

#[test]
fn skipped_and_retargeted_frames_keep_taps_on_the_displayed_button() {
    let mut bytes = vec![0; 128 * 1024];
    let mut arena = Scratch::new(&mut bytes);
    let screen = read_view_ir(VIEW, None, 1., &mut arena).unwrap();
    let face = Face::new(FONT, 0, 400).unwrap();
    let base = layout(&screen, 96., 32., &mut SingleFace(&face), &mut arena).unwrap();
    let mut slots = [Slot::default(); 2];
    let mut store = Store::new(&mut slots);
    let spring = Spring::duration(1., 0.).unwrap();
    store.set_target(0, 64., spring, 2.).unwrap();
    store.set_target(1, 16., spring, 2.).unwrap();
    let mut frame = |store: &Store<'_>, t| present(&screen, &base, store, &[ROW], t, &mut arena).unwrap();
    let displayed = frame(&store, 2.);
    check(&screen, &displayed, 4, 5, true);
    let skipped = frame(&store, 2.125);
    // Critical damping at two decay times: 1 - 3 exp(-2).
    let fraction = 1. - 3. * (-2_f64).exp();
    let row = screen.find("row").unwrap() as usize;
    assert_eq!(skipped.nodes[row].rect.x, (64. * fraction) as f32);
    assert_eq!(skipped.nodes[row].rect.y, (16. * fraction) as f32);
    check(&screen, &skipped, 43, 14, true);
    check(&screen, &skipped, 4, 5, false);
    check(&screen, &displayed, 43, 14, false);
    let _ = frame(&store, 2.0625);
    store.set_target(0, 64., spring, 2.0625).unwrap();
    assert_eq!(render(&screen, &skipped), render(&screen, &frame(&store, 2.125)));
    let future = frame(&store, 3.);
    check(&screen, &future, 70, 20, true);
    store.set_target(0, 0., spring, 2.125).unwrap();
    assert_eq!(frame(&store, 2.125), skipped);
    let turning = frame(&store, 2.140625);
    assert!(turning.nodes[row].rect.x > skipped.nodes[row].rect.x);
    check(&screen, &turning, 51, 15, true);
    check(&screen, &skipped, 51, 15, false);
    let reduced = Spring::duration(0., 0.).unwrap();
    store.set_target(0, 0., reduced, 2.15).unwrap();
    store.set_target(1, 0., reduced, 2.15).unwrap();
    assert!(!store.any_running(2.15).unwrap());
    let stopped = frame(&store, 2.15);
    assert_eq!(render(&screen, &stopped), render(&screen, &base));
    check(&screen, &stopped, 4, 5, true);
    check(&screen, &stopped, 43, 14, false);
}

#[test]
fn paths_survive_reordering_and_descendants_stop_at_the_moving_clip() {
    let mut bytes = vec![0; 128 * 1024];
    let mut arena = Scratch::new(&mut bytes);
    let face = Face::new(FONT, 0, 400).unwrap();
    let mut slots = [Slot::default(); 4];
    let mut store = Store::new(&mut slots);
    let instant = Spring::duration(0., 0.).unwrap();
    for (i, value) in [70., 3., 4., 2.].into_iter().enumerate() {
        store.set_target(i, value, instant, 1.).unwrap();
    }
    let bindings = [
        Translation {
            path: "screen/port",
            x: 2,
            y: 3,
        },
        Translation { path: "screen/port/rot", ..ROW },
        ROW,
    ];
    let reordered = std::str::from_utf8(VIEW).unwrap().replace(
        "\"root\":[",
        r#""root":[{"kind":"stack","axis":"column","style":{"id":"peer","height":0},"children":[]},"#,
    );
    for (i, view) in [VIEW, reordered.as_bytes()].into_iter().enumerate() {
        let screen = read_view_ir(view, None, 1., &mut arena).unwrap();
        assert_eq!(screen.find("row"), Some(2 + i as u32));
        let base = layout(&screen, 96., 32., &mut SingleFace(&face), &mut arena).unwrap();
        let frame = present(&screen, &base, &store, &bindings, 1., &mut arena).unwrap();
        check(&screen, &frame, 75, 7, true);
        check(&screen, &frame, 79, 7, true);
        check(&screen, &frame, 80, 7, false);
        check(&screen, &frame, 73, 7, false);
        assert!(matches!(
            present(&screen, &base, &store, &bindings, 1., &mut Scratch::new(&mut [])),
            Err(MotionError::Full(_))
        ));
        assert_eq!(
            present(&screen, &base, &store, &bindings, 0., &mut arena),
            Err(MotionError::Sample(Error::InvalidTime))
        );
        check(&screen, &frame, 79, 7, true);
    }
}
