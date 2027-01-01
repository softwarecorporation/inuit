use inuit::{Handler, HandlerBinding, Handlers, Host, ScreenFrames};
use inuit_window::{Frames, Input, Key};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};

fn screen(source: &str, data: &[u8]) -> ScreenFrames {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    ScreenFrames::new(Host::new(font.to_vec(), 0).unwrap(), source, data).unwrap()
}

#[test]
fn hidden_class_removes_the_button_from_layout_presses_and_reader_actions() {
    let panel = inuit_crepus::ReactScreen::parse(r#"export default function Panel(p) {
        return <div><button id="a" {...p.props} onClick="first">A</button>
            <button id="b" className="w-24 h-10" onClick="second">B</button></div>;
    }"#).unwrap();
    let render = |classes| panel.render(&json!({"props":{"className":classes}})).unwrap().into_bytes();
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = screen("div\n", b"{}")
        .on_event(move |s| log.borrow_mut().push(serde_json::from_str::<Value>(s).unwrap()));
    let draw = |app: &mut ScreenFrames, inputs: &[Input]| {
        app.frame(120., 80., 1., inputs, &mut |_| {}).unwrap();
    };
    for (classes, key, action) in [("w-24 h-10", "a", "first"), ("w-24 hidden h-10", "b", "second"), ("w-24 h-10", "a", "first")] {
        app.replace_ir(render(classes), b"{}").unwrap();
        draw(&mut app, &[]);
        let controls = app.accessibility();
        assert_eq!(controls[0].path, format!("screen/#0/{key}"));
        assert_eq!(controls[0].rect, [0., 0., 96., 40.]);
        let activate = controls[0].activate.clone();
        draw(&mut app, &[Input::PressDown(20., 20.)]);
        assert!(app.accessibility()[0].pressed);
        assert!(events.borrow().is_empty());
        draw(&mut app, &[Input::PressUp(20., 20.)]);
        activate();
        draw(&mut app, &[]);
        let actions = events.take();
        assert_eq!(actions.len(), 2);
        assert!(actions.iter().all(|event| event["event"] == action));
    }
}

#[test]
fn scrolling_from_seeded_offsets_keeps_the_other_scroller_and_the_new_zero() {
    let source = "scroll #outer h-[80px] w-full\n  scroll #inner h-[120px] w-full\n    for row in {rows}\n      button h-[40px] w-full @click=\"row:{row}\"\n        \"{row}\"\n";
    let data = br#"{"rows":["a","b","c","d","e"],"inuit":{"scroll":{"screen/outer":20,"screen/outer/inner":40}}}"#;
    let mut app = screen(source, data);
    let handle = app.handle();
    let mut check = |input: &[Input], expected: [f32; 2]| {
        app.show(input, 180., 160., 1.25, &mut |frame| {
            let offsets = ["outer", "inner"].map(|key| {
                frame.layout.nodes[frame.screen.find(key).unwrap() as usize].scroll / frame.screen.scale
            });
            assert_eq!(offsets, expected);
        }).unwrap();
    };
    check(&[Input::Scroll { x: 20., y: 10., dx: 0., dy: 36. }], [20., 76.]);
    // Layout alone took the inner offset to zero. Its seed still applies.
    handle.set_data(br#"{"rows":[],"inuit":{"scroll":{"screen/outer":20,"screen/outer/inner":40}}}"#).unwrap();
    check(&[], [20., 0.]);
    handle.set_data(data).unwrap();
    check(&[], [20., 40.]);
    check(&[Input::FingerScroll { x: 20., y: 10., dx: 0., dy: -40. }], [20., 0.]);
    check(&[], [20., 0.]);
    check(&[Input::Scroll { x: 20., y: 10., dx: 0., dy: -10. }], [10., 0.]);
}

#[test]
fn replacing_ir_retires_actions_but_keeps_the_window_connections() {
    let source = "button #save w-full h-14 @click=\"save\"\n  \"{label}\"";
    let ir = inuit_crepus::lower_for_inuit(source).unwrap().into_bytes();
    let data = br#"{"label":"Save"}"#;
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let layouts = Rc::new(std::cell::Cell::new(0));
    let count = layouts.clone();
    let mut app = screen(source, data)
        .on_event(move |s| log.borrow_mut().push(serde_json::from_str::<Value>(s).unwrap()))
        .on_layout(move |_| count.set(count.get() + 1));
    let frame = |app: &mut ScreenFrames, inputs: &[Input]| {
        app.frame(150., 56., 1., inputs, &mut |_| {}).unwrap();
    };
    let old = app.handle();
    let capture = app.key_capture().unwrap();
    frame(&mut app, &[]);
    let key = app.reader_key(0).into_owned();
    let activate = app.accessibility()[0].activate.clone();
    old.activate("save");
    old.capture_next_key();
    assert!(app.replace_ir(ir.clone(), b"[]").is_err());
    assert!(app.replace_ir(br#"{"version":7,"root":false}"#.to_vec(), data).is_err());
    assert_eq!(app.reader_key(0), key);
    assert!(capture.replace(false));
    frame(&mut app, &[]);
    assert_eq!(events.take()[0]["event"], "save");

    frame(&mut app, &[Input::PressDown(20., 20.)]);
    old.activate("save");
    old.capture_next_key();
    let before = layouts.get();
    app.replace_ir(ir, data).unwrap();
    assert!(app.needs_frame());
    assert!(app.accessibility().is_empty());
    assert!(!capture.get());
    old.capture_next_key();
    old.activate("save");
    old.set_data(br#"{"label":"Wrong"}"#).unwrap();
    activate();
    assert!(!capture.get());
    frame(&mut app, &[Input::PressUp(20., 20.)]);
    assert!(events.take().is_empty());
    assert!(layouts.get() > before);
    assert!(!app.needs_frame());
    assert_eq!(app.accessibility()[0].name, "Save");
    assert_ne!(app.reader_key(0), key);
    app.handle().capture_next_key();
    assert!(capture.replace(false));
    assert!(Rc::ptr_eq(&capture, &app.key_capture().unwrap()));
    (app.accessibility()[0].activate)();
    frame(&mut app, &[]);
    assert_eq!(events.take()[0]["event"], "save");
}

#[test]
fn repeated_rows_do_not_recycle_reader_keys_between_documents() {
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemBody":[
        {"kind":"text","parts":[{"kind":"literal","value":"A","link":"a","onClick":"go"}]}]}]}"#;
    let data = br#"{"rows":[{"id":1}]}"#;
    let mut app = screen("span\n  \"Start\"", b"{}");
    let mut keys = std::collections::HashSet::new();
    for _ in 0..3 {
        app.replace_ir(ir.to_vec(), data).unwrap();
        app.frame(150., 56., 1., &[], &mut |_| {}).unwrap();
        assert!(keys.insert(app.reader_key(0).into_owned()));
        let stale = app.accessibility()[0].activate.clone();
        app.replace_ir(ir.to_vec(), data).unwrap();
        app.frame(150., 56., 1., &[], &mut |_| {}).unwrap();
        stale();
        assert!(!app.needs_frame());
    }
}

fn editing_screen(source: &str, calls: Rc<RefCell<usize>>) -> ScreenFrames {
    let program = Handlers::new(
        &[HandlerBinding {
            event: "preview",
            export: "preview",
            argument: None,
        }],
        vec![(
            "preview",
            Handler::Action(Box::new(move |_| *calls.borrow_mut() += 1)),
        )],
    )
    .unwrap();
    screen(source, br#"{"draft":""}"#)
        .with_handlers(program)
        .on_event(|line| panic!("unexpected {line}"))
}

#[test]
fn editing_keeps_focus_when_the_accessible_name_changes() {
    if inuit_inaug::handler().is_none() {
        return;
    }
    let calls = Rc::new(RefCell::new(0));
    let mut view = editing_screen(
        r#"input #title bind=draft aria-label={draft} @input="preview""#,
        calls.clone(),
    );
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    let before = view.reader_key(0).into_owned();
    for key in ["x", "y"] {
        view.show(&[Input::Text(key.into())], 160., 96., 1., &mut |_| {})
            .unwrap();
    }
    assert_ne!(view.reader_key(0), before);
    assert_eq!(view.field().unwrap().text, "xy");
    assert_eq!(calls.take(), 2);
}

#[test]
fn editing_survives_pending_data_that_renames_and_moves_the_field() {
    if inuit_inaug::handler().is_none() {
        return;
    }
    let calls = Rc::new(RefCell::new(0));
    let mut view = editing_screen(
        r#"div
  if {draft}
    div #hint h-4
  input #title bind=draft aria-label={draft} @input="preview""#,
        calls.clone(),
    );
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    view.handle().set_data(br#"{"draft":"a"}"#).unwrap();
    view.show(&[Input::Text("x".into())], 180., 96., 1., &mut |_| {})
        .unwrap();
    assert_eq!(view.field().unwrap().text, "ax");
    assert_eq!(calls.take(), 1);
}

#[test]
fn editing_keeps_the_caret_when_a_hint_moves_a_plain_input() {
    let mut view = screen(
        r#"div
  if {draft}
    div #hint h-4
  input #title bind=draft"#,
        br#"{"draft":""}"#,
    );
    view.show(&[], 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.find("title"), Some(2));
        assert!(frame.screen.nodes[2].focused);
    })
    .unwrap();
    let original = view.accessibility()[0].rect;
    view.show(&[Input::Text("x".into())], 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.find("title"), Some(3));
        let title = &frame.screen.nodes[3];
        assert_eq!(title.text, "x");
        assert!(title.focused);
        assert!(title.caret.is_some());
    })
    .unwrap();
    let title = &view.accessibility()[0];
    assert!(title.focused);
    assert_eq!(title.value.as_deref(), Some("x"));
    assert!(title.rect[1] > original[1]);
    assert!(view.caret_rect().is_some());
    view.show(&[], 180., 96., 1., &mut |_| {}).unwrap();
    assert_eq!(view.field().unwrap().text, "x");
    assert!(view.caret_rect().is_some());
    view.show(&[Input::Key(Key::Backspace)], 180., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.find("title"), Some(2));
        let title = &frame.screen.nodes[2];
        assert!(title.text.is_empty() && title.focused && title.caret.is_some());
    })
    .unwrap();
    let mark = Input::Marked { text: "猫".into(), selected: 0..1 };
    view.show(&[mark], 180., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.find("title"), Some(3));
        let title = &frame.screen.nodes[3];
        assert!(title.focused && title.caret.unwrap().marked.is_some());
    })
    .unwrap();
    assert_eq!(view.field().unwrap().marked, Some((0, 1)));
}

#[test]
fn typing_on_the_first_frame_drops_autofocused_twin_focus() {
    let mut view = screen("div\n  input #title bind=draft\n  input #title bind=draft", br#"{"draft":"ab"}"#);
    view.show(&[Input::Text("x".into())], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(view.field().is_none() && view.caret_rect().is_none());
    assert_eq!(view.accessibility().len(), 2);
    assert!(view.accessibility().iter().all(|node| !node.focused && node.value.as_deref() == Some("abx")));
}

#[test]
fn tab_and_typing_in_one_frame_drop_twin_focus_after_the_edit() {
    for (sibling, data, expected, count) in [
        ("input #title bind=draft", r#"{"draft":"ab"}"#, "abx", 2),
        ("if {!draft}\n    input #title bind=draft", r#"{"draft":""}"#, "x", 1),
    ] {
        let source = format!("div\n  input #title bind=draft\n  {sibling}");
        let mut view = screen(&source, data.as_bytes());
        view.show(&[Input::Key(Key::Tab), Input::Text("x".into())], 160., 96., 1., &mut |_| {}).unwrap();
        assert!(view.field().is_none() && view.caret_rect().is_none());
        assert_eq!(view.accessibility().len(), count);
        assert!(view.accessibility().iter().all(|node| !node.focused && node.value.as_deref() == Some(expected)));
    }
}

#[test]
fn a_plain_twin_keeps_marked_text_until_confirmation() {
    for sibling in ["input #title bind=draft", "if {draft}\n    input #title bind=draft"] {
        let source = format!("div\n  input #title bind=draft\n  {sibling}");
        let mut view = screen(&source, br#"{"draft":""}"#);
        if sibling.starts_with("input") {
            view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
        }
        let mark = Input::Marked { text: "猫".into(), selected: 0..1 };
        view.show(&[mark], 160., 96., 1., &mut |_| {}).unwrap();
        assert_eq!(view.accessibility().len(), 2, "{sibling}");
        assert!(view.accessibility()[0].focused && !view.accessibility()[1].focused);
        assert_eq!(view.field().unwrap().marked, Some((0, 1)));
        assert_eq!(view.field().unwrap().text, "猫");
        view.show(&[Input::Unmarked], 160., 96., 1., &mut |_| {}).unwrap();
        assert!(view.field().is_none() && view.caret_rect().is_none());
        assert_eq!(view.accessibility().len(), 2);
        assert!(view.accessibility().iter().all(|node| !node.focused && node.value.as_deref() == Some("猫")));
    }
}

#[test]
fn tab_and_marked_text_in_one_frame_select_the_second_twin() {
    let mut view = screen("div\n  input #title bind=draft\n  input #title bind=draft", br#"{"draft":""}"#);
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(view.accessibility()[0].focused);
    let mark = Input::Marked { text: "猫".into(), selected: 0..1 };
    view.show(&[Input::Key(Key::Tab), mark], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(!view.accessibility()[0].focused && view.accessibility()[1].focused);
    assert_eq!(view.field().unwrap().marked, Some((0, 1)));
    assert_eq!(view.field().unwrap().text, "猫");
    view.show(&[Input::Unmarked], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(view.field().is_none() && view.caret_rect().is_none());
    assert!(view.accessibility().iter().all(|node| !node.focused && node.value.as_deref() == Some("猫")));
}

#[test]
fn the_host_applies_marked_text_to_the_twin_selected_by_tab() {
    let mut view = screen("div\n  input #title bind=draft\n  input #title bind=draft", br#"{"draft":""}"#);
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    view.show(&[Input::Key(Key::Tab)], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(view.accessibility()[1].focused);
    view.apply(&Input::Marked { text: "猫".into(), selected: 0..1 }).unwrap();
    assert_eq!(view.field().unwrap().marked, Some((0, 1)));
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(!view.accessibility()[0].focused && view.accessibility()[1].focused);
    assert_eq!(view.field().unwrap().marked, Some((0, 1)));
    assert_eq!(view.field().unwrap().text, "猫");
    view.apply(&Input::Unmarked).unwrap();
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(view.field().is_none() && view.caret_rect().is_none());
    assert!(view.accessibility().iter().all(|node| !node.focused && node.value.as_deref() == Some("猫")));
}

#[test]
fn marked_text_stays_in_the_selected_slot_when_a_twin_appears_before_the_input() {
    let source = "div\n  if {draft}\n    input #title bind=draft\n  input #title bind=draft";
    let mut view = screen(source, br#"{"draft":""}"#);
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    assert_eq!(view.accessibility().len(), 1);
    assert!(view.accessibility()[0].focused);
    view.apply(&Input::Marked { text: "猫".into(), selected: 0..1 }).unwrap();
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    assert_eq!(view.accessibility().len(), 2);
    assert!(view.accessibility()[0].focused && !view.accessibility()[1].focused);
    let [_, top, _, height] = view.accessibility()[0].rect;
    let (_, y, _, h) = view.caret_rect().unwrap();
    assert!(y >= top && y + h <= top + height);
    assert_eq!(view.field().unwrap().marked, Some((0, 1)));
    assert_eq!(view.field().unwrap().text, "猫");
}

#[test]
fn enter_uses_the_line_mode_of_the_twin_revealed_by_composition() {
    for (first, original, expected) in [("multiline", "", "\n"), ("", "multiline", "猫")] {
        let source = format!("div\n  if {{draft}}\n    input #title bind=draft {first}\n  input #title bind=draft {original}");
        let mut view = screen(&source, br#"{"draft":""}"#);
        view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
        view.apply(&Input::Marked { text: "猫".into(), selected: 0..1 }).unwrap();
        view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
        assert!(view.accessibility()[0].focused && !view.accessibility()[1].focused);
        let [_, top, _, height] = view.accessibility()[0].rect;
        let (_, y, _, h) = view.caret_rect().unwrap();
        assert!(y >= top && y + h <= top + height);
        assert_eq!(view.field().unwrap().marked, Some((0, 1)));
        view.apply(&Input::Key(Key::Enter)).unwrap();
        let field = view.field().unwrap();
        assert_eq!(field.text, expected, "{source}");
        assert_eq!(field.marked, if first == "multiline" { None } else { Some((0, 1)) });
    }
}

#[test]
fn a_caret_move_can_reveal_a_multiline_twin_in_the_selected_slot() {
    let source = "div\n  if {inuit.fields.title.caret == 1}\n    input #title bind=draft multiline\n  input #title bind=draft\n  input #title bind=draft";
    let mut view = screen(source, br#"{"draft":"ab"}"#);
    view.show(&[], 160., 144., 1., &mut |_| {}).unwrap();
    assert_eq!(view.accessibility().len(), 2);
    assert_eq!(view.field().unwrap().caret, 2);
    let left = Input::Key(Key::Move { to: inuit_core::edit::Move::Backward, extend: false });
    view.show(&[left], 160., 144., 1., &mut |_| {}).unwrap();
    assert_eq!(view.accessibility().len(), 3);
    assert!(view.accessibility()[0].focused);
    view.apply(&Input::Key(Key::Enter)).unwrap();
    assert_eq!(view.field().unwrap().text, "a\nb");
}

#[test]
fn the_host_can_cancel_marked_text_that_revealed_a_twin() {
    let source = "div\n  input #title bind=draft\n  if {draft}\n    input #title bind=draft";
    let mut view = screen(source, br#"{"draft":""}"#);
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    view.apply(&Input::Marked { text: "猫".into(), selected: 0..1 }).unwrap();
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    assert_eq!(view.accessibility().len(), 2);
    assert_eq!(view.field().unwrap().marked, Some((0, 1)));
    view.apply(&Input::Text(String::new())).unwrap();
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    assert_eq!(view.accessibility().len(), 1);
    assert!(view.accessibility()[0].focused);
    assert_eq!(view.field().unwrap().marked, None);
    assert_eq!(view.field().unwrap().text, "");
}

#[test]
fn marked_text_cannot_keep_a_removed_or_disabled_editor_open() {
    for input in ["if {!draft}\n    input #title bind=draft", "input #title bind=draft disabled={draft}"] {
        let mut view = screen(&format!("div\n  {input}"), br#"{"draft":""}"#);
        let mark = Input::Marked { text: "猫".into(), selected: 0..1 };
        view.show(&[mark], 160., 96., 1., &mut |_| {}).unwrap();
        assert!(view.field().is_none() && view.caret_rect().is_none());
        assert_eq!(view.accessibility()[0].value.as_deref(), Some(""));
        assert!(!view.accessibility()[0].focused);
    }
}

#[test]
fn moving_the_live_caret_keeps_a_twin_focused_until_typing() {
    let mut view = screen("div\n  input #title bind=draft\n  input #title bind=draft", br#"{"draft":"ab"}"#);
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    let left = Input::Key(Key::Move { to: inuit_core::edit::Move::Backward, extend: false });
    view.show(&[left], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(view.accessibility()[0].focused);
    view.show(&[Input::Text("x".into())], 160., 96., 1., &mut |_| {}).unwrap();
    assert!(view.field().is_none());
    assert!(view.accessibility().iter().all(|node| !node.focused && node.value.as_deref() == Some("axb")));
}

#[test]
fn editing_drops_ambiguous_plain_inputs_instead_of_following_a_twin() {
    for sibling in ["input #title bind=draft", "if {draft}\n    input #title bind=draft"] {
        let source = format!("div\n  if {{draft}}\n    div #hint h-4\n  input #title bind=draft\n  {sibling}");
        let mut view = screen(&source, br#"{"draft":""}"#);
        view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
        assert!(view.accessibility()[0].focused);
        view.show(&[Input::Text("x".into())], 160., 96., 1., &mut |_| {})
            .unwrap();
        assert!(view.field().is_none() && view.caret_rect().is_none());
        assert_eq!(view.accessibility().len(), 2);
        assert!(view.accessibility().iter().all(|input| !input.focused && input.value.as_deref() == Some("x")));
    }
}

#[test]
fn editing_survives_a_rename_without_a_handler_program() {
    let mut view = screen(
        r#"input #title bind=draft aria-label={draft} @input="preview""#,
        br#"{"draft":""}"#,
    );
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    let before = view.reader_key(0).into_owned();
    view.handle().set_data(br#"{"draft":"a"}"#).unwrap();
    view.show(&[Input::Text("x".into())], 160., 96., 1., &mut |_| {})
        .unwrap();
    assert_eq!(view.field().unwrap().text, "ax");
    assert_ne!(view.reader_key(0), before);
}

#[test]
fn editing_does_not_follow_an_unkeyed_replacement_after_set_data() {
    if inuit_inaug::handler().is_none() {
        return;
    }
    let calls = Rc::new(RefCell::new(0));
    let mut view = editing_screen(
        r#"div
  for row in {rows}
    input bind=row.name @input="preview""#,
        calls.clone(),
    );
    view.handle()
        .set_data(br#"{"rows":[{"name":"first"}]}"#)
        .unwrap();
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    assert_eq!(view.field().unwrap().text, "first");
    view.handle()
        .set_data(br#"{"rows":[{"name":"second"}]}"#)
        .unwrap();
    view.show(&[Input::Text("x".into())], 160., 96., 1., &mut |_| {})
        .unwrap();
    assert!(view.field().is_none());
    assert_eq!(calls.take(), 0);
}

#[test]
fn editing_survives_an_empty_resolved_event() {
    if inuit_inaug::handler().is_none() {
        return;
    }
    let calls = Rc::new(RefCell::new(0));
    let mut view = editing_screen(r#"input #title bind=draft @input="{draft}""#, calls.clone())
        .on_event(|line| {
            assert_eq!(
                serde_json::from_str::<Value>(line).unwrap()["change"],
                "preview"
            );
        });
    view.handle().set_data(br#"{"draft":"preview"}"#).unwrap();
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    let edits = [
        Input::Key(Key::SelectAll),
        Input::Key(Key::Backspace),
        Input::Text("preview".into()),
    ];
    view.show(&edits, 160., 96., 1., &mut |_| {}).unwrap();
    assert_eq!(view.field().unwrap().text, "preview");
    assert_eq!(calls.take(), 1);
}

#[test]
fn editing_drops_focus_when_an_identical_sibling_replaces_the_field() {
    if inuit_inaug::handler().is_none() {
        return;
    }
    let calls = Rc::new(RefCell::new(0));
    let mut view = editing_screen(
        r#"div
  if {!draft}
    input #title bind=draft aria-label={draft} @input="preview"
  input #title bind=draft aria-label={draft} @input="preview""#,
        calls.clone(),
    );
    view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
    view.show(
        &[Input::Text("x".into()), Input::Text("y".into())],
        160.,
        96.,
        1.,
        &mut |frame| {
            assert_eq!(frame.screen.nodes[2].text, "x");
        },
    )
    .unwrap();
    assert!(view.field().is_none());
    assert_eq!(calls.take(), 1);
}

#[test]
fn replacement_commits_handlers_and_document_together() {
    if inuit_inaug::handler().is_none() { return; }
    let source = "button #save w-full h-14 @click=\"{action}\"\n  \"{label}\"";
    let ir = inuit_crepus::lower_for_inuit(source).unwrap().into_bytes();
    let data = br#"{"action":"save","label":"Ready"}"#;
    let queue = Rc::new(RefCell::new(Vec::new()));
    let out = queue.clone();
    let program = Handlers::new(&[
        HandlerBinding { event: "save", export: "write", argument: None },
    ], vec![("write", Handler::Action(Box::new(|handle| {
        handle.set_data(br#"{"action":"save","label":"Saved"}"#).unwrap();
    })))]).unwrap().defer(move |ticket| out.borrow_mut().push(ticket));
    let mut view = screen(source, data).on_event(|line| panic!("unexpected {line}")).with_handlers(program);
    let draw = |view: &mut ScreenFrames, input: &[Input]| view.frame(150., 56., 1., input, &mut |_| {}).unwrap();
    draw(&mut view, &[Input::Tap(10., 10.)]);
    let old = view.handle();
    let reader = view.accessibility()[0].activate.clone();
    old.activate("save");
    assert!(view.replace_ir(ir.clone(), b"[]").is_err());
    assert!(view.replace_ir(b"bad".to_vec(), data).is_err());
    let error = view.replace_ir(ir.clone(), br#"{"action":"unknown","label":"New"}"#).unwrap_err();
    assert!(error.contains("unknown"));
    view.dispatch(queue.borrow()[0]).unwrap();
    draw(&mut view, &[]);
    assert_eq!(view.accessibility()[0].name, "Saved");
    assert_eq!(queue.borrow().len(), 2, "failed replacement lost queued input");

    // Even identical keys and actions must not carry a ticket across documents.
    old.activate("save");
    view.replace_ir(ir, data).unwrap();
    assert!(view.dispatch(queue.borrow()[1]).is_err());
    old.activate("save");
    reader();
    draw(&mut view, &[]);
    assert_eq!(view.accessibility()[0].name, "Ready");
    assert_eq!(queue.borrow().len(), 2, "stale activation escaped the old document");
    (view.accessibility()[0].activate)();
    draw(&mut view, &[]);
    view.dispatch(queue.borrow()[2]).unwrap();
    draw(&mut view, &[]);
    assert_eq!(view.accessibility()[0].name, "Saved", "handler used stale handle");
}

#[test]
fn two_actions_in_one_frame_have_independent_tickets() {
    if inuit_inaug::handler().is_none() { return; }
    let queue = Rc::new(RefCell::new(Vec::new()));
    let out = queue.clone();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    let program = Handlers::new(&[
        HandlerBinding { event: "left", export: "select", argument: Some("a") },
        HandlerBinding { event: "right", export: "select", argument: Some("b") },
    ], vec![("select", Handler::Text(Box::new(move |_, arg| log.borrow_mut().push(arg.to_owned()))))])
        .unwrap().defer(move |ticket| out.borrow_mut().push(ticket));
    let mut view = screen("div\n  button #one w-full h-14 @click=\"left\"\n  button #two w-full h-14 @click=\"right\"", b"{}")
        .with_handlers(program);
    view.handle().activate("one");
    view.handle().activate("two");
    view.frame(150., 112., 1., &[], &mut |_| {}).unwrap();
    let tickets = queue.borrow();
    assert_eq!(tickets.len(), 2);
    view.dispatch(tickets[1]).unwrap();
    assert!(view.dispatch(tickets[1]).is_err());
    view.dispatch(tickets[0]).unwrap();
    assert_eq!(*calls.borrow(), ["b", "a"]);
}

#[test]
fn declared_presses_update_the_same_screen_without_event_lines() {
    if inuit_inaug::handler().is_none() {
        assert!(Handlers::new(&[], vec![]).is_err());
        return;
    }
    for source in [
        "button #save w-full h-14 @click=\"save:7\"\n  \"{label}\"",
        r#"<button id="save" class="w-full h-14" @click="save:7">{label}</button>"#,
    ] {
        let screen = screen(source, br#"{"label":"Ready"}"#).on_event(|line| panic!("unexpected {line}"));
        let calls = Rc::new(RefCell::new(Vec::new()));
        let log = calls.clone();
        let program = Handlers::new(&[
            HandlerBinding { event: "save:7", export: "save", argument: Some("é:8") },
        ], vec![
            ("other", Handler::Action(Box::new(|_| panic!("wrong export")))),
            ("save", Handler::Text(Box::new(move |handle, arg| {
                log.borrow_mut().push(arg.to_owned());
                handle.set_data(br#"{"label":"Saved"}"#).unwrap();
            }))),
        ]).unwrap();
        let mut view = screen.with_handlers(program);
        let mut draw = |input: &[Input]| {
            let mut pixels = None;
            view.show(input, 150., 56., 1., &mut |frame| pixels = Some(inuit::software(frame))).unwrap();
            pixels.unwrap()
        };
        let before = draw(&[]);
        draw(&[Input::PressDown(30., 20.)]);
        draw(&[Input::PressUp(30., 20.)]);
        assert_eq!(*calls.borrow(), ["é:8"]);
        assert!(before != draw(&[]));
        draw(&[Input::Tap(30., 20.), Input::Tap(30., 20.)]);
        assert_eq!(*calls.borrow(), ["é:8", "é:8", "é:8"]);
        view.handle().activate("save");
        view.show(&[], 150., 56., 1., &mut |frame| {
            assert!(frame.screen.nodes.iter().any(|node| node.text == "Saved"));
        }).unwrap();
        assert_eq!(calls.borrow().len(), 4);
    }
}

#[test]
fn deferred_calls_are_local_single_use_and_retired_even_on_failure() {
    if inuit_inaug::handler().is_none() { return; }
    let make = || {
        let queue = Rc::new(RefCell::new(Vec::new()));
        let out = queue.clone();
        let calls = Rc::new(std::cell::Cell::new(0));
        let count = calls.clone();
        let program = Handlers::new(&[
            HandlerBinding { event: "run", export: "start", argument: None },
        ], vec![("start", Handler::Action(Box::new(move |_| count.set(count.get() + 1))))])
            .unwrap().defer(move |ticket| out.borrow_mut().push(ticket));
        let view = screen("button #run w-full h-14 @click=\"{action}\"", br#"{"action":"run"}"#);
        (view.with_handlers(program), queue, calls)
    };
    let (mut a, qa, calls) = make();
    let (mut b, qb, other) = make();
    let tap = |view: &mut ScreenFrames| view.show(&[Input::Tap(10., 10.)], 150., 56., 1., &mut |_| {}).unwrap();
    tap(&mut a);
    tap(&mut b);
    let ticket = qa.borrow()[0];
    let foreign = qb.borrow()[0];
    assert!(a.dispatch(foreign).is_err());
    a.dispatch(ticket).unwrap();
    assert!(a.dispatch(ticket).is_err());
    tap(&mut a);
    tap(&mut a);
    assert!(a.dispatch(qa.borrow()[1]).is_err());
    a.dispatch(qa.borrow()[2]).unwrap();
    assert_eq!(calls.get(), 2);
    tap(&mut a);
    a.frame(150., 56., 1., &[], &mut |_| {}).unwrap();
    assert!(a.dispatch(qa.borrow()[3]).is_err());
    assert_eq!(calls.get(), 2);
    b.handle().set_data(br#"{"action":"run:extra"}"#).unwrap();
    let error = b.show(&[], 150., 56., 1., &mut |_| panic!("invalid frame presented")).unwrap_err();
    assert!(error.contains("missing handler") && error.contains("run:extra"));
    assert!(b.dispatch(foreign).is_err());
    assert_eq!(other.get(), 0);
}

#[test]
fn all_declarations_are_checked_before_any_action() {
    if inuit_inaug::handler().is_none() { return; }
    for (name, argument, reason) in [("absent", None, "missing"), ("go", Some(""), "signature"), ("twice", None, "duplicate")] {
        let action = || Handler::Action(Box::new(|_| panic!("invalid frame dispatched")));
        let program = Handlers::new(&[
            HandlerBinding { event: "ok", export: "go", argument: None },
            HandlerBinding { event: "bad", export: name, argument },
        ], vec![("go", action()), ("twice", action()), ("twice", action())]).unwrap();
        let mut view = screen("div\n  button w-full h-14 @click=\"ok\"\n  button w-full h-14 @click=\"bad\"", b"{}")
            .with_handlers(program);
        let error = view.show(&[Input::Tap(10., 10.)], 150., 112., 1., &mut |_| panic!("paint")).unwrap_err();
        assert!(error.contains(reason) && error.contains("`bad`"), "{error}");
    }
}

#[test]
fn a_tap_sends_the_integer_shown_on_the_button() {
    for source in [
        "button #pick w-full h-14 @click=\"pick:{id}\"\n  \"{id}\"",
        r#"<button id="pick" class="w-full h-14" onClick="pick:{id}">{id}</button>"#,
    ] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let mut view = screen(source, b"{}").on_event(move |line| {
            log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap());
        });
        for id in [9_007_199_254_740_992_u64, 9_007_199_254_740_993, 100_000_000_000_000_016, u64::MAX] {
            view.handle().set_data(format!(r#"{{"id":{id}}}"#).as_bytes()).unwrap();
            view.show(&[Input::Tap(12., 12.)], 320., 56., 1., &mut |_| {}).unwrap();
            let received = events.take();
            assert_eq!(received.len(), 1);
            assert_eq!((&view.accessibility()[0].name, &received[0]["event"]),
                       (&id.to_string(), &json!(format!("pick:{id}"))));
        }
    }
}

#[test]
fn owned_handlers_keep_their_literals_and_report_only_the_first_used_duplicate() {
    if inuit_inaug::handler().is_none() { return; }
    let calls = Rc::new(RefCell::new(Vec::new()));
    let record = |name: &'static str| {
        let log = calls.clone();
        (name.to_owned(), Handler::Text(Box::new(move |_, arg| log.borrow_mut().push((name, arg.to_owned())))))
    };
    let bindings = [
        ("twice", "absent", ""), ("é", "bb", ""), ("z", "longer", "last"),
        ("aa", "x", "first"), ("bad", "dup", ""), ("twice", "x", ""),
    ].map(|(event, export, arg)| HandlerBinding {
        event: event.to_owned(), export: export.to_owned(), argument: Some(arg.to_owned()),
    });
    let program = Handlers::from_owned(Vec::from(bindings), vec![
        record("dup"), record("longer"), record("x"), record("bb"), record("dup"),
    ]).unwrap();
    let mut view = screen("div\n  for item in {items}\n    button w-full h-14 @click=\"{item.event}\"",
        br#"{"items":[{"event":"aa"},{"event":"\u00e9"},{"event":"z"}]}"#).with_handlers(program);
    let taps = [10., 70., 124.].map(|y| Input::Tap(10., y));
    view.show(&taps, 150., 168., 1., &mut |_| {}).unwrap();
    assert_eq!(calls.take(), [("x", "first".into()), ("bb", "".into()), ("longer", "last".into())]);
    for (first, second) in [("twice", "bad"), ("bad", "twice")] {
        view.handle().set_data(json!({"items":[{"event":"z"},{"event":first},{"event":second}]}).to_string().as_bytes()).unwrap();
        let error = view.show(&taps, 150., 168., 1., &mut |_| panic!("invalid frame painted")).unwrap_err();
        assert!(error.contains("duplicate") && error.contains(&format!("`{first}`")), "{error}");
        assert!(calls.borrow().is_empty());
    }
}

#[test]
fn both_template_forms_cancel_a_press_when_its_action_changes() {
    for source in [
        "button #save bg-[#4297ce] w-full h-14 @click=\"{save}\"\n  \"Save\"",
        r#"<button id="save" class="bg-[#4297ce] w-full h-14" @click="{save}">Save</button>"#,
    ] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let mut bar = screen(source, br#"{"save":"publish:42"}"#).on_event(move |line| {
            log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap());
        });
        let handle = bar.handle();
        let mut draw = |input: &[Input], fill| {
            bar.frame(150., 56., 1., input, &mut |frame| {
                assert!(frame.records.iter().any(|r| r.color == fill), "{source}: {fill:#x}");
            }).unwrap();
        };
        draw(&[], 0x4297ceff);
        draw(&[Input::PressDown(32., 20.)], 0x3a85b5ff);
        handle.set_data(br#"{"save":"publish:43"}"#).unwrap();
        draw(&[Input::PressUp(32., 20.)], 0x4297ceff);
        assert!(events.borrow().is_empty(), "{source}");
        draw(&[Input::Tap(32., 20.)], 0x4297ceff);
        assert_eq!(*events.borrow(), [json!({"event":"publish:43", "key":"save", "path":"screen/save", "type":"event"})]);
    }
}

#[test]
fn panel_events_and_data_updates() {
    let source = r#"div
  input #search bind=query h-10
  button #files @click="open" w-full h-10
    "Files"
"#;
    let data = br#"{"query":""}"#;
    let mut bar = screen(source, data);
    let handle = bar.handle();
    let lines = Rc::new(RefCell::new(Vec::new()));
    let log = lines.clone();
    let update = handle.clone();
    bar = bar.on_event(move |line| {
        assert!(!line.contains('\n'));
        let event: Value = serde_json::from_str(line).unwrap();
        if event["type"] == "change" {
            update.set_data(br#"{"query":"new"}"#).unwrap();
        }
        log.borrow_mut().push(event);
    });
    assert!(!handle.set_data(data).unwrap());
    assert!(handle.set_data(b"[]").is_err());
    assert!(!bar.needs_frame());
    let draw = &mut |source: inuit_gpu::Source<'_>| assert!(!source.records.is_empty());
    bar.frame(
        300.,
        100.,
        1.,
        &[Input::Text("a".into()), Input::Key(Key::Enter)],
        draw,
    )
    .unwrap();
    assert!(bar.caret_rect().is_some());
    assert!(bar.needs_frame());
    bar.frame(
        300.,
        100.,
        1.,
        &[Input::Text("b".into()), Input::Tap(16., 60.)],
        draw,
    )
    .unwrap();
    assert!(!bar.needs_frame());
    let events = lines.borrow();
    assert_eq!(events.len(), 4);
    assert_eq!(events[0]["change"], "a");
    assert_eq!(events[0]["key"], "search");
    assert_eq!(events[0]["type"], "change");
    assert_ne!(events[0]["id"], events[2]["id"]);
    assert_eq!(events[1], json!({"key":"enter","physical":"enter","type":"key"}));
    assert_eq!(events[2]["change"], "newb");
    assert_eq!(events[3]["type"], "event");
    assert_eq!(events[3]["event"], "open");
    assert_eq!(events[3]["key"], "files");
    assert!(events[3]["path"].as_str().unwrap().ends_with("/files"));
}

#[test]
fn a_screen_is_made_from_view_ir_as_well_as_from_a_template() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let ir = include_bytes!("../../../examples/keycap/keycap.v7.json");
    let data = include_bytes!("../../../examples/keycap/selected.json");
    let records = |screen: &mut ScreenFrames| {
        let mut count = 0;
        screen.frame(64.0, 24.0, 1.0, &[], &mut |source| count += source.records.len()).unwrap();
        count
    };
    let mut from_json = ScreenFrames::from_ir(Host::new(font.to_vec(), 0).unwrap(), ir.to_vec(), data).unwrap();
    let template = include_str!("../../../examples/keycap/keycap.inui");
    let mut from_template = ScreenFrames::new(Host::new(font.to_vec(), 0).unwrap(), template, data).unwrap();
    let drawn = records(&mut from_json);
    assert!(drawn > 0);
    assert_eq!(drawn, records(&mut from_template), "both ways of making the screen draw the same records");
    assert!(!from_json.handle().set_data(data).unwrap(), "the data it already has draws nothing new");
}

#[test]
fn hover_and_scroll_follow_visible_rows() {
    let mut bar = screen(
        include_str!("../../../examples/panel/Panel.inui"),
        include_bytes!("../../../examples/panel/data.json"),
    );
    let handle = bar.handle();
    let tapped = Rc::new(RefCell::new(Vec::new()));
    let log = tapped.clone();
    bar = bar.on_event(move |line| {
        let event: Value = serde_json::from_str(line).unwrap();
        log.borrow_mut()
            .push(event["key"].as_str().unwrap().to_owned());
    });
    let mut frame = |inputs: &[Input]| {
        let mut hover = None;
        bar.frame(376., 192., 2., inputs, &mut |source| {
            hover = source
                .records
                .iter()
                .find(|r| r.color == 0x354d77ff)
                .map(|r| r.rect);
        })
        .unwrap();
        hover
    };
    let tap = || Input::Tap(80., 160.);
    let wheel = |dy| Input::Scroll {
        x: 80.,
        y: 160.,
        dx: 0.,
        dy,
    };
    assert_eq!(frame(&[]), None);
    assert_eq!(
        frame(&[Input::Hover(Some((80., 240.)))]),
        Some([24., 200., 704., 80.])
    );
    assert_eq!(frame(&[wheel(40.), tap()]), Some([24., 120., 704., 80.]));
    frame(&[wheel(999.), tap()]);
    frame(&[wheel(-999.), tap()]);
    handle.scroll_into_view("results[4]");
    frame(&[tap()]);
    handle.scroll_into_view("results[1]");
    frame(&[tap()]);
    assert_eq!(frame(&[Input::Hover(None)]), None);
    assert_eq!(
        &*tapped.borrow(),
        &[
            "results[1]",
            "results[3]",
            "results[0]",
            "results[2]",
            "results[1]"
        ]
    );
}

#[test]
fn hiding_an_editor_drops_keyboard_and_ime_focus_but_keeps_confirmed_text() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"q","style":{"id":"q","width":100,"height":32},
        "adaptive":[{"tier":1,"style":{"hidden":true}}]}]}"#;
    for same_frame in [false, true] {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let log = changes.clone();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut app = ScreenFrames::from_ir(Host::new(font.to_vec(), 0).unwrap(), ir.to_vec(), b"{}").unwrap()
            .on_event(move |line| {
                if let Some(text) = serde_json::from_str::<Value>(line).unwrap().get("change") {
                    log.borrow_mut().push(text.clone());
                }
            });
        let tab = Input::Key(Key::Tab);
        let show = |app: &mut ScreenFrames, width, input: &[Input]| app.show(input, width, 180., 1., &mut |_| {}).unwrap();
        show(&mut app, 400., &[tab.clone(), Input::Text("a".into())]);
        show(&mut app, 500., &[Input::Marked { text: "猫".into(), selected: 0..1 }]);
        assert_eq!(app.field().unwrap().text, "a猫");
        if !same_frame { show(&mut app, 800., &[]); }
        show(&mut app, 800., &[Input::Unmarked, Input::Text("Z".into()), tab.clone()]);
        assert!(app.accessibility().is_empty() && app.field().is_none());
        app.apply(&Input::Text("x".into())).unwrap();
        show(&mut app, 400., &[]);
        assert!(app.field().is_none() && !app.accessibility()[0].focused);
        show(&mut app, 400., &[tab, Input::Text("b".into())]);
        assert_eq!(app.field().unwrap().text, "ab");
        assert_eq!(changes.take(), ["a", "ab"]);
    }
}

#[test]
fn repeated_button_paths_keep_only_the_selected_row() {
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"r","itemBody":[
        {"kind":"button","style":{"id":"x"},"onClick":"open:{r.id}","label":"Open"}]}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = ScreenFrames::from_ir(Host::new(font.to_vec(), 0).unwrap(), ir.to_vec(), br#"{"rows":[{"id":7},{"id":9}]}"#).unwrap()
        .on_event(move |s| {
            if let Some(event) = serde_json::from_str::<Value>(s).unwrap().get("event") { log.borrow_mut().push(event.clone()); }
        });
    let show = |app: &mut ScreenFrames, key| app.show(&[Input::Key(key)], 360., 180., 1., &mut |_| {}).unwrap();
    show(&mut app, Key::Tab);
    assert_eq!(app.accessibility().iter().filter(|c| c.focused).count(), 1);
    app.handle().set_data(br#"{"rows":[{"id":9},{"id":7}]}"#).unwrap();
    show(&mut app, Key::Enter);
    assert_eq!(events.take(), ["open:7"]);
    app.handle().set_data(br#"{"rows":[{"id":9}]}"#).unwrap();
    show(&mut app, Key::Enter);
    assert!(events.borrow().is_empty() && app.accessibility().iter().all(|c| !c.focused));
    show(&mut app, Key::Tab);
    app.handle().set_data(br#"{"rows":[{"id":9},{"id":9}]}"#).unwrap();
    show(&mut app, Key::Enter);
    assert!(events.borrow().is_empty());
}

#[test]
fn a_stationary_press_uses_the_row_at_button_down() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let source = "div\n  for row in {rows}\n    button h-10 w-full @click=\"open:{row.id}\"";
    let first = br#"{"rows":[{"id":7}]}"#;
    let second = br#"{"rows":[{"id":9}]}"#;
    let mut app = screen(source, first).on_event(move |line| {
        log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()["event"].clone());
    });
    let handle = app.handle();
    let mut draw = |input: &[Input]| {
        app.frame(160., 80., 1., input, &mut |_| {}).unwrap();
        app.accessibility()[0].pressed
    };
    draw(&[]);
    for (before, after) in [(None, None), (Some(second), None), (None, Some(first))] {
        assert!(!draw(&[Input::Hover(Some((12., 20.)))]));
        if let Some(data) = before { handle.set_data(data).unwrap(); }
        assert!(draw(&[Input::PressDown(12., 20.)]));
        if let Some(data) = after { handle.set_data(data).unwrap(); }
        assert!(!draw(&[Input::PressUp(12., 20.)]));
    }
    assert_eq!(events.take(), ["open:7", "open:9"]);
}

#[test]
fn a_reordered_editor_keeps_its_mark_until_its_own_parent_locks() {
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"r","itemBody":[
        {"kind":"stack","axis":"column","style":{"id":"p"},"disabled":"r.lock","children":[
            {"kind":"input","style":{"id":"x","width":160,"height":38},"bind":"r.name"}]}]}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    for select in [Input::Key(Key::BackTab), Input::Tap(150., 57.)] {
        let first = br#"{"rows":[{"id":7,"name":"Alpha"},{"id":9,"name":"Beta"}]}"#;
        let mut app = ScreenFrames::from_ir(Host::new(font.to_vec(), 0).unwrap(), ir.to_vec(), first).unwrap()
            .on_event(|s| assert!(serde_json::from_str::<Value>(s).unwrap().get("change").is_none(), "{s}"));
        let show = |app: &mut ScreenFrames, inputs: &[Input]| app.show(inputs, 360., 180., 1., &mut |_| {}).unwrap();
        show(&mut app, &[select, Input::Marked { text: "猫".into(), selected: 0..1 }]);
        app.handle().set_data(br#"{"rows":[{"id":9,"name":"Beta"},{"id":7,"name":"Alpha"}]}"#).unwrap();
        show(&mut app, &[]);
        assert_eq!(app.field().unwrap().marked, Some((4, 5)));
        assert_eq!(app.accessibility()[0].value.as_deref(), Some("Beta猫"));
        assert!(app.accessibility()[0].focused && !app.accessibility()[1].focused);
        app.handle().set_data(br#"{"rows":[{"id":9,"name":"Beta","lock":true},{"id":7,"name":"Alpha"}]}"#).unwrap();
        show(&mut app, &[Input::Text("Z".into())]);
        assert!(app.field().is_none() && app.accessibility().iter().all(|c| !c.focused));
        assert_eq!(app.accessibility()[1].value.as_deref(), Some("Alpha"));
    }
}

#[test]
fn disabling_a_parent_ends_composition_and_blocks_refocus_until_unlock() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column","disabled":"locked","children":[
        {"kind":"input","bind":"q","style":{"id":"q","width":100,"height":32}}]}]}"#;
    let locked = br#"{"locked":true,"q":"new"}"#;
    let open = br#"{"locked":false,"q":"new"}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut app = ScreenFrames::from_ir(Host::new(font.to_vec(), 0).unwrap(), ir.to_vec(), locked).unwrap()
        .autofocus().on_event(move |line| {
            if let Some(text) = serde_json::from_str::<Value>(line).unwrap().get("change") {
                log.borrow_mut().push(text.clone());
            }
        });
    let handle = app.handle();
    let show = |app: &mut ScreenFrames, input: &[Input]| app.show(input, 400., 180., 1., &mut |_| {}).unwrap();
    show(&mut app, &[]);
    assert!(app.field().is_none() && !handle.focus_next(false));
    handle.set_data(br#"{"locked":false,"q":"old"}"#).unwrap();
    show(&mut app, &[Input::Key(Key::Tab), Input::Marked { text: "猫".into(), selected: 0..1 }]);
    assert_eq!(app.field().unwrap().text, "old猫");
    let activate = app.accessibility()[0].activate.clone();
    activate();
    handle.set_data(locked).unwrap();
    show(&mut app, &[Input::Unmarked, Input::Text("Z".into())]);
    let field = &app.accessibility()[0];
    assert!(field.disabled && !field.focused && app.field().is_none());
    assert_eq!(field.value.as_deref(), Some("new"));
    let [x, y, w, h] = field.rect;
    show(&mut app, &[Input::Tap(x + w / 2., y + h / 2.), Input::Text("X".into())]);
    assert!(app.field().is_none() && changes.borrow().is_empty());
    handle.set_data(open).unwrap();
    show(&mut app, &[]);
    assert!(app.field().is_none());
    activate();
    show(&mut app, &[Input::Text("!".into())]);
    assert_eq!(changes.take(), ["new!"]);
}

#[test]
fn a_refused_layout_keeps_the_last_visible_editor_and_composition() {
    let ir = br#"{"version":7,"root":[
        {"kind":"input","bind":"q","style":{"id":"q","width":100,"height":32},"adaptive":[{"tier":1,"style":{"hidden":true}}]},
        {"kind":"input","bind":"r","style":{"id":"r","width":100,"height":32}}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let host = Host::with_room(font.to_vec(), 0, 524_288).unwrap();
    let mut app = ScreenFrames::from_ir(host, ir.to_vec(), b"{}").unwrap().on_event(|_| {});
    let tab = Input::Key(Key::Tab);
    app.show(&[tab.clone(), Input::Marked { text: "猫".into(), selected: 0..1 }], 400., 180., 1., &mut |_| {}).unwrap();
    // The wide layout hides q. The redraw after editing r runs out of room.
    let input = [tab, Input::Text("a ".repeat(12_000))];
    let err = app.show(&input, 800., 180., 1., &mut |_| panic!("refused frame drew")).unwrap_err();
    assert!(err.contains("arena is full"));
    assert_eq!(app.field().unwrap().marked, Some((0, 1)));
    assert!(app.accessibility()[0].focused);
    app.apply(&Input::Text("Z".into())).unwrap();
    app.show(&[], 400., 180., 1., &mut |_| {}).unwrap();
    assert_eq!(app.field().unwrap().text, "Z");
    assert!(app.accessibility()[0].focused);
}

#[test]
fn retrying_a_refused_data_update_keeps_later_edits_to_an_unchanged_field() {
    let ir = br#"{"version":7,"root":[
        {"kind":"input","bind":"q","style":{"id":"q","width":160,"height":32}},
        {"kind":"text","bind":"body"}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let data = |q: &str, body: &str| serde_json::to_vec(&json!({"q":q,"body":body})).unwrap();
    let long = "wrap me ".repeat(2_000);
    for (q, reset, expected) in [("B", false, "B"), ("A", true, "A"), ("A", false, "A!")] {
        let host = Host::with_room(font.to_vec(), 0, 1 << 20).unwrap();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let log = changes.clone();
        let mut app = ScreenFrames::from_ir(host, ir.to_vec(), &data("A", "short")).unwrap().autofocus()
            .on_event(move |s| log.borrow_mut().push(serde_json::from_str::<Value>(s).unwrap()["change"].clone()));
        app.show(&[], 800., 240., 1., &mut |_| {}).unwrap();
        assert!(app.handle().set_data(&data(q, &long)).unwrap());
        // The long sibling exhausts the arena before the editor sees the new model.
        let error = app.show(&[], 800., 240., 1., &mut |_| panic!("refused frame drew")).unwrap_err();
        assert!(error.contains("arena is full"), "{error}");
        app.apply(&Input::Text("!".into())).unwrap();
        assert_eq!(app.field().unwrap().text, "A!");
        if reset { assert!(app.handle().set_data(&data("A", "reset")).unwrap()); }
        app.show(&[], 800., 240., 1., &mut |_| {}).unwrap();
        let field = app.field().unwrap();
        assert_eq!((field.text.as_str(), field.caret), (expected, expected.len()));
        assert_eq!(app.accessibility()[0].value.as_deref(), Some(expected));
        assert_eq!(app.accessibility()[1].name, if reset { "reset" } else { &long });
        assert_eq!(changes.take(), ["A!"]);
    }
}

#[test]
fn a_refused_editor_switch_keeps_the_published_composition_on_retry() {
    let ir = br#"{"version":7,"root":[
        {"kind":"input","bind":"q","style":{"id":"q","width":160,"height":32}},
        {"kind":"input","bind":"r","style":{"id":"r","width":160,"height":32}},
        {"kind":"stack","axis":"column","disabled":"locked","children":[{"kind":"input","bind":"s"}]}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    for update in [false, true] {
        let host = Host::with_room(font.to_vec(), 0, 524_288).unwrap();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let log = changes.clone();
        let mut app = ScreenFrames::from_ir(host, ir.to_vec(), br#"{"q":"Q","r":"R","locked":false}"#).unwrap()
            .on_event(move |line| {
                let event: Value = serde_json::from_str(line).unwrap();
                if event.get("change").is_some() { log.borrow_mut().push(event["key"].clone()); }
            });
        let tab = Input::Key(Key::Tab);
        let mark = Input::Marked { text: "猫".into(), selected: 0..1 };
        app.show(&[tab.clone(), mark], 400., 180., 1., &mut |_| {}).unwrap();
        let prior = app.field().unwrap();
        assert_eq!(prior.marked, Some((1, 2)));
        if update { app.handle().set_data(br#"{"q":"Q","r":"R","locked":true}"#).unwrap(); }
        let input = [tab, Input::Text("a ".repeat(12_000))];
        for _ in 0..2 {
            let err = app.show(&input, 400., 180., 1., &mut |_| panic!("refused frame drew")).unwrap_err();
            assert!(err.contains("arena is full"));
            assert_eq!(changes.take(), ["r"]);
            assert!(app.accessibility()[0].focused && app.field().as_ref() == Some(&prior));
        }
        if !update {
            app.show(&[], 400., 180., 1., &mut |_| {}).unwrap();
            assert!(app.accessibility()[0].focused && app.field() == Some(prior));
        }
        app.apply(&Input::Text("!".into())).unwrap();
        app.show(&[], 400., 180., 1., &mut |_| {}).unwrap();
        assert_eq!(app.accessibility()[2].disabled, update);
        assert!(app.accessibility()[0].focused);
        assert_eq!(changes.take(), ["q"]);
        assert_eq!(app.field().unwrap().text, "Q!");
    }
}

#[test]
fn refocusing_the_same_field_does_not_undo_an_edit_before_a_refused_switch() {
    let ir = br#"{"version":7,"root":[
        {"kind":"input","bind":"q","style":{"id":"q","width":160,"height":32}},
        {"kind":"input","bind":"r","style":{"id":"r","width":160,"height":32}},
        {"kind":"text","parts":[{"kind":"literal","value":"Edit","link":"x","onClick":"edit"},
            {"kind":"literal","value":"Open","link":"x","onClick":"open"}]}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let host = Host::with_room(font.to_vec(), 0, 524_288).unwrap();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut app = ScreenFrames::from_ir(host, ir.to_vec(), br#"{"q":"Q","r":"R"}"#).unwrap()
        .on_event(move |line| {
            let event: Value = serde_json::from_str(line).unwrap();
            assert!(event.get("event").is_none());
            if event["key"] == "q" { log.borrow_mut().push(event["change"].clone()); }
        });
    let tab = Input::Key(Key::Tab);
    app.show(&[tab.clone()], 400., 180., 1., &mut |_| {}).unwrap();
    assert_eq!(app.accessibility()[2].path, app.accessibility()[3].path);
    app.handle().activate(&app.accessibility()[2].path);
    app.handle().activate("missing");
    (app.accessibility()[0].activate)();
    let input = [Input::Text("x".into()), tab, Input::Text("a ".repeat(12_000))];
    let err = app.show(&input, 400., 180., 1., &mut |_| panic!("refused frame drew")).unwrap_err();
    assert!(err.contains("arena is full"));
    assert_eq!(changes.take(), ["Qx"]);
    let field = app.field().unwrap();
    assert_eq!((field.text.as_str(), field.caret), ("Qx", 2));
    app.show(&[], 400., 180., 1., &mut |_| {}).unwrap();
    assert_eq!(app.accessibility()[0].value.as_deref(), Some("Qx"));
    assert!(changes.borrow().is_empty());
}

#[test]
fn a_refused_switch_restores_the_last_departure_from_the_original_field() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"q"},{"kind":"input","bind":"r"}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let host = Host::with_room(font.to_vec(), 0, 524_288).unwrap();
    let mut app = ScreenFrames::from_ir(host, ir.to_vec(), br#"{"q":"Q","r":"R"}"#).unwrap().on_event(|_| {});
    let tab = Input::Key(Key::Tab);
    app.show(&[tab.clone()], 400., 180., 1., &mut |_| {}).unwrap();
    let input = [
        tab.clone(), tab.clone(), Input::Text("x".into()),
        tab.clone(), tab.clone(), Input::Marked { text: "猫".into(), selected: 0..1 },
        tab.clone(), Input::Text("a ".repeat(12_000)),
    ];
    let err = app.show(&input, 400., 180., 1., &mut |_| panic!("refused frame drew")).unwrap_err();
    assert!(err.contains("arena is full"));
    let field = app.field().unwrap();
    assert_eq!(field.text, "Qx猫");
    assert_eq!(field.marked, Some((2, 3)));
    app.show(&[], 400., 180., 1., &mut |_| {}).unwrap();
    assert_eq!(app.field(), Some(field));
    app.show(&[tab.clone(), tab], 400., 180., 1., &mut |_| {}).unwrap();
    assert_eq!(app.field().unwrap().text, "Qx");
}

#[test]
fn adaptive_focus_follows_the_same_button_across_width_and_appearance_changes() {
    let mut bar = screen("button #save h-10 focus:bg-[#112233] sm:focus:bg-[#445566] dark:focus:bg-[#778899]\n  \"Save\"", b"{}");
    let handle = bar.handle();
    let mut check = |width, input: &[Input], fill| {
        bar.frame(width, 100., 1., input, &mut |frame| {
            assert!(frame.records.iter().any(|r| r.color == fill), "{width}: {fill:#x}");
        }).unwrap();
    };
    check(639., &[Input::Key(Key::Tab)], 0x112233ff);
    check(640., &[], 0x445566ff);
    handle.set_data(br#"{"inuit":{"appearance":"dark"}}"#).unwrap();
    check(640., &[], 0x778899ff);
    handle.set_data(b"{}").unwrap();
    check(639., &[], 0x112233ff);
}

#[test]
fn retained_frames_update_adaptive_classes_under_a_stationary_pointer() {
    let source = r#"div flex flex-col items-start gap-0
  button #responsive disabled={locked} w-[80px] h-[40px] bg-[#112233] hover:bg-[#99aabb] disabled:bg-[#ddeeff] sm:w-[120px] sm:bg-[#223344]
  button #appearance disabled={locked} w-[80px] h-[40px] bg-[#334455] hover:bg-[#aabbcc] light:bg-[#445566] dark:bg-[#778899]
"#;
    for scale in [1.0, 2.0] {
        let mut bar = screen(source, br#"{"locked":false}"#);
        let handle = bar.handle();
        let mut draw = |width, input: &[Input], responsive_width, fills: [u32; 2]| {
            let mut drawn = false;
            bar.frame(width, 100., scale, input, &mut |frame| {
                drawn = true;
                for (rect, color) in [
                    ([0., 0., responsive_width * scale, 40. * scale], fills[0]),
                    ([0., 40. * scale, 80. * scale, 40. * scale], fills[1]),
                ] {
                    let colors = frame.records.iter()
                        .filter(|record| record.rect == rect && record.color & 0xff != 0)
                        .map(|record| record.color)
                        .collect::<Vec<_>>();
                    assert_eq!(colors, [color], "width {width}, scale {scale}, rect {rect:?}, input {input:?}");
                }
            }).unwrap();
            assert!(drawn, "the frame emits records");
        };

        // The breakpoint uses points, even when 639 points exceed 640 pixels.
        // With no appearance in the context, light: overrides the base fill.
        draw(639., &[], 80., [0x112233ff, 0x445566ff]);
        draw(640., &[], 120., [0x223344ff, 0x445566ff]);
        draw(639., &[], 80., [0x112233ff, 0x445566ff]);
        handle.set_data(br#"{"locked":false,"inuit":{"appearance":"dark"}}"#).unwrap();
        draw(639., &[], 80., [0x112233ff, 0x778899ff]);
        handle.set_data(br#"{"locked":false,"inuit":{"appearance":"light"}}"#).unwrap();
        draw(639., &[], 80., [0x112233ff, 0x445566ff]);

        // The pointer is outside the narrow button. Resizing moves its edge
        // across that stationary pointer, without another Hover input.
        draw(639., &[Input::Hover(Some((100. * scale, 20. * scale)))], 80., [0x112233ff, 0x445566ff]);
        draw(640., &[], 120., [0x99aabbff, 0x445566ff]);
        handle.set_data(br#"{"locked":false,"inuit":{"appearance":"dark"}}"#).unwrap();
        draw(640., &[], 120., [0x99aabbff, 0x778899ff]);
        draw(639., &[], 80., [0x112233ff, 0x778899ff]);
        draw(640., &[], 120., [0x99aabbff, 0x778899ff]);

        // disabled: wins over sm: and hover:. The other button deliberately
        // has no disabled: fill: suppressing hover must reveal its dark fill.
        handle.set_data(br#"{"locked":true,"inuit":{"appearance":"dark"}}"#).unwrap();
        draw(640., &[], 120., [0xddeeffff, 0x778899ff]);
        draw(640., &[Input::Hover(Some((20. * scale, 60. * scale)))], 120., [0xddeeffff, 0x778899ff]);
        handle.set_data(br#"{"locked":false,"inuit":{"appearance":"dark"}}"#).unwrap();
        draw(640., &[], 120., [0x223344ff, 0xaabbccff]);
        handle.set_data(br#"{"locked":false,"inuit":{"appearance":"light"}}"#).unwrap();
        draw(640., &[], 120., [0x223344ff, 0xaabbccff]);
        draw(640., &[Input::Hover(None)], 120., [0x223344ff, 0x445566ff]);
        handle.set_data(br#"{"locked":false,"inuit":{"appearance":"dark"}}"#).unwrap();
        draw(640., &[], 120., [0x223344ff, 0x778899ff]);
        handle.set_data(br#"{"locked":false}"#).unwrap();
        draw(640., &[], 120., [0x223344ff, 0x445566ff]);
    }
}

#[test]
fn adaptive_states_follow_the_button_under_its_label() {
    for body in ["\n  \"Send\"", "\n  span \"Send\"", ""] {
        let source = format!("button #send label=\"Send\" disabled={{locked}} @click=\"send\" \
            w-[144px] h-[48px] p-2 justify-center items-center bg-[#112233] \
            sm:hover:bg-[#abcdef] disabled:bg-[#777777] dark:disabled:bg-[#554433]{body}\n");
        for scale in [1., 2.] {
            let mut view = screen(&source, br#"{"locked":false}"#);
            let handle = view.handle();
            let mut draw = |width, input: &[Input], fill, locked| {
                view.show(input, width, 80., scale, &mut |frame| {
                    let button = frame.screen.nodes[1];
                    assert_eq!((button.name, button.disabled), ("Send", locked));
                    assert_eq!(button.event, if locked { "" } else { "send" });
                    assert_eq!(button.style.background, Some(fill), "{source} at {width}");
                    let pixels = inuit::software(frame);
                    let offset = (24. * scale) as usize;
                    let i = (frame.layout.width as usize + 1) * offset * 4;
                    let [r, g, b, a] = fill.to_be_bytes();
                    assert_eq!(&pixels[i..i + 4], &[b, g, r, a]);
                }).unwrap();
            };
            draw(639., &[Input::Hover(Some((72. * scale, 24. * scale)))], 0x112233ff, false);
            draw(640., &[], 0xabcdefff, false);
            handle.set_data(br#"{"locked":false,"inuit":{"appearance":"dark"}}"#).unwrap();
            draw(640., &[], 0xabcdefff, false);
            handle.set_data(br#"{"locked":true,"inuit":{"appearance":"dark"}}"#).unwrap();
            draw(640., &[], 0x554433ff, true);
            handle.set_data(br#"{"locked":true,"inuit":{"appearance":"light"}}"#).unwrap();
            draw(640., &[], 0x777777ff, true);
            handle.set_data(br#"{"locked":false}"#).unwrap();
            draw(640., &[], 0xabcdefff, false);
            draw(639., &[], 0x112233ff, false);
        }
    }
}

#[test]
fn an_inactive_variant_preserves_the_empty_labels_intrinsic_size() {
    let mut view = screen(r##"div items-start
  button label="Send" p-2 text-[22px] font-semibold leading-7 text-right line-clamp-2 bg-[#445566]
  button label="Send" p-2 text-[22px] font-semibold leading-7 text-right line-clamp-2 bg-[#445566] sm:hover:bg-[#113355]
"##, b"{}");
    view.show(&[], 639., 180., 1., &mut |frame| {
        let buttons = [2, 3];
        let [a, b] = buttons.map(|i| frame.layout.nodes[i].rect);
        assert_eq!((a.w, a.h), (b.w, b.h));
        let nodes = frame.screen.nodes;
        let [a, b] = buttons.map(|i| nodes[nodes[i].first_child as usize].style);
        assert_eq!((a.text_align, a.line_clamp, a.line_height), (b.text_align, b.line_clamp, b.line_height));
        assert_eq!(b.background, None);
    }).unwrap();
}

#[test]
fn the_focused_field_is_reported_to_a_keyboard_in_utf16_units() {
    let source = r#"div
  input #search bind=query h-10
"#;
    let mut bar = screen(source, br#"{"query":""}"#);
    let show = |bar: &mut ScreenFrames, input: &[Input]| {
        bar.frame(376., 192., 2., input, &mut |_| {}).unwrap();
    };
    show(&mut bar, &[]);
    assert!(Frames::field(&bar).is_none() == false, "the first bound field takes the focus when the screen opens");
    // An input method composes a character outside the basic plane, which
    // takes two UTF-16 units, after a typed letter.
    show(&mut bar, &[Input::Text("a".into()), Input::Marked { text: "😀".into(), selected: 0..2 }]);
    let field = Frames::field(&bar).expect("the field has the focus");
    assert_eq!(field.text, "a😀");
    // The caret stands at the start of what is being composed and the anchor
    // at its end.
    assert_eq!((field.caret, field.anchor, field.marked), (1, 3, Some((1, 3))), "three units of text, with the composition from the first to the third");
    show(&mut bar, &[Input::Key(Key::SelectAll)]);
    let field = Frames::field(&bar).expect("the field still has the focus");
    assert_eq!((field.caret.min(field.anchor), field.caret.max(field.anchor)), (0, 3), "the selection covers the whole text");
    assert_eq!(field.marked, None, "a key ends the composition");
}


#[test]
fn a_finger_that_scrolls_marks_no_row_as_hovered_and_taps_nothing() {
    let tapped = Rc::new(RefCell::new(Vec::new()));
    let log = tapped.clone();
    let mut panel = screen(
        include_str!("../../../examples/panel/Panel.inui"),
        include_bytes!("../../../examples/panel/data.json"),
    )
    .on_event(move |line| {
        let event: Value = serde_json::from_str(line).unwrap();
        log.borrow_mut().push(event["key"].as_str().unwrap().to_owned());
    });
    let mut show = |inputs: &[Input]| {
        let mut hover = None;
        panel.frame(376., 192., 2., inputs, &mut |source| {
            hover = source
                .records
                .iter()
                .find(|r| r.color == 0x354d77ff)
                .map(|r| r.rect);
        })
        .unwrap();
        hover
    };
    let finger = |dy| Input::FingerScroll {
        x: 80.,
        y: 240.,
        dx: 0.,
        dy,
    };
    assert_eq!(show(&[]), None);
    // A finger touches a row and drags. The list scrolls, no row is marked as
    // hovered, and the touch is no tap when the finger lifts: the release
    // hovers nothing either.
    assert_eq!(show(&[Input::PressDown(80., 240.), finger(40.)]), None);
    assert_eq!(show(&[Input::PressUp(80., 240.)]), None);
    assert!(tapped.borrow().is_empty(), "a drag that scrolls taps nothing");
    // The drag moved the list as a wheel at the same place moves it: the row
    // that was second is now under the point a tap names.
    show(&[Input::Tap(80., 160.)]);
    assert_eq!(&*tapped.borrow(), &["results[1]"]);
    // A wheel keeps the row under the pointer hovered, as it does on a Mac.
    assert!(show(&[Input::Scroll { x: 80., y: 240., dx: 0., dy: 40. }]).is_some());
    // A finger that holds a row hovers it, and the view clears that row when
    // the finger lifts.
    show(&[Input::Hover(None)]);
    show(&[Input::PressDown(80., 240.), Input::PressUp(80., 240.)]);
    assert!(show(&[]).is_some(), "the row a finger holds stays hovered");
    assert_eq!(show(&[Input::Hover(None)]), None);

    // Escape leaves the list alone. A press after scrolling picks the new
    // row, but scrolling between down and up cancels the click.
    tapped.take();
    let wheel = |dy| Input::Scroll { x: 80., y: 160., dx: 0., dy };
    show(&[wheel(-40.), Input::Key(Key::Escape), Input::PressDown(80., 160.), Input::PressUp(80., 160.)]);
    show(&[Input::PressDown(80., 160.), wheel(40.), Input::Key(Key::Escape), Input::PressUp(80., 160.)]);
    assert_eq!(tapped.take(), ["escape", "results[1]", "escape"]);
}

#[test]
fn enter_presses_the_button_that_had_the_focus_when_enter_and_tab_come_together() {
    let source = r#"div
  button #first @click="one" w-full h-10
    "One"
  button #second @click="two" w-full h-10
    "Two"
"#;
    let mut bar = screen(source, b"{}");
    let lines = Rc::new(RefCell::new(Vec::new()));
    let log = lines.clone();
    bar = bar.on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    let focused = |bar: &ScreenFrames| bar.accessibility().iter().find(|control| control.focused).map(|control| control.path.clone());
    bar.frame(300., 100., 1., &[], &mut |_| {}).unwrap();
    assert!(focused(&bar).is_none(), "no control has the focus of the keyboard before a move");
    bar.frame(300., 100., 1., &[Input::Key(Key::Tab)], &mut |_| {}).unwrap();
    let first = focused(&bar);
    assert!(first.is_some(), "Tab gives the first button the focus of the keyboard");
    // Enter and Tab arrive in one batch: the button that had the focus is
    // pressed on the screen it had the focus on, and the ring moves on.
    bar.frame(300., 100., 1., &[Input::Key(Key::Enter), Input::Key(Key::Tab)], &mut |_| {}).unwrap();
    let events = lines.borrow();
    assert_eq!(
        events.iter().filter(|line| line["type"] == "event").map(|line| line["event"].as_str().unwrap()).collect::<Vec<_>>(),
        ["one"]
    );
    assert!(events.iter().all(|line| line["key"] != "enter"), "Enter is not a key for the program while it presses a control: {events:?}");
    assert_ne!(focused(&bar), first, "the ring moves on to the second button");
}

#[test]
fn a_control_inside_a_disabled_box_says_so_and_is_pressed_by_no_path() {
    // Crepuscularity can disable a box in View IR; a button under it cannot be used.
    let source = r#"{"version":7,"root":[{"kind":"stack","axis":"column","disabled":true,"children":[
        {"kind":"button","onClick":"inner","style":{"width":-1.0,"height":40.0},"children":[{"kind":"text","content":"Inner"}]}]}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut bar = ScreenFrames::from_ir(Host::new(font.to_vec(), 0).unwrap(), source.as_bytes().to_vec(), b"{}").unwrap();
    let lines = Rc::new(RefCell::new(Vec::new()));
    let log = lines.clone();
    bar = bar.on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    bar.frame(300., 100., 1., &[], &mut |_| {}).unwrap();
    let (disabled, activate) = {
        let control = bar.accessibility().iter().find(|control| control.path == "screen/#0/#0").expect("the button is listed");
        (control.disabled, control.activate.clone())
    };
    assert!(disabled, "a screen reader is told that the control cannot be used");
    activate();
    bar.frame(300., 100., 1., &[], &mut |_| {}).unwrap();
    assert!(lines.borrow().is_empty(), "a press by its path reaches no control inside a disabled box: {:?}", lines.borrow());
}

#[test]
fn a_host_is_told_where_the_layout_put_every_node() {
    let source = r#"div flex flex-col p-4 gap-2
  div #picture w-full h-[40px]
  span #title text-sm
    "A title"
"#;
    let mut bar = screen(source, b"{}");
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    bar = bar.on_layout(move |nodes| log.borrow_mut().push(nodes.to_vec()));
    bar.frame(300., 100., 2., &[], &mut |_| {}).unwrap();
    let nodes = seen.borrow()[0].clone();
    // Every node is given, the root among them, and each rectangle is where the
    // layout put the node, in points: the padding of 16, the room that is left
    // of a width of 300, and the line of Geist at 14 points, which is 18.2 tall.
    assert_eq!(nodes.len(), 4, "{nodes:?}");
    for (path, rect) in [
        ("screen", [0.0, 0.0, 300.0, 100.0]),
        ("screen/#0/picture", [16.0, 16.0, 268.0, 40.0]),
        ("screen/#0/title", [16.0, 64.0, 268.0, 18.2]),
    ] {
        let node = nodes.iter().find(|node| node.path == path).unwrap();
        assert!((node.rect[3] - rect[3]).abs() < 0.01 && node.rect[..3] == rect[..3], "{path}: {:?} against {rect:?}", node.rect);
    }
    assert_eq!(nodes.iter().find(|node| node.path == "screen/#0/title").unwrap().key, "title");
    // Every frame that is drawn lays the screen out again and tells the host
    // again, with the same places when nothing moved.
    bar.frame(300., 100., 2., &[], &mut |_| {}).unwrap();
    assert_eq!(seen.borrow().len(), 2);
    assert_eq!(seen.borrow()[1], nodes, "nothing moved between the two frames");
}

#[test]
fn a_node_inside_a_scrolled_list_is_given_as_it_is_seen_on_the_screen() {
    let source = "div p-4\n  scroll #list h-[100px] w-full\n    for row in {rows}\n      div h-[40px] w-full\n        \"{row}\"\n";
    let data = br#"{"rows":["one","two","three","four","five","six","seven","eight","nine","ten","eleven","twelve"]}"#;
    let mut bar = screen(source, data);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    bar = bar.on_layout(move |nodes| {
        let row = nodes.iter().find(|node| node.key == "rows[8]");
        log.borrow_mut().push(row.map(|node| node.rect));
    });
    // The box shows two rows and a half, so the ninth lies far below it.
    bar.frame(300., 300., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(seen.borrow()[0], Some([16.0, 336.0, 268.0, 40.0]));
    // Once it is scrolled into view, the rectangle is the one on the screen,
    // with the scroll of the list applied, inside the box at y 16.
    bar.handle().scroll_into_view("rows[8]");
    bar.frame(300., 300., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(seen.borrow()[1], Some([16.0, 76.0, 268.0, 40.0]));
}

#[test]
fn the_idle_cursor_follows_a_button_that_moved_on_release() {
    let mut app = screen(r#"div w-[200px]
  if {inuit.pressPath}
    div h-[40px]
  button #go @click="go" w-[160px] h-[40px] p-0
    spacer"#, b"{}");
    let mut draw = |input: &[Input]| {
        app.frame(200., 120., 1., input, &mut |_| {}).unwrap();
        app.pointing_hand()
    };
    draw(&[Input::PressDown(100., 20.)]);
    assert!(draw(&[Input::PressUp(100., 60.)]));
    assert!(!draw(&[]));
}

#[test]
fn an_idle_frame_drops_the_scroll_marker_when_release_shortens_the_list() {
    let mut app = screen(r#"div w-[200px]
  scroll #box h-[64px] w-full
    button #go @click="go" h-[64px] w-full shrink-0 p-0
      spacer
    if {inuit.pressPath}
      div h-[80px] shrink-0
  if {inuit.scroll}
    button #marker @click="state" h-[32px] w-full p-0
      spacer"#, b"{}");
    let mut draw = |input: &[Input]| {
        app.frame(200., 120., 1., input, &mut |_| {}).unwrap();
        app.accessibility().iter().any(|control| control.path.ends_with("/marker"))
    };
    draw(&[Input::PressDown(20., 20.)]);
    assert!(draw(&[Input::Scroll { x: 20., y: 20., dx: 0., dy: 20. }]));
    draw(&[Input::PressUp(20., 20.)]);
    assert!(!draw(&[]));
}

#[test]
fn a_failed_press_pass_keeps_the_published_row_actions() {
    let source = r#"div
  for row in {rows}
    if {row.selected}
      button h-10 w-full @click="close:{row.id}"
        "{row.name}"
    else
      button h-10 w-full @click="open:{row.id}"
        "{row.name}"
  if {inuit.pressPath}
    for item in {extra}
      button h-10
        "extra""#;
    let data = br#"{"rows":[{"id":7,"name":"A"},{"id":9,"name":"B"},
        {"id":11,"name":"C"},{"id":13,"name":"D"}],"extra":[]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = ScreenFrames::new(Host::with_room(font.to_vec(), 0, 160_000).unwrap(), source, data).unwrap()
        .on_event(move |s| log.borrow_mut().push(serde_json::from_str::<Value>(s).unwrap()));
    app.show(&[], 200., 120., 1., &mut |_| {}).unwrap();
    let buttons = |app: &ScreenFrames| app.accessibility().iter().enumerate()
        .filter(|(_, c)| c.role == inuit_core::tree::Role::Button)
        .map(|(i, c)| (app.reader_key(i).into_owned(), c.activate.clone())).collect::<Vec<_>>();
    let published = buttons(&app);

    // The tap sees the temporary rows. Only the press overflows.
    let fail = |app: &mut ScreenFrames, rows: &Value, event: &str| {
        app.handle().set_data(json!({"rows":rows,"extra":vec![1;100]}).to_string().as_bytes()).unwrap();
        let err = app.show(&[Input::Tap(8., 8.), Input::PressDown(8., 8.)], 200., 120., 1., &mut |_| panic!("published")).unwrap_err();
        assert!(err.contains("arena is full"));
        assert_eq!(events.take()[0]["event"], event);
        assert!(buttons(app).iter().map(|b| &b.0).eq(published.iter().map(|b| &b.0)));
    };
    let removed = json!([{"id":7,"name":"Changed"}]);
    let switched = json!([{"id":7,"name":"A","selected":true},{"id":9,"name":"Edited"},
        {"id":13,"name":"D"},{"id":11,"name":"C"}]);
    for (rows, event) in [(&switched, "close:7"), (&removed, "open:7")] {
        fail(&mut app, rows, event);
        app.handle().set_data(data).unwrap();
        for (_, press) in &published { press(); }
        app.show(&[], 200., 120., 1., &mut |_| {}).unwrap();
        assert_eq!(events.take().iter().map(|v| v["event"].as_str().unwrap()).collect::<Vec<_>>(),
            ["open:7", "open:9", "open:11", "open:13"]);
        assert!(buttons(&app).iter().map(|b| &b.0).eq(published.iter().map(|b| &b.0)));
    }

    // Retrying the changed label must not complete a press on an unpublished button.
    fail(&mut app, &removed, "open:7");
    app.handle().set_data(br#"{"rows":[{"id":7,"name":"Changed"}],"extra":[]}"#).unwrap();
    app.show(&[Input::PressUp(8., 8.)], 200., 120., 1., &mut |_| {}).unwrap();
    assert!(events.borrow().is_empty());
}

#[test]
fn a_failed_rename_keeps_the_original_row_action() {
    // Moving focus between fields with the same key inserts a node after B.
    // A's event changed before the move, but its label changes only on typing.
    let source = r#"div
  div #one
    input #focus bind=one w-full h-8
  div #two
    input #focus bind="rows.0.name" w-full h-8
  for row in {rows}
    button label="{row.name}" h-10 w-full @click="{row.event}"
      div
    if {row.hook}
      if {inuit.fields.focus}
        div"#;
    let mut ir: Value = serde_json::from_str(&inuit_crepus::lower_for_inuit(source).unwrap()).unwrap();
    // Only the final hover pass fails.
    ir["root"][0]["style"]["classes"] = json!(["hover:{"]);
    let data = |event| json!({"one":"one","rows":[
        {"id":"a","name":"Alpha","event":event,"hook":false},
        {"id":"b","name":"Beta","event":"open:b","hook":true},
        {"id":"c","name":"Cyan","event":"open:c","hook":false}
    ]}).to_string();
    let initial = data("open:a");
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = ScreenFrames::from_ir(Host::new(font.to_vec(), 0).unwrap(),
        serde_json::to_vec(&ir).unwrap(), initial.as_bytes()).unwrap().on_event(move |line| {
        let value: Value = serde_json::from_str(line).unwrap();
        if let Some(event) = value.get("event") { log.borrow_mut().push(event.clone()); }
    });
    app.show(&[], 240., 300., 1., &mut |_| {}).unwrap();
    let buttons = |app: &ScreenFrames| app.accessibility().iter().enumerate()
        .filter(|(_, c)| c.role == inuit_core::tree::Role::Button)
        .map(|(i, c)| (app.reader_key(i).into_owned(), c.name.clone())).collect::<Vec<_>>();
    let published = buttons(&app);
    let activate = app.accessibility().iter().find(|c| c.role == inuit_core::tree::Role::Button).unwrap().activate.clone();
    app.handle().set_data(data("open:a2").as_bytes()).unwrap();
    let error = app.show(&[Input::Tap(8., 16.), Input::Tap(8., 48.), Input::Text("X".into()),
        Input::Hover(Some((8., 8.)))], 240., 300., 1., &mut |_| panic!("published")).unwrap_err();
    assert!(error.contains("unclosed interpolation placeholder"), "{error}");

    app.handle().set_data(initial.as_bytes()).unwrap();
    app.show(&[Input::Hover(None)], 240., 300., 1., &mut |_| {}).unwrap();
    activate();
    app.show(&[], 240., 300., 1., &mut |_| {}).unwrap();
    assert_eq!(events.borrow().as_slice(), [json!("open:a")]);
    assert_eq!(buttons(&app), published);
}

#[test]
fn a_failed_event_edit_after_a_rename_keeps_the_held_action() {
    let source = r#"div
  input #edit bind="rows.0.event" w-full h-8
  for row in {rows}
    button h-10 w-full @click="{row.event}"
      "{row.name}""#;
    let data = |name| json!({"rows":[{"id":7,"name":name,"event":"open:7"}]}).to_string();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = ScreenFrames::new(Host::with_room(font.to_vec(), 0, 160_000).unwrap(), source,
        data("First").as_bytes()).unwrap().on_event(move |line| {
        let value: Value = serde_json::from_str(line).unwrap();
        if let Some(event) = value.get("event") { log.borrow_mut().push(event.clone()); }
    });
    app.show(&[Input::PressDown(8., 52.)], 240., 120., 1., &mut |_| {}).unwrap();

    // The first pass changes only the name. Typing replaces the event in
    // the next pass, before the last edit exhausts the arena.
    app.handle().set_data(data("Renamed").as_bytes()).unwrap();
    let error = app.show(&[Input::Tap(8., 16.), Input::Text("2".into()),
        Input::Tap(8., 16.), Input::Text("a ".repeat(4_000))], 240., 120., 1., &mut |_| panic!("published")).unwrap_err();
    assert!(error.contains("arena is full"), "{error}");
    app.handle().set_data(data("First").as_bytes()).unwrap();
    app.show(&[Input::PressUp(8., 52.)], 240., 120., 1., &mut |_| {}).unwrap();
    assert_eq!(events.borrow().as_slice(), [json!("open:7")]);
}

#[test]
fn reader_key_follows_a_row_reordered_during_scroll() {
    let source = "scroll #list h-[72px] w-full\n  for row in {rows}\n    button h-[40px] @click=\"open:{row.id}\"\n      \"{row.id}\"";
    let mut app = screen(source, br#"{"rows":[{"id":7},{"id":9},{"id":11}]}"#);
    let scroll = [Input::FingerScroll { x: 20., y: 20., dx: 0., dy: 12. }];
    let button_key = |app: &ScreenFrames, row| {
        let (index, _) = app.accessibility().iter().enumerate()
            .filter(|(_, c)| c.role == inuit_core::tree::Role::Button).nth(row).unwrap();
        app.reader_key(index).into_owned()
    };
    app.show(&scroll, 180., 120., 1., &mut |_| {}).unwrap();
    let key = button_key(&app, 0);

    app.handle().set_data(br#"{"rows":[{"id":9},{"id":7},{"id":11}]}"#).unwrap();
    app.show(&scroll, 180., 120., 1., &mut |_| {}).unwrap();
    assert_eq!(button_key(&app, 1), key);
}
