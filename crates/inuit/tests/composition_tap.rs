use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input};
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
