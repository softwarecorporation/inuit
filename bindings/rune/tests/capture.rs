//! Inuit cancels a held press on removal, unlike the pinned Rune runtime.
use rune::{Env, Runtime, col, el};

#[test]
fn a_same_key_replacement_needs_a_fresh_press() {
    let mut rt = Runtime::new(
        (Some('A'), String::new()),
        |state, _| {
            let root = col().key("root").size(80., 40.);
            let Some(item) = state.0 else { return root };
            root.child(
                el().key("tile")
                    .size(50., 16.)
                    .focusable(true)
                    .on_press(move |s: &mut (Option<char>, String)| s.1.push(item)),
            )
        },
        (80., 40.),
        Env::new(false, 1.),
    );
    rt.frame(0.);
    rt.pointer_down(20., 6.);
    rt.frame(0.);

    rt.state.0 = None;
    rt.set_system_dark(true);
    rt.frame(0.);
    assert_eq!(rt.find("tile"), None);
    rt.state.0 = Some('B');
    rt.set_system_dark(false);
    rt.frame(0.);
    rt.pointer_up(20., 6.);
    rt.frame(0.);
    assert_eq!(rt.state.1, "");

    rt.pointer_down(20., 6.);
    rt.pointer_up(20., 6.);
    rt.frame(0.);
    assert_eq!(rt.state.1, "B");
}
