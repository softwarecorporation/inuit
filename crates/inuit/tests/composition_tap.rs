use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input, Key};
use std::{cell::RefCell, rc::Rc};

#[test]
fn click_at_start_of_plain_ascii_replaces_the_selection_with_a_caret() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let host = Host::new(font.to_vec(), 0).unwrap();
    let mut app = ScreenFrames::new(host, "input #q bind=q w-60 h-12\n", br#"{"q":"abc"}"#).unwrap();
    app.frame(240., 48., 1., &[Input::Select { caret: 1, anchor: 2 }], &mut |_| {}).unwrap();
    app.frame(240., 48., 1., &[Input::Tap(13., 18.), Input::Text("X".into())], &mut |_| {}).unwrap();
    assert_eq!(app.field().unwrap().text, "Xabc");
}

#[test]
fn tapping_before_a_confirms_ni_once_before_typing_x() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let host = Host::new(font.to_vec(), 0).unwrap();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut app = ScreenFrames::new(host, "input #q bind=q w-60 h-12\n", br#"{"q":"abc"}"#).unwrap().on_event(move |line| {
        let value: serde_json::Value = serde_json::from_str(line).unwrap();
        if let Some(change) = value["change"].as_str() { log.borrow_mut().push(change.to_owned()); }
    });
    app.frame(240., 48., 1., &[Input::Marked { text: "你".into(), selected: 1..1 }], &mut |_| {}).unwrap();
    app.frame(240., 48., 1., &[Input::Tap(13., 18.), Input::Text("X".into())], &mut |_| {}).unwrap();
    assert_eq!(Frames::field(&app).unwrap().text, "Xabc你");
    assert_eq!(*changes.borrow(), ["abc你", "Xabc你"]);
}

fn draw(app: &mut ScreenFrames, inputs: &[Input]) {
    app.frame(240., 144., 1., inputs, &mut |_| {}).unwrap();
}

fn composing(changes: Rc<RefCell<Vec<String>>>) -> ScreenFrames {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let host = Host::new(font.to_vec(), 0).unwrap();
    let source = "div\n  input #search bind=q h-12\n  input #other bind=r h-12\n  input #mirror bind=q h-8\n";
    let mut app = ScreenFrames::new(host, source, br#"{"q":"","r":"other"}"#).unwrap().on_event(move |line| {
        let event: serde_json::Value = serde_json::from_str(line).unwrap();
        if let Some(change) = event["change"].as_str() { changes.borrow_mut().push(change.to_owned()); }
    });
    draw(&mut app, &[
        Input::Text("abc".into()), Input::Key(Key::SelectAll),
        Input::Marked { text: "ni".into(), selected: 2..2 },
    ]);
    app.handle().set_data(br#"{"q":"abc","r":"other"}"#).unwrap();
    draw(&mut app, &[]);
    let field = app.field().unwrap();
    assert_eq!((field.text.as_str(), field.marked), ("ni", Some((0, 2))));
    app
}

#[test]
fn blank_press_cancels_composition_and_ignores_a_late_commit() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let mut app = composing(changes.clone());
    draw(&mut app, &[Input::PressDown(12., 140.)]);
    assert!(app.field().is_none());
    draw(&mut app, &[Input::Text("你".into())]);
    assert!(app.field().is_none());
    app.handle().activate("search");
    draw(&mut app, &[]);
    let field = app.field().unwrap();
    assert_eq!((field.text.as_str(), field.marked), ("abc", None));
    assert_eq!(*changes.borrow(), ["abc"]);
}

#[test]
fn tab_and_activation_leave_only_confirmed_text() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let mut app = composing(changes.clone());
    draw(&mut app, &[Input::Key(Key::Tab)]);
    assert_eq!(app.field().unwrap().text, "other");
    app.handle().activate("search");
    draw(&mut app, &[]);
    assert_eq!(app.field().unwrap().text, "abc");
    assert_eq!(*changes.borrow(), ["abc"]);
}

#[test]
fn activating_another_editor_of_the_same_value_cancels_composition() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let mut app = composing(changes.clone());
    app.handle().activate("mirror");
    draw(&mut app, &[]);
    let field = app.field().unwrap();
    assert_eq!((field.text.as_str(), field.marked), ("abc", None));
    assert_eq!(*changes.borrow(), ["abc"]);
}

#[test]
fn queued_activations_do_not_reopen_the_preview() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let mut app = composing(changes.clone());
    app.handle().activate("other");
    app.handle().activate("search");
    draw(&mut app, &[]);
    assert_eq!(app.field().unwrap().text, "abc");
    assert_eq!(*changes.borrow(), ["abc"]);
}

#[test]
fn a_commit_before_blur_survives_without_an_echo() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let mut app = composing(changes.clone());
    draw(&mut app, &[Input::Text("你".into()), Input::PressDown(12., 140.)]);
    assert!(app.field().is_none());
    app.handle().activate("search");
    draw(&mut app, &[]);
    assert_eq!(app.field().unwrap().text, "你");
    assert_eq!(*changes.borrow(), ["abc", "你"]);
}
