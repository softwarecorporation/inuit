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
    let bound = context.to_string();
    let frame = host.frame(&ir, bound.as_bytes(), 300.0, 80.0, 1.0).unwrap();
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
    drop(frame);
    let mut screen = ScreenFrames::new(host, GROUPS, br#"{"first":"one","second":"two"}"#)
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
    let change = lines.borrow().iter().find(|line| line["type"] == "change").unwrap().clone();
    assert_eq!(change["path"], json!(second), "typing goes to the input the ring is on");
    screen.handle().set_data(br#"{"first":"FIRST","second":"SECOND"}"#).unwrap();
    show(&mut screen, &[]);
    assert_eq!(focused(&screen), second, "the focus returns to the input at the same path, not to the first input with the same key");
    assert_eq!(Frames::field(&screen).unwrap().text, if second == "screen/#0/#0" { "FIRST" } else { "SECOND" });
}

#[test]
fn binding_whitespace_does_not_redirect_an_edit() {
    let mut host = host();
    let ir = json!({"version":7,"root":[{
        "kind":"forEach", "bind":" groups.iter() .iter()\t", "itemName":"group", "itemBody":[{
            "kind":"forEach", "bind":"\u{2009}group.tags\u{3000}. iter()", "itemName":"tag", "itemBody":[
                {"kind":"input", "bind":" tag.name "}
            ]
        }]
    }]}).to_string();
    let mut context = json!({"groups":[{"tags":[{"name":"a"}]},{"tags":[{"name":"b"},{"name":"c"}]}]});
    let data = context.to_string();
    let frame = host.frame(ir.as_bytes(), data.as_bytes(), 300., 160., 1.).unwrap();
    let field = frame.screen.nodes.last().unwrap();
    assert_eq!(field.text, "c");
    let mut fields = Fields::new();
    assert!(fields.focus_key(&frame, field.key).unwrap());
    fields.apply(&Input::Text("!".into())).unwrap();
    fields.bind(&mut context);
    assert_eq!(context["groups"], json!([{"tags":[{"name":"a"}]},{"tags":[{"name":"b"},{"name":"c!"}]}]));
    assert_eq!(field.bind, "groups[1].tags[1].name");
}

#[test]
fn enumerated_fields_write_the_value_but_never_the_index() {
    let mut host = host();
    for (list, value) in [("rows.enumerate()", "row.1"), ("rows.iter().enumerate().iter()", "row[1]"),
                          ("rows.unwrap_or_default().iter().enumerate().unwrap_or_default()", "row.1"),
                          ("rows.enumerate() . enumerate()", "row[1].1"),
                          ("rows.enumerate().enumerate()", "row.01.001")] {
        let ir = json!({"version":7,"root":[{
            "kind":"forEach", "bind":list, "itemName":"row", "itemBody":[
                {"kind":"input", "bind":"row.0"},
                {"kind":"input", "bind":format!("{value}.label")}
            ]
        }]}).to_string();
        let mut context = json!({"rows":[{"label":"a"},{"label":"b"}]});
        let data = context.to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 300., 200., 1.).unwrap();
        let [_, _, _, index, field] = frame.screen.nodes else { panic!("expected two pairs") };
        assert_eq!((index.text, field.text), ("1", "b"));
        assert_eq!((index.bind, field.bind), ("", "rows[1].label"), "{list}");
        let mut fields = Fields::new();
        assert!(fields.focus_key(&frame, field.key).unwrap());
        fields.apply(&Input::Text("!".into())).unwrap();
        fields.bind(&mut context);
        assert_eq!(context["rows"], json!([{"label":"a"},{"label":"b!"}]));
    }
}

#[test]
fn a_shared_list_inside_two_rows_has_distinct_focus_paths() {
    let mut host = host();
    let data = br#"{"rows":[1,2],"tags":["a"]}"#;
    for list in ["tags", " tags ", "tags.iter()", " tags.iter() "] {
        let ir = json!({"version":7,"root":[{
            "kind":"forEach", "bind":"rows", "itemBody":[{
                "kind":"forEach", "bind":list, "itemBody":[{"kind":"input", "bind":"item"}]
            }]
        }]}).to_string();
        let frame = host.frame(ir.as_bytes(), data, 300., 160., 1.).unwrap();
        let [_, first, second] = frame.screen.nodes else { panic!("expected two fields") };
        assert_ne!(first.path, second.path, "{list}");
        assert_eq!((first.bind, second.bind), ("tags[0]", "tags[0]"));
    }
}

#[test]
fn a_shared_middle_loop_keeps_the_outer_focus_path() {
    let mut host = host();
    let data = br#"{"rows":[1,2],"groups":[{"tags":["a"]}],"tags":["b"]}"#;
    for (list, binding) in [("group.tags", "groups[0].tags[0]"), ("tags", "tags[0]")] {
        let ir = json!({"version":7,"root":[{
            "kind":"forEach", "bind":"rows", "itemBody":[{
                "kind":"forEach", "bind":"groups", "itemName":"group", "itemBody":[{
                    "kind":"forEach", "bind":list, "itemBody":[{"kind":"input", "bind":"item"}]
                }]
            }]
        }]}).to_string();
        let frame = host.frame(ir.as_bytes(), data, 300., 160., 1.).unwrap();
        let [_, first, second] = frame.screen.nodes else { panic!("expected two fields") };
        assert_eq!((first.bind, second.bind), (binding, binding));
        let mut fields = Fields::new();
        assert!(fields.focus_key(&frame, second.key).unwrap());
        assert_ne!(fields.focused_path(), Some(first.path), "{list}");
        assert_eq!(fields.focused_path(), Some(second.path));
    }
}

#[test]
fn an_edit_inside_a_loop_is_written_to_the_item_the_input_belongs_to() {
    let mut frame_host = host();
    // An input in a loop is bound to the item of its turn, as `item.label` is.
    // Its binding says where that item lies in the context, so that its text is
    // written there and not to a field called `item` of the context.
    let rows = "div\n  for row in {rows}\n    input bind=row.label\n";
    let mut context = json!({ "rows": [{ "label": "One" }, { "label": "Two" }] });
    let ir = inuit_crepus::lower_for_inuit(rows).unwrap().into_bytes();
    let bound = context.to_string();
    let frame = frame_host.frame(&ir, bound.as_bytes(), 300.0, 120.0, 1.0).unwrap();
    let bound: Vec<(String, String)> = frame.screen.nodes.iter().filter(|node| node.kind == inuit_core::tree::Kind::Input)
        .map(|node| (node.key.to_owned(), node.bind.to_owned())).collect();
    assert_eq!(bound, [("rows[0]".to_owned(), "rows[0].label".to_owned()), ("rows[1]".to_owned(), "rows[1].label".to_owned())]);
    let mut fields = Fields::new();
    assert!(fields.focus_key(&frame, "rows[1]").unwrap());
    assert_eq!(fields.apply(&Input::Text("!".into())).unwrap().map(|change| change.value), Some("Two!".into()));
    fields.bind(&mut context);
    assert_eq!(context["rows"], json!([{ "label": "One" }, { "label": "Two!" }]));

    // A loop inside a loop: the item is named through the outer item.
    let groups = "div\n  for group in {groups}\n    for tag in {group.tags}\n      input bind=tag.name\n";
    let mut context = json!({ "groups": [{ "tags": [{ "name": "a" }] }, { "tags": [{ "name": "b" }, { "name": "c" }] }] });
    drop(frame);
    let ir = inuit_crepus::lower_for_inuit(groups).unwrap().into_bytes();
    let bound = context.to_string();
    let frame = frame_host.frame(&ir, bound.as_bytes(), 300.0, 160.0, 1.0).unwrap();
    let bound: Vec<(String, String)> = frame.screen.nodes.iter().filter(|node| node.kind == inuit_core::tree::Kind::Input)
        .map(|node| (node.key.to_owned(), node.bind.to_owned())).collect();
    assert_eq!(bound, [
        ("groups[0].tags[0]".to_owned(), "groups[0].tags[0].name".to_owned()),
        ("groups[1].tags[0]".to_owned(), "groups[1].tags[0].name".to_owned()),
        ("groups[1].tags[1]".to_owned(), "groups[1].tags[1].name".to_owned()),
    ]);
    let mut fields = Fields::new();
    assert!(fields.focus_key(&frame, "groups[1].tags[1]").unwrap());
    fields.apply(&Input::Text("!".into())).unwrap();
    fields.bind(&mut context);
    assert_eq!(context["groups"], json!([{ "tags": [{ "name": "a" }] }, { "tags": [{ "name": "b" }, { "name": "c!" }] }]));

    // An item of a list that is itself an item of a list is named after a dot,
    // because a step of an address holds one position. An address such as
    // `rows[0][1]` would be read as the list `rows` alone, and the edit would
    // replace the whole list.
    let mut host = host();
    for template in [
        "div\n  for row in {rows}\n    for cell in {row}\n      input bind=cell\n",
        "div\n  for row in {rows}\n    input bind=row[1]\n",
    ] {
        let mut context = json!({ "rows": [["a", "b"]] });
        let ir = inuit_crepus::lower_for_inuit(template).unwrap().into_bytes();
        let bound = context.to_string();
        let frame = host.frame(&ir, bound.as_bytes(), 300.0, 160.0, 1.0).unwrap();
        let index = frame.screen.nodes.iter().position(|node| node.kind == inuit_core::tree::Kind::Input && node.bind.ends_with("[0].1"))
            .expect("an input is bound to the second item of the first row");
        let rect = frame.layout.nodes[index].rect;
        let mut fields = Fields::new();
        assert!(fields.focus(&frame, rect.x + 5.0, rect.y + rect.h / 2.0));
        fields.apply(&Input::Text("!".into())).unwrap();
        fields.bind(&mut context);
        assert_eq!(context["rows"], json!([["a", "b!"]]), "the edit goes to that item, and the list stays a list");
    }
}
