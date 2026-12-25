use rune::{AppSpec, Cx, El, Key, KeyEvent, Tx, col, text};

#[derive(Default)]
struct Signals {
    live: usize,
    pending: Option<usize>,
}

fn shortcut(s: &mut Signals, event: &KeyEvent, _: &mut Tx) -> bool {
    match &event.key {
        Key::Text(t) if t == "1" => s.pending = Some(1),
        Key::Text(t) if t == "2" => s.pending = Some(2),
        Key::Enter if s.pending.is_some() => s.live = s.pending.take().unwrap(),
        Key::Escape => s.pending = None,
        _ => return false,
    }
    true
}

fn view(s: &Signals, _: &mut Cx<Signals>) -> El {
    col()
        .w_full()
        .h_full()
        .center()
        .gap(12.)
        .child(
            text(format!(
                "Live: {}   Preview: {}",
                s.live,
                s.pending.unwrap_or(0)
            ))
            .key("status"),
        )
        .child(text("1 or 2 to preview, Enter to apply, Escape to cancel"))
}

fn main() {
    rune::run(AppSpec {
        on_key: Some(shortcut),
        ..AppSpec::new("Signals", (400., 120.), Signals::default, view)
    });
}

#[test]
fn preview_then_cancel() {
    let mut rt = rune::Runtime::new(
        Signals::default(),
        view,
        (400., 120.),
        rune::Env::new(false, 2.),
    );
    rt.on_key = Some(shortcut);
    rt.frame(0.);
    for (key, expected) in [
        (Key::Text("2".into()), (0, Some(2))),
        (Key::Enter, (2, None)),
        (Key::Text("1".into()), (2, Some(1))),
        (Key::Text("9".into()), (2, Some(1))),
        (Key::Escape, (2, None)),
        (Key::Enter, (2, None)),
    ] {
        let before = (rt.state.live, rt.state.pending);
        rt.key(KeyEvent {
            key,
            mods: rune::Mods::NONE,
        });
        assert_eq!((rt.state.live, rt.state.pending), before);
        rt.frame(1. / 60.);
        assert_eq!((rt.state.live, rt.state.pending), expected);
    }
}

#[test]
fn a_key_during_a_press() {
    #[derive(Default)]
    struct Panel {
        changed: bool,
        replace: bool,
        clicked: Option<bool>,
    }
    fn panel(s: &Panel, _: &mut Cx<Panel>) -> El {
        let changed = s.changed;
        let label = if changed { "After" } else { "Before" };
        rune::row()
            .child(
                rune::el()
                    .size(80., 40.)
                    .key(if changed && s.replace {
                        "other"
                    } else {
                        "hold"
                    })
                    .on_press(move |s: &mut Panel| s.clicked = Some(changed)),
            )
            .child(text(label).key(label))
    }
    for (handled, replace, expected) in [
        (false, false, Some(false)),
        (true, false, Some(true)),
        (true, true, None),
    ] {
        let mut rt = rune::Runtime::new(
            Panel {
                replace,
                ..Panel::default()
            },
            panel,
            (200., 80.),
            rune::Env::new(false, 2.),
        );
        rt.on_key = Some(|s, event, _| {
            s.changed = true;
            event.key == Key::Enter
        });
        rt.frame(0.);
        let (x, y) = rt.find("hold").unwrap();
        rt.pointer_down(x, y);
        rt.frame(1. / 60.);
        rt.key(KeyEvent {
            key: if handled {
                Key::Enter
            } else {
                Key::Text("x".into())
            },
            mods: rune::Mods::NONE,
        });
        for _ in 0..2 {
            rt.frame(1. / 60.);
            assert!(rt.state.changed);
            assert_eq!(rt.find("After").is_some(), handled);
        }
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
        assert_eq!(rt.state.clicked, expected);
        assert!(rt.find("After").is_some());
    }
}
