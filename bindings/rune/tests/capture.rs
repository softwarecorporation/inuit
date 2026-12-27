//! Inuit cancels a held press on removal, unlike the pinned Rune runtime.
use rune::{Env, Runtime, col, el};

#[test]
fn a_fit_rebuild_after_failed_measurement_must_draw_before_release() {
    use inuit_window::{Frames, Input};
    type State = (usize, usize, bool);
    let new = |enabled| {
        let mut rt = Runtime::new(
            (0, 0, enabled),
            |&(step, _, enabled): &State, _| {
                let mut tile = el().key("tile").size(80., 40.).focusable(true);
                if enabled || step > 0 {
                    tile = tile.on_press(|s: &mut State| s.1 += 1);
                }
                let mut root = col().size(80., 80.).child(tile);
                if step == 1 {
                    // Force measurement of a view too deep to draw.
                    let mut deep = el().focusable(true);
                    for _ in 0..40 {
                        deep = col().child(deep);
                    }
                    root = root.child(deep);
                }
                root
            },
            (80., 80.),
            Env::default(),
        );
        rt.on_key = Some(|s, _, _| {
            s.0 += 1;
            true
        });
        rt
    };
    // The first tap is valid. Measurement fails between the two keys, so
    // neither the later tap nor the tap during the retry may fire.
    let mut rt = new(true);
    let tap = Input::Tap(20., 20.);
    let key = Input::Text("x".into());
    let first = Frames::frame(
        &mut rt,
        80.,
        80.,
        1.,
        &[tap.clone(), key.clone(), key, tap.clone()],
        &mut |_| panic!(),
    );
    assert!(matches!(first, Err(e) if e.contains("TooDeep")));
    assert_eq!(rt.state, (2, 1, true));
    for count in [1, 2] {
        let input = std::slice::from_ref(&tap);
        assert_eq!(
            Frames::frame(&mut rt, 80., 80., 1., input, &mut |_| {}),
            Ok(())
        );
        assert_eq!(rt.state.1, count);
    }

    let mut presses = Vec::new();
    for draw_before_up in [false, true] {
        let mut rt = new(false);
        let draw = |rt: &mut Runtime<State>| {
            let mut drawn = false;
            let result = Frames::frame(rt, 80., 80., 1., &[], &mut |_| drawn = true);
            assert_eq!(drawn, result.is_ok());
            result
        };
        draw(&mut rt).unwrap();
        rt.pointer_down(20., 20.);
        rt.key(rune::Key::Right.into());
        rt.key(rune::Key::Left.into());
        assert!(draw(&mut rt).unwrap_err().contains("TooDeep"));
        assert_eq!(rt.state.0, 2);
        if draw_before_up {
            draw(&mut rt).unwrap();
        }
        rt.pointer_up(20., 20.);
        draw(&mut rt).unwrap();
        presses.push(rt.state.1);
    }
    assert_eq!(presses, [0, 1]);
}

fn switchable_button() -> Runtime<(char, String)> {
    type State = (char, String);
    let mut rt = Runtime::new(
        ('f', String::new()),
        |&(mode, _): &State, _| {
            let tile = el().key("tile").size(80., 40.).focusable(true);
            if mode == 'f' {
                tile
            } else {
                tile.on_press(move |s: &mut State| s.1.push(mode))
            }
        },
        (80., 40.),
        Env::default(),
    );
    rt.on_key = Some(|s, k, _| {
        if let rune::Key::Text(text) = &k.key {
            s.0 = text.chars().next().unwrap();
        }
        true
    });
    rt
}

#[test]
fn the_first_batch_cannot_enable_its_own_pointer_hits() {
    use inuit_window::{Frames, Input};
    let mut rt = switchable_button();
    let input = [
        Input::PressDown(20., 20.),
        Input::Text("a".into()),
        Input::PressUp(20., 20.),
        Input::Tap(20., 20.),
        Input::Text("f".into()),
    ];
    assert_eq!(
        Frames::frame(&mut rt, 80., 40., 1., &input, &mut |_| {}),
        Ok(())
    );
    assert_eq!(rt.state.1, "");
}

#[test]
fn native_release_needs_a_drawn_button_but_uses_its_live_handler() {
    use inuit_window::{Frames, Input};
    let mut rt = switchable_button();
    let frame = |rt: &mut Runtime<_>, events: &[Input]| {
        Frames::frame(rt, 80., 40., 1., events, &mut |_| {}).unwrap();
    };
    let down = Input::PressDown(20., 20.);
    let up = Input::PressUp(20., 20.);
    let tap = Input::Tap(20., 20.);
    frame(&mut rt, &[]);
    frame(
        &mut rt,
        &[
            Input::Text("a".into()),
            down.clone(),
            up.clone(),
            tap.clone(),
            down,
        ],
    );
    assert_eq!(rt.state.1, "");
    frame(&mut rt, &[up, Input::Text("b".into()), tap]);
    assert_eq!(rt.state.1, "ab");
}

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

    // A queued rebuild alone cannot make a displayed focus stop clickable.
    for (initial, draw_enabled, expected) in [('f', false, ""), ('a', false, ""), ('f', true, "a")]
    {
        let mut rt = Runtime::new((initial, String::new()), view, (80., 80.), Env::default());
        rt.on_key = Some(|s, k, tx| {
            match k.key {
                rune::Key::Right => s.0 = 'a',
                rune::Key::Left => s.0 = 'f',
                _ => tx.live_only(),
            }
            true
        });
        rt.frame(0.);
        rt.pointer_down(20., 20.);
        if initial == 'a' {
            rt.key(rune::Key::Left.into());
            rt.frame(0.);
        }
        rt.key(rune::Key::Right.into());
        rt.key(rune::Key::Down.into());
        if draw_enabled {
            rt.frame(0.);
        }
        rt.pointer_up(20., 20.);
        rt.frame(0.);
        assert_eq!(
            rt.state.1, expected,
            "{initial}, draw_enabled={draw_enabled}"
        );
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

    // The third key forces the rebuilt C into the same dispatch as the release.
    rt.on_key = Some(|s, k, _| {
        s.0 = match k.key {
            rune::Key::Left => None,
            _ => Some('C'),
        };
        true
    });
    rt.pointer_down(20., 6.);
    rt.key(rune::Key::Left.into());
    rt.key(rune::Key::Right.into());
    rt.key(rune::Key::Right.into());
    rt.pointer_up(20., 6.);
    rt.frame(0.);
    assert_eq!(rt.state.1, "B");
    rt.pointer_down(20., 6.);
    rt.pointer_up(20., 6.);
    rt.frame(0.);
    assert_eq!(rt.state.1, "BC");
}

#[test]
fn queued_releases_keep_the_surviving_neighbor_when_one_path_retires() {
    type State = (bool, String);
    let mut rt = Runtime::new(
        (true, String::new()),
        |s, _| {
            let mut root = col().size(80., 80.);
            if s.0 {
                root = root.child(
                    el().key("a")
                        .size(80., 40.)
                        .on_press(|s: &mut State| s.1.push('A')),
                );
            }
            root.child(
                el().key("b")
                    .size(80., 40.)
                    .on_press(|s: &mut State| s.1.push('B')),
            )
        },
        (80., 80.),
        Env::default(),
    );
    rt.on_key = Some(|s, k, _| {
        s.0 = k.key != rune::Key::Left;
        true
    });
    rt.frame(0.);
    // A retires during the first hold. B survives the same index shift.
    for y in [20., 60.] {
        rt.pointer_down(20., y);
        rt.key(rune::Key::Left.into());
        rt.key(rune::Key::Right.into());
        rt.key(rune::Key::Right.into());
        rt.pointer_up(20., y);
    }
    // Both fresh downs happen after restoration, before the next frame.
    for y in [20., 60.] {
        rt.pointer_down(20., y);
        rt.pointer_up(20., y);
    }
    rt.frame(0.);
    assert_eq!(rt.state.1, "BAB");

    // The second key restores A in state, but its view is still pending at down.
    rt.key(rune::Key::Left.into());
    rt.key(rune::Key::Right.into());
    rt.pointer_down(20., 20.);
    rt.key(rune::Key::Right.into());
    rt.pointer_up(20., 20.);
    rt.frame(0.);
    assert_eq!(rt.state.1, "BABA");
}
