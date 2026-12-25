use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input, Key};
use serde_json::{Value, json};
use std::{cell::RefCell, process::Command, rc::Rc};

fn screen(template: &str, data: &[u8]) -> ScreenFrames {
    let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    ScreenFrames::new(Host::new(font.to_vec(), 0).unwrap(), template, data).unwrap()
}

fn script(screen: &str, fixture: &str, steps: Value) -> Vec<Value> {
    let path = std::env::temp_dir().join(format!(
        "inuit-{}-{}.json",
        std::process::id(),
        std::thread::current().name().unwrap()
    ));
    std::fs::write(&path, steps.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_inuit"))
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"))
        .args([
            "render",
            screen,
            "--context",
            fixture,
            "--font",
            "fonts/Geist[wght].ttf",
            "--script",
        ])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn shift_keeps_the_keyboard_anchor_when_deletion_joins_an_accent() {
    use inuit_core::edit::Move;
    let mut app = screen("input bind=query w-60 h-12\n", br#"{"query":"AeX\u0301\u0308B"}"#).autofocus();
    app.frame(300., 60., 1., &[], &mut |_| {}).unwrap();
    app.offset_caret(-4);
    app.delete_surrounding(0, 1, true).unwrap(); // Remove X but keep both marks.
    assert_eq!(app.field().unwrap().caret, 2);
    for (to, expected) in [(Move::Backward, 1), (Move::Forward, 4)] {
        app.frame(300., 60., 1., &[Input::Key(Key::Move { to, extend: true })], &mut |_| {}).unwrap();
        let field = app.field().unwrap();
        assert_eq!((field.caret, field.anchor), (expected, 2));
    }
}

#[test]
fn arrows_recheck_order_after_surrounding_deletion_and_replacement() {
    use inuit_core::edit::Move;
    let mut app = screen("input bind=query w-60 h-12\n", br#"{"query":"A\r\u00e9\nB"}"#).autofocus();
    app.frame(300., 60., 1., &[], &mut |_| {}).unwrap();
    let left = Input::Key(Key::Move { to: Move::Backward, extend: false });
    app.apply(&left).unwrap();
    app.offset_caret(-2);
    app.delete_surrounding(0, 1, true).unwrap(); // Join CRLF, leaving only ASCII.
    app.apply(&left).unwrap();
    assert_eq!(app.field().unwrap().caret, 0);

    app.apply(&Input::Replace { range: 0..4, text: "אב".into() }).unwrap();
    app.apply(&left).unwrap(); // The end of a Hebrew line is already leftmost.
    assert_eq!(app.field().unwrap().caret, 2);
}

#[test]
fn arrows_after_cancelling_or_confirming_a_mark() {
    use inuit_core::edit::Move;
    let left = Input::Key(Key::Move { to: Move::Backward, extend: false });
    for (finish, text, expected) in [
        (Input::Text(String::new()), "a", 0),
        (Input::Text("אב".into()), "אב", 2),
        (Input::Unmarked, "אב", 2),
    ] {
        let mut app = screen("input bind=query w-60 h-12\n", br#"{"query":"a"}"#).autofocus();
        app.frame(300., 60., 1., &[], &mut |_| {}).unwrap();
        app.apply(&left).unwrap(); // Remember ASCII order.
        if text != "a" { app.apply(&Input::Key(Key::SelectAll)).unwrap(); }
        app.apply(&Input::Marked { text: "אב".into(), selected: 2..2 }).unwrap();
        app.apply(&finish).unwrap();
        app.apply(&left).unwrap();
        let field = app.field().unwrap();
        assert_eq!(field.marked, None);
        assert_eq!(field.text, text);
        assert_eq!((field.caret, field.anchor), (expected, expected));
    }
}

#[test]
fn capture_reports_one_key_without_editing_the_bar() {
    let lines = Rc::new(RefCell::new(Vec::new()));
    let sink = lines.clone();
    let mut bar = screen(
        include_str!("../../../examples/bar/bar.inui"),
        include_bytes!("../../../examples/bar/empty.json"),
    )
    .on_event(move |line| sink.borrow_mut().push(line.to_owned()));
    let draw = |bar: &mut ScreenFrames, input: &[Input]| {
        bar.frame(620., 520., 1., input, &mut |_| {}).unwrap();
    };
    draw(&mut bar, &[Input::Text("bar".into())]);
    let before = bar.field().unwrap();
    lines.take();
    bar.handle().capture_next_key();
    draw(&mut bar, &[Input::Hover(None), Input::Text("x".into())]);
    assert_eq!(lines.take(), [r#"{"key":"x","physical":"x","type":"key"}"#]);
    assert_eq!(bar.field().unwrap(), before);
    draw(&mut bar, &[Input::Text("y".into())]);
    assert_eq!(bar.field().unwrap().text, "bary");
    assert_eq!(
        serde_json::from_str::<Value>(&lines.take()[0]).unwrap()["change"],
        "bary"
    );
}

#[test]
fn scripts_report_shortcuts_with_or_without_a_field() {
    let steps = json!([
        {"press":"ctrl+space"}, {"press":"shift+cmd+K"}, {"press":"alt+k"},
        {"press":"command+shift+alt+ctrl+F12"}, {"press":"cmd+page-down"},
        {"press":"ctrl+space", "key":"search"}, {"press":"enter"}
    ]);
    let names = [
        "ctrl+space",
        "shift+cmd+k",
        "alt+k",
        "ctrl+alt+shift+cmd+f12",
        "cmd+page-down",
        "ctrl+space",
        "enter",
    ];
    // A key a script names needs no keyboard layout, so its two names are the same.
    assert_eq!(
        script("bar/bar.inui", "bar/empty.json", steps),
        names.map(|key| json!({"key": key, "physical": key, "type":"key"}))
    );
}

#[test]
fn a_modifier_alone_is_its_own_event_and_changes_no_text() {
    let lines = Rc::new(RefCell::new(Vec::new()));
    let sink = lines.clone();
    let mut bar = screen(
        include_str!("../../../examples/bar/bar.inui"),
        include_bytes!("../../../examples/bar/empty.json"),
    )
    .on_event(move |line| sink.borrow_mut().push(line.to_owned()));
    let draw = |bar: &mut ScreenFrames, input: &[Input]| {
        bar.frame(620., 520., 1., input, &mut |_| {}).unwrap();
    };
    draw(&mut bar, &[Input::Text("bar".into())]);
    lines.take();
    draw(
        &mut bar,
        &[
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
        ],
    );
    assert_eq!(
        lines.take(),
        [
            r#"{"modifier":"shift","pressed":true,"type":"modifier"}"#,
            r#"{"modifier":"shift","pressed":false,"type":"modifier"}"#,
        ]
    );
    assert_eq!(bar.field().unwrap().text, "bar", "a modifier alone is never text");

    // A modifier alone does not end a capture of a key: it is reported, the
    // key that follows is taken, and neither is typed.
    bar.handle().capture_next_key();
    draw(
        &mut bar,
        &[
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Text("x".into()),
            Input::Text("y".into()),
        ],
    );
    let captured = lines.take();
    assert_eq!(
        captured[..2],
        [
            r#"{"modifier":"shift","pressed":true,"type":"modifier"}"#,
            r#"{"key":"x","physical":"x","type":"key"}"#,
        ]
    );
    assert_eq!(captured.len(), 3, "{captured:?}");
    assert_eq!(serde_json::from_str::<Value>(&captured[2]).unwrap()["change"], "bary", "the key that was captured typed nothing, and the one after it typed");
}

#[test]
fn tab_uses_the_first_matching_path_in_the_direction_of_travel() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::from_font(font, 0).unwrap();
    let ir = br#"{"version":7,"root":[
        {"kind":"button","style":{"id":"same"}},
        {"kind":"stack","axis":"row","disabled":true,"children":[{"kind":"button"}]},
        {"kind":"stack","axis":"row","style":{"id":"group"},"children":[
            {"kind":"button","style":{"id":"left"}},
            {"kind":"button","style":{"id":"right"}}]},
        {"kind":"button","style":{"id":"same"}}]}"#;
    let frame = host.frame(ir, b"{}", 320., 80., 1.).unwrap();
    for (backward, first, second) in [(false, "left", "right"), (true, "right", "left")] {
        let mut fields = inuit::Fields::new();
        let mut context = json!({});
        for key in ["same", first, second, "same", first] {
            let event = fields.focus_step(&frame, &mut context, backward).unwrap().unwrap();
            assert_eq!(event["focus"], format!("#{key}"));
        }
    }
}

#[test]
fn scripts_walk_controls_in_both_directions() {
    let steps = json!([{"press":"tab"}, {"focus":"next"}, {"focus":"back"}]);
    let focus = |name: &str| json!({"focus":name,"type":"focus"});
    assert_eq!(
        script(
            "settings/general.inui",
            "settings/default.json",
            steps.clone()
        ),
        [
            focus("#launch-at-login"),
            focus("#show-recent-apps"),
            focus("#launch-at-login")
        ]
    );
    assert_eq!(
        script("bar/bar.inui", "bar/results.json", steps),
        [
            focus("#search"),
            focus("screen/#0/body/rows[1]/#0"),
            focus("#search")
        ]
    );
}

#[test]
fn tab_outlines_one_switch_without_filling_it() {
    let mut settings = screen(
        include_str!("../../../examples/settings/general.inui"),
        include_bytes!("../../../examples/settings/default.json"),
    );
    for key in ["launch-at-login", "show-recent-apps"] {
        let mut outline = None;
        settings
            .frame(460., 420., 1., &[Input::Key(Key::Tab)], &mut |source| {
                for ring in source.records.iter().filter(|r| r.extra == 0x3b82f6ff) {
                    let [x, y, w, h] = ring.rect;
                    assert_eq!(ring.border, 1.5);
                    assert_eq!(ring.color, 0);
                    let control = [x + 1.5, y + 1.5, w - 3., h - 3.];
                    // The ring stands outside the control, and nothing fills the
                    // control it outlines: a fill that shows nothing is left
                    // out of the scene.
                    assert!(
                        source.records.iter().filter(|r| r.rect == control).all(|r| r.extra == 0x3b82f6ff || r.color & 255 == 0),
                        "the switch is outlined and not filled"
                    );
                    assert!(outline.replace(control).is_none());
                }
            })
            .unwrap();
        let control = settings.accessibility().iter().find(|c| c.focused).unwrap();
        assert!(control.path.ends_with(key));
        assert_eq!(outline, Some(control.rect));
    }
}

#[test]
fn hovering_the_keyboard_row_keeps_its_outline_until_a_field_click() {
    let mut bar = screen(
        include_str!("../../../examples/bar/bar.inui"),
        include_bytes!("../../../examples/bar/results.json"),
    );
    bar.frame(620., 520., 1., &[Input::Key(Key::Tab)], &mut |_| {})
        .unwrap();
    let [x, y, w, h] = bar.accessibility().iter().find(|c| c.focused).unwrap().rect;
    bar.frame(
        620.,
        520.,
        1.,
        &[Input::Hover(Some((x + w / 2., y + h / 2.)))],
        &mut |source| {
            assert!(
                source
                    .records
                    .windows(2)
                    .any(|p| p[0].extra == 0x3b82f6ff && p[1].color == 0x252529ff)
            );
        },
    )
    .unwrap();
    let [x, y, w, h] = bar.accessibility()[0].rect;
    bar.frame(
        620.,
        520.,
        1.,
        &[Input::Tap(x + w / 2., y + h / 2.)],
        &mut |source| {
            assert!(!source.records.iter().any(|r| r.extra == 0x3b82f6ff));
        },
    )
    .unwrap();
    assert!(bar.field().is_some());
}

#[test]
fn keyboard_focus_reveals_rows_and_restores_the_field() {
    let mut bar = screen(
        include_str!("../../../examples/bar/bar.inui"),
        include_bytes!("../../../examples/bar/results.json"),
    );
    let handle = bar.handle();
    let draw = |bar: &mut ScreenFrames, input: &[Input]| {
        let mut ring = None;
        bar.frame(620., 520., 2., input, &mut |source| {
            for r in source.records.iter().filter(|r| r.extra == 0x3b82f6ff) {
                assert_eq!(r.border, 3.);
                assert!(r.detail[0] > 0.);
                assert!(
                    r.rect[1] >= r.clip[1] - 0.001
                        && r.rect[1] + r.rect[3] <= r.clip[1] + r.clip[3] + 0.001,
                    "row {:?} outside {:?}",
                    r.rect,
                    r.clip
                );
                assert!(ring.replace(r.rect).is_none());
            }
        })
        .unwrap();
        ring
    };
    draw(&mut bar, &[Input::Text("x".into())]);
    let text = bar.field().unwrap().text;
    assert!(handle.focus_next(false) && bar.needs_frame());
    let first = draw(&mut bar, &[]).unwrap();
    assert!(bar.field().is_none() && bar.caret_rect().is_none());
    let second = draw(&mut bar, &[Input::Key(Key::Tab)]).unwrap();
    assert!(second[1] > first[1]);
    assert!(handle.focus_next(true));
    assert_eq!(draw(&mut bar, &[]), Some(first));
    draw(&mut bar, &[Input::Key(Key::BackTab)]);
    assert_eq!(bar.field().unwrap().text, text);
    assert!(bar.caret_rect().is_some());
    // Eleven rows do not fit in the 358-point scroll box. Each ring must
    // still fit inside the clip, including the last one.
    for _ in 0..11 {
        assert!(draw(&mut bar, &[Input::Key(Key::Tab)]).is_some());
    }
}

#[test]
fn focus_utilities_accompany_the_ring_and_tab_falls_through_without_controls() {
    let mut settings = screen(
        &include_str!("../../../examples/settings/general.inui").replace(
            "button #launch-at-login",
            "button #launch-at-login focus:bg-[#123456]",
        ),
        include_bytes!("../../../examples/settings/default.json"),
    );
    settings
        .frame(460., 420., 1., &[Input::Key(Key::Tab)], &mut |source| {
            assert!(source.records.iter().any(|r| r.color == 0x123456ff));
            assert!(source.records.iter().any(|r| r.extra == 0x3b82f6ff));
        })
        .unwrap();
    let lines = Rc::new(RefCell::new(Vec::new()));
    let sink = lines.clone();
    let mut plain = screen("div\n  spacer\n", b"{}")
        .on_event(move |line| sink.borrow_mut().push(line.to_owned()));
    plain
        .frame(100., 100., 1., &[Input::Key(Key::Tab)], &mut |_| {})
        .unwrap();
    assert!(!plain.handle().focus_next(false));
    assert_eq!(lines.take(), [r#"{"key":"tab","physical":"tab","type":"key"}"#]);
}

#[test]
fn enter_and_space_press_the_control_that_has_the_focus() {
    // The focus moves to the first switch, Enter presses it, the focus moves on
    // and Space presses the next switch.
    let lines = script(
        "settings/general.inui",
        "settings/default.json",
        json!([{"focus":"next"},{"press":"enter"},{"focus":"next"},{"press":"space"},{"focus":"next"},{"press":"enter"}]),
    );
    let events: Vec<&Value> = lines.iter().filter(|line| line["type"] == "event").collect();
    assert_eq!(events.len(), 3, "{lines:?}");
    assert_eq!(events.iter().map(|line| line["event"].as_str().unwrap()).collect::<Vec<_>>(), [
        "toggle:launch_at_login", "toggle:show_recent_apps", "position:top"
    ]);
    // Enter and Space are not reported as keys while they press a control.
    assert!(lines.iter().all(|line| line["key"] != "enter" && line["key"] != "space"), "{lines:?}");
    assert!(lines.iter().all(|line| line["type"] != "change"), "nothing was typed: {lines:?}");
}
