//! Inuit cancels a held press on removal, unlike the pinned Rune runtime.
use rune::{Env, Runtime, col, el};

#[test]
fn a_held_focus_target_uses_its_current_handler_only_while_its_path_survives() {
    type State = (char, String);
    let view = |&(mode, _): &State, _: &mut rune::Cx<State>| {
        let root = col()
            .key("root")
            .size(80., 80.)
            .on_press(|s: &mut State| s.1.push('P'));
        let other = el()
            .key("other")
            .size(80., 40.)
            .on_press(|s: &mut State| s.1.push('O'));
        if mode == '-' {
            return root.child(other);
        }
        let tile = el().key("tile").size(80., 40.).focusable(mode != 'd');
        let tile = match mode {
            'f' | 'd' => tile,
            _ => tile.on_press(move |s: &mut State| s.1.push(mode)),
        };
        match mode {
            'r' => root.child(other).child(tile),
            'u' => root.child(tile).child(el().key("tile").size(80., 40.)),
            _ => root.child(tile).child(other),
        }
    };
    for (history, y, expected) in [
        ("fa", 20., "a"),
        ("ffab", 21., "b"),
        ("fr", 20., "r"), // A still pointer follows the keyed tile, not its old index.
        ("fr", 21., ""),
        ("fa", 60., ""),
        ("faf", 20., ""),
        ("afa", 20., "a"),
        ("f-a", 20., ""),
        ("fda", 20., ""),
        ("fua", 20., ""),
    ] {
        let mut modes = history.chars();
        let mut rt = Runtime::new(
            (modes.next().unwrap(), String::new()),
            view,
            (80., 80.),
            Env::new(false, 1.),
        );
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        rt.pointer_down(20., 20.);
        rt.frame(0.);
        for (i, mode) in modes.enumerate() {
            rt.state.0 = mode;
            rt.set_system_dark(i % 2 == 0);
            rt.frame(0.);
        }
        rt.pointer_up(20., y);
        rt.frame(0.);
        assert_eq!(rt.state.1, expected, "{history}, y={y}");
    }
}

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
