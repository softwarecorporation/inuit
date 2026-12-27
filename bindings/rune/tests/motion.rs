//! The same point-input tests run on Anomaly Rune and on the binding.
use rune::{Cx, El, Env, Key, Runtime, col, el};

fn pair(_: &String, cx: &mut Cx<String>) -> El {
    let button = |name: &'static str| {
        el().key(name)
            .size(96., 18.)
            .on_press(move |log: &mut String| log.push_str(name))
    };
    let mut tray = col().size(100., 60.);
    if !cx.system_dark() {
        tray = tray.child(button("A"));
    }
    tray.child(button("B"))
}

#[test]
fn returning_button_covers_its_sibling_only_at_its_presented_edges() {
    let mut rt = Runtime::new(String::new(), pair, (100., 60.), Env::new(false, 1.));
    rt.frame(0.);
    assert_eq!(rt.find("B"), Some((48., 27.)));
    rt.set_system_dark(true);
    rt.frame(0.15);
    rt.set_system_dark(false);
    rt.frame(0.02);
    // B is moving back down from the first row and is drawn above A.
    // Its target is [18, 36), but its current top is 3 + 34/64 points.
    assert_eq!(rt.find("B"), Some((48., 12.53125)));
    for y in [3.53125_f32.next_down(), 3.53125, 21.5, 21.53125] {
        rt.pointer_down(12., y);
        rt.pointer_up(12., y);
        rt.frame(0.);
    }
    assert_eq!(rt.state, "ABB");
    rt.frame(1.5);
    assert_eq!(rt.find("B"), Some((48., 27.)));
    rt.pointer_down(12., 8.);
    rt.pointer_up(12., 8.);
    rt.frame(0.);
    assert_eq!(rt.state, "ABBA");
}

#[test]
fn reduced_motion_moves_the_hit_and_the_center_together() {
    let mut rt = Runtime::new(String::new(), pair, (100., 60.), Env::new(false, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    rt.set_system_dark(true);
    rt.frame(0.15);
    assert_eq!(rt.find("B"), Some((48., 9.)));
    rt.set_system_dark(false);
    rt.frame(0.02);
    assert_eq!(rt.find("B"), Some((48., 27.)));
    rt.pointer_down(12., 8.);
    rt.pointer_up(12., 8.);
    rt.frame(0.);
    assert_eq!(rt.state, "A");
}

#[test]
fn click_settles_motion_and_uses_the_visible_part_of_the_button() {
    let mut rt = Runtime::new(
        String::new(),
        |_, cx| {
            let tray = col()
                .size(80., 24.)
                .clip_rounded(6.)
                .child(el().size(1., if cx.system_dark() { 20. } else { 0. }))
                .child(
                    el().key("tile")
                        .size(64., 20.)
                        .on_press(|s: &mut String| s.push('T')),
                );
            col()
                .size(80., 52.)
                .child(tray)
                .child(el().size(80., 28.).on_press(|s: &mut String| s.push('X')))
        },
        (80., 52.),
        Env::new(false, 2.),
    );
    rt.frame(0.);
    rt.set_system_dark(true);
    rt.frame(0.04);
    // Only y=20..24 remains visible after settlement. The full box's
    // center at y=30 would press the unrelated button below the clip.
    rt.click("tile");
    assert_eq!(rt.state, "T");
    assert_eq!(rt.find("tile"), Some((32., 30.)));
}

#[test]
fn a_shrinking_control_still_names_focus_but_cannot_handle_space() {
    let mut rt = Runtime::new(
        String::new(),
        |_, cx| {
            col().size(100., 60.).child(
                el().key("tap")
                    .size(96., if cx.system_dark() { 0. } else { 18. })
                    .focusable(true)
                    .on_key_preview(|s: &mut String, _, _| {
                        s.push('!');
                        false
                    })
                    .on_press(|s: &mut String| s.push('P')),
            )
        },
        (100., 60.),
        Env::new(false, 1.),
    );
    rt.on_key = Some(|s, _, tx| {
        s.push_str(tx.focused().unwrap_or("-"));
        false
    });
    rt.frame(0.);
    rt.set_system_dark(true);
    rt.frame(0.02);
    rt.pointer_down(12., 8.);
    rt.pointer_up(100., 60.);
    rt.key(Key::Text(" ".into()).into());
    rt.frame(0.);
    assert_eq!(rt.state, "tap");
}
