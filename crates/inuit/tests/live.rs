use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input, Key};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};

fn screen(source: &str, data: &[u8]) -> ScreenFrames {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    ScreenFrames::new(Host::new(font.to_vec(), 0).unwrap(), source, data).unwrap()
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
