//! Inputs that share a key keep their own text and binding: two groups can
//! each hold an input with no name of its own, and both are then `#0`.

use inuit::{Change, Fields, Host, ScreenFrames};
use inuit_window::{Frames, Input, Key};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};

const GROUPS: &str = "div\n  input bind=first placeholder=\"First\"\ndiv\n  input bind=second placeholder=\"Second\"\n";

fn host() -> Host {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    Host::new(font.to_vec(), 0).unwrap()
}

#[test]
fn tab_between_two_inputs_that_share_a_key_edits_the_second() {
    let mut host = host();
    let ir = inuit_crepus::lower_for_inuit(GROUPS).unwrap().into_bytes();
    let mut context = json!({ "first": "one", "second": "two" });
    let frame = host.frame(&ir, context.to_string().as_bytes(), 300.0, 80.0, 1.0).unwrap();
    // Children of later siblings are stored first, so the inputs are put in the order of their paths.
    let mut inputs: Vec<(u32, &inuit_core::Node<'_>)> = frame.screen.nodes.iter().enumerate()
        .filter(|(_, node)| node.kind == inuit_core::tree::Kind::Input)
        .map(|(index, node)| (index as u32, node)).collect();
    inputs.sort_by(|(_, first), (_, second)| first.path.cmp(second.path));
    assert_eq!(inputs.iter().map(|(_, node)| (node.key, node.path)).collect::<Vec<_>>(), [("#0", "screen/#0/#0"), ("#0", "screen/#1/#0")]);
    let mut fields = Fields::new();
    let (index, _) = inputs[0];
    let rect = frame.layout.nodes[index as usize].rect;
    assert!(fields.focus(&frame, rect.x + 5.0, rect.y + rect.h / 2.0));
    assert_eq!(fields.focused_path(), Some("screen/#0/#0"));
    // Tab moves the ring to the second input, which has the same key, and the
    // editor goes with it.
    assert_eq!(fields.focus_step(&frame, &mut context, false).unwrap().unwrap()["focus"], "screen/#1/#0");
    assert_eq!(fields.focused_path(), Some("screen/#1/#0"), "the editor follows the ring by path, not by key");
    let change = fields.apply(&Input::Text("!".into())).unwrap().unwrap();
    assert_eq!(change, Change { key: "#0".into(), path: "screen/#1/#0".into(), value: "two!".into() });
    fields.bind(&mut context);
    assert_eq!((context["first"].clone(), context["second"].clone()), (json!("one"), json!("two!")), "the edit goes to the binding of the second input alone");

    // A screen finds the field that had the focus by its path when its data
    // is replaced.
    let lines = Rc::new(RefCell::new(Vec::new()));
    let log = lines.clone();
    let mut screen = ScreenFrames::new(host(), GROUPS, br#"{"first":"one","second":"two"}"#)
        .unwrap()
        .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    let show = |screen: &mut ScreenFrames, input: &[Input]| screen.frame(300.0, 80.0, 1.0, input, &mut |_| {}).unwrap();
    let focused = |screen: &ScreenFrames| screen.accessibility().iter().find(|control| control.focused).unwrap().path.clone();
    show(&mut screen, &[]);
    let first = focused(&screen);
    show(&mut screen, &[Input::Key(Key::Tab)]);
    let second = focused(&screen);
    assert_ne!(first, second, "the ring moves on to the other input, which has the same key");
    show(&mut screen, &[Input::Text("!".into())]);
    assert_eq!(lines.borrow()[0]["path"], json!(second), "typing goes to the input the ring is on");
    screen.handle().set_data(br#"{"first":"FIRST","second":"SECOND"}"#).unwrap();
    show(&mut screen, &[]);
    assert_eq!(focused(&screen), second, "the focus returns to the input at the same path, not to the first input with the same key");
    assert_eq!(Frames::field(&screen).unwrap().text, if second == "screen/#0/#0" { "FIRST" } else { "SECOND" });
}
