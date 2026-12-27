use inuit::{Fields, Host, PressScript, replay, tree_json};
use serde_json::{Value, json};

const GENERAL: &str = include_str!("../../../examples/settings/general.inui");
const DEFAULT: &[u8] = include_bytes!("../../../examples/settings/default.json");

fn host() -> Host {
    let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    Host::new(font.to_vec(), 0).unwrap()
}

#[test]
fn overflow_centering_moves_hits_without_changing_reader_identity() {
    use inuit_window::{Frames, Input};
    use std::{cell::RefCell, rc::Rc};

    let mut ir = json!({"version":7,"root":[{"kind":"stack","axis":"row","justifyContent":"center",
        "style":{"id":"bar","width":-1,"height":60},"children":[
            {"kind":"stack","axis":"row","style":{"width":140}},
            {"kind":"button","label":"Hold","onClick":"hold","style":{"id":"held","width":100,"height":60}},
            {"kind":"text","content":"Changed","style":{"width":100}}
        ]}]});
    let mut renderer = host();
    for (classes, left) in [(json!([]), 140.), (json!(["inuit-center-overflow"]), 120.), (json!([]), 140.)] {
        ir["root"][0]["style"]["classes"] = classes;
        let bytes = serde_json::to_vec(&ir).unwrap();
        let frame = renderer.frame(&bytes, b"{}", 300., 60., 1.).unwrap();
        let tree = tree_json(&frame);
        let held = entry(&tree, "held");
        assert_eq!(held["path"], "screen/bar/held");
        assert_eq!(held["rect"], json!([left, 0., 100., 60.]));
    }

    ir["root"][0]["style"]["classes"] = json!(["inuit-center-overflow"]);
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(host(), serde_json::to_vec(&ir).unwrap(), b"{}").unwrap()
        .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    app.frame(400., 60., 1., &[], &mut |_| {}).unwrap();
    let press = app.accessibility()[0].activate.clone();
    app.frame(300., 60., 1., &[Input::Tap(130., 30.)], &mut |_| {}).unwrap();
    assert_eq!(app.reader_key(0), "screen/bar/held");
    press();
    app.frame(300., 60., 1., &[], &mut |_| {}).unwrap();
    let actions = events.take();
    assert_eq!(actions.len(), 2);
    for action in actions {
        assert_eq!(action["event"], "hold");
        assert_eq!(action["path"], "screen/bar/held");
    }
}

#[test]
fn rounded_scroll_reports_only_the_visible_part_of_each_button() {
    use inuit_window::{Frames, Input};
    use std::{cell::RefCell, rc::Rc};

    let ir = include_bytes!("../../../examples/effects/rounded.v7.json");
    let data = include_bytes!("../../../examples/effects/scrolled.json");
    let mut renderer = host();
    let frame = renderer.frame(ir, data, 160., 140., 1.25).unwrap();
    let pixels = inuit::software(&frame);
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), b"{}").unwrap()
        .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    let scroll = Input::Scroll { x: 50., y: 50., dx: 0., dy: 24. };
    app.frame(160., 140., 1.25, &[scroll], &mut |_| {}).unwrap();
    // The card cuts the left corner, the narrower scroll cuts the right.
    for (x, y, event, bgr) in [
        (6, 6, "behind", [64, 48, 32]),
        (124, 1, "behind", [64, 48, 32]),
        (50, 50, "second", [255, 153, 0]),
        (50, 137, "", [255, 255, 255]),
    ] {
        let offset = (200 * y + x) * 4;
        assert_eq!(pixels[offset..offset + 3], bgr);
        let tap = Input::Tap(x as f32 + 0.5, y as f32 + 0.5);
        app.frame(160., 140., 1.25, &[tap], &mut |_| {}).unwrap();
        assert_eq!(events.take()[0]["event"].as_str().unwrap_or_default(), event);
    }
    let tree = tree_json(&frame);
    let controls = tree["accessibility"].as_array().unwrap();
    for (row, rect) in [("#0", [0., 0., 100., 40.]), ("#1", [0., 40., 100., 56.]), ("#2/#0", [0.; 4])] {
        let path = format!("screen/base/card/rows/{row}");
        assert_eq!(app.accessibility().iter().find(|c| c.path == path).unwrap().rect, rect);
        assert_eq!(controls.iter().find(|c| c["path"] == path).unwrap()["rect"], json!(rect));
    }

    // At 63 points only one pixel row survives. Its two ends come from different arcs.
    let scroll = Input::Scroll { x: 50., y: 50., dx: 0., dy: 39. };
    app.frame(160., 140., 1.25, &[scroll], &mut |_| {}).unwrap();
    let first = app.accessibility().iter().find(|c| c.path == "screen/base/card/rows/#0").unwrap();
    assert_eq!(first.rect, [29. / 1.25, 0., 80. / 1.25, 1. / 1.25]);
    let data = br#"{"inuit":{"scroll":{"screen/base/card/rows":63}}}"#;
    let frame = renderer.frame(ir, data, 160., 140., 1.25).unwrap();
    let pixels = inuit::software(&frame);
    for x in 0..125 {
        let visible = (29..109).contains(&x);
        assert_eq!(pixels[x * 4..x * 4 + 3] != [64, 48, 32], visible, "pixel {x}");
        let tap = inuit::tap_line(&frame, x as f32 + 0.5, 0.5, Value::Null);
        assert_eq!(tap["event"], if visible { "first" } else { "behind" }, "tap {x}");
    }
}

#[test]
fn readers_get_named_pictures_and_linked_fields_as_the_value_changes() {
    use inuit_window::{Frames, Input};
    let ir = br#"{"version":7,"root":[
        {"kind":"image","alt":"Fox","style":{"id":"fox","width":20,"height":20}},
        {"kind":"image","alt":"","style":{"id":"decoration"}},
        {"kind":"text","content":"Count","style":{"id":"title","htmlFor":"qty"}},
        {"kind":"input","bind":"q","role":"spinbutton","invalid":true,"style":{"id":"qty",
          "required":true,"formMin":"1","formMax":"99","formStep":"2","formName":"quantity","inputType":"number"}}
    ]}"#;
    let data = br#"{"q":"1"}"#;
    let mut renderer = host();
    let tree = tree_json(&renderer.frame(ir, data, 300., 180., 1.).unwrap());
    assert_eq!(entry(&tree, "fox")["name"], "Fox");
    assert_eq!(entry(&tree, "title")["labelFor"], "screen/qty");
    let qty = entry(&tree, "qty");
    for (field, expected) in [("name", "Count"), ("role", "spinbutton"), ("inputType", "number"), ("formName", "quantity"),
        ("min", "1"), ("max", "99"), ("step", "2"), ("value", "1"), ("labelledBy", "screen/title")] {
        assert_eq!(qty[field], expected, "{field}");
    }
    assert_eq!((&qty["required"], &qty["invalid"]), (&json!(true), &json!(true)));
    // No field has the focus until the screen gives it one: a screen that
    // takes typing from its first frame asks for it.
    let mut app = inuit::ScreenFrames::from_ir(renderer, ir.to_vec(), data).unwrap().autofocus();
    app.frame(300., 180., 1., &[Input::Text("3".into())], &mut |_| {}).unwrap();
    let controls = app.accessibility();
    assert_eq!(controls.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Fox", "Count", "Count"]);
    assert_eq!(controls[1].semantics.label_for, controls[2].path);
    assert_eq!(controls[2].semantics.labelled_by, controls[1].path);
    assert_eq!(controls[2].value.as_deref(), Some("13"));
}

#[test]
fn a_reader_action_follows_the_row_instead_of_its_old_index() {
    use inuit_window::Frames;
    use std::{cell::RefCell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
        {"kind":"button","onClick":"open:{row.id}","labelParts":[{"kind":"expr","value":"row.name"}]}]}]}"#;
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), br#"{"rows":[{"id":7,"name":"A"},{"id":9,"name":"B"}]}"#)
        .unwrap().on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    let press = app.accessibility()[0].activate.clone();
    press();
    app.handle().set_data(br#"{"rows":[{"id":9,"name":"B"},{"id":7,"name":"A"}]}"#).unwrap();
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(events.borrow()[0]["event"], "open:7");
    assert_eq!(events.borrow()[0]["path"], "screen/rows[1]");
    // Leave the first row in place and move the action within the suffix.
    let expanded = br#"{"rows":[{"id":9,"name":"B"},{"id":3,"name":"C"},{"id":7,"name":"A"}]}"#;
    app.handle().set_data(expanded).unwrap();
    press();
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(events.borrow()[1]["path"], "screen/rows[2]");
    events.take();
    app.handle().set_data(br#"{"rows":[{"id":9,"name":"B"}]}"#).unwrap();
    press();
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    // Restoring the same identity must not revive the retired action.
    app.handle().set_data(expanded).unwrap();
    press();
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    assert!(events.borrow().is_empty());
}

#[test]
fn keyboard_focus_and_enter_follow_the_same_keyed_button() {
    use inuit_window::{Frames, Input, Key};
    use std::{cell::RefCell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
        {"kind":"button","onClick":"open:{row.id}","label":"Open"}]}]}"#;
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), br#"{"rows":[{"id":7},{"id":9}]}"#)
        .unwrap().on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    app.frame(300., 180., 1., &[Input::Key(Key::Tab)], &mut |_| {}).unwrap();
    assert!(app.accessibility()[0].focused);
    events.take();
    app.handle().set_data(br#"{"rows":[{"id":9},{"id":7}]}"#).unwrap();
    app.frame(300., 180., 1., &[Input::Key(Key::Enter)], &mut |_| {}).unwrap();
    assert_eq!(events.take(), [json!({"type":"event","event":"open:7","key":"rows[1]","path":"screen/rows[1]"})]);
    let focused = app.accessibility().iter().filter(|c| c.focused).map(|c| c.path.as_str()).collect::<Vec<_>>();
    assert_eq!(focused, ["screen/rows[1]"]);

    app.apply(&Input::Text(" ".into())).unwrap();
    app.handle().set_data(br#"{"rows":[{"id":7}]}"#).unwrap();
    let mut draws = 0;
    app.frame(300., 180., 1., &[], &mut |_| draws += 1).unwrap();
    assert_eq!(draws, 1);
    assert_eq!(events.take(), [json!({"type":"event","event":"open:7","key":"rows[0]","path":"screen/rows[0]"})]);
    assert!(app.accessibility()[0].focused);

    app.apply(&Input::Key(Key::Enter)).unwrap();
    app.handle().set_data(br#"{"rows":[{"id":11}]}"#).unwrap();
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    assert!(events.take().is_empty());
    assert!(app.accessibility().iter().all(|control| !control.focused));
}

#[test]
fn a_refused_reorder_keeps_keyboard_and_reader_on_the_published_row() {
    use inuit_window::{Frames, Input, Key};
    use std::{cell::RefCell, rc::Rc};
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let template = "div w-full\n  for row in {rows}\n    button h-[32px] w-full @click=\"open:{row.id}\"\n      \"{row.label}\"\n  span w-full\n    \"{body}\"";
    let data = |a, b, n| serde_json::to_vec(&json!({"body":"wrap me ".repeat(n), "rows":[
        {"id":a,"label":format!("row {a}")}, {"id":b,"label":format!("row {b}")}
    ]})).unwrap();
    for second in [7, 11] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let host = Host::with_room(font.to_vec(), 0, 1 << 20).unwrap();
        let mut app = inuit::ScreenFrames::new(host, template, &data(7, 9, 1)).unwrap()
            .on_event(move |line| {
                if let Some(event) = serde_json::from_str::<Value>(line).unwrap().get("event") {
                    log.borrow_mut().push(event.clone());
                }
            });
        app.show(&[Input::Key(Key::Tab)], 800., 240., 1., &mut |_| {}).unwrap();
        let press = app.accessibility()[0].activate.clone();
        app.handle().set_data(&data(9, second, 2000)).unwrap();
        // The long visible text exhausts the arena on reorder but fits on retry at the same width.
        let error = app.show(&[], 800., 240., 1., &mut |_| panic!("refused frame drew")).unwrap_err();
        assert!(error.contains("arena is full"), "{error}");
        assert!(app.accessibility()[0].focused);
        app.show(&[Input::Key(Key::Enter)], 800., 240., 1., &mut |_| {}).unwrap();
        let focused = app.accessibility().iter().find(|c| c.focused).map(|c| c.name.as_str());
        assert_eq!(focused, (second == 7).then_some("row 7"));
        let expected = if second == 7 { vec![json!("open:7")] } else { vec![] };
        assert_eq!(events.take(), expected);
        press();
        app.show(&[], 800., 240., 1., &mut |_| {}).unwrap();
        assert_eq!(events.take(), expected);
    }
}

#[test]
fn a_reader_action_follows_the_original_item_through_enumeration() {
    use inuit_window::Frames;
    use std::{cell::RefCell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows.unwrap_or_default().iter().enumerate()","itemBody":[
        {"kind":"button","onClick":"open","label":"Open"}]}]}"#;
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), br#"{"rows":[{"id":7},{"id":9}]}"#)
        .unwrap().on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    let press = app.accessibility()[0].activate.clone();
    press();
    app.handle().set_data(br#"{"rows":[{"id":9},{"id":7}]}"#).unwrap();
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(events.borrow().len(), 1);
    assert_eq!(events.borrow()[0]["path"], "screen/rows.unwrap_or_default().iter().enumerate()[1]");
    press();
    app.handle().set_data(br#"{"rows":[{"id":9},{"id":11}]}"#).unwrap();
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(events.borrow().len(), 1);
}

#[test]
fn a_retained_action_never_follows_a_same_name_replacement() {
    use inuit_window::Frames;
    use std::{cell::RefCell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemBody":[
        {"kind":"button","onClick":"open","label":"Open"}]}]}"#;
    for (before, after, expected) in [
        (json!([{"id":7},{"id":9}]), json!([{"id":9},{"id":7}]), Some("screen/rows[1]")),
        (json!([{"key":"a"}]), json!([{"key":"b"}]), None),
        (json!([{"id":7}]), json!([{"id":"7"}]), None),
        (json!([{"id":7}]), json!([{"id":7},{"id":7}]), None),
        (json!([{"id":7},{"id":7}]), json!([{"id":7}]), None),
        (json!([{"id":7},{"id":7}]), json!([{"id":7,"new":true},{"id":7}]), None),
        (json!([{"other":1}]), json!([{"other":2}]), None),
        (json!([{}]), json!([{}]), Some("screen/rows[0]")),
    ] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let data = |rows: &Value| json!({"rows":rows}).to_string();
        let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), data(&before).as_bytes())
            .unwrap().on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
        app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        let press = app.accessibility()[0].activate.clone();
        press();
        app.handle().set_data(data(&after).as_bytes()).unwrap();
        app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        assert_eq!(events.borrow().len(), usize::from(expected.is_some()), "{before} -> {after}");
        if let Some(path) = expected { assert_eq!(events.borrow()[0]["path"], path); }
    }
}

#[test]
fn a_nested_link_needs_the_right_group_even_when_the_inner_id_is_unique() {
    use inuit_window::Frames;
    use std::{cell::RefCell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"groups","itemName":"group","itemBody":[
        {"kind":"forEach","bind":"group.rows","itemBody":[{"kind":"text","parts":[
            {"kind":"literal","value":"Open","link":"open","onClick":"open"}]}]}]}]}"#;
    let data = |a, b| json!({"groups":[{"id":a,"rows":[{"id":1}]},{"id":b,"rows":[{"id":1}]}]}).to_string();
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), data(1, 2).as_bytes())
        .unwrap().on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    let press = app.accessibility()[0].activate.clone();
    for update in [data(2, 1), data(2, 3)] {
        app.handle().set_data(update.as_bytes()).unwrap();
        press();
        app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    }
    assert_eq!(events.borrow().len(), 1);
    assert_eq!(events.borrow()[0]["path"], "screen/groups[1].rows[0]/open");

    use inuit_window::{Input, Key};
    app.frame(300., 180., 1., &[Input::Key(Key::Tab)], &mut |_| {}).unwrap();
    events.take();
    app.apply(&Input::Key(Key::Enter)).unwrap();
    app.handle().set_data(data(3, 2).as_bytes()).unwrap();
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(events.borrow().len(), 1);
    assert_eq!(events.borrow()[0]["path"], "screen/groups[1].rows[0]/open");
    assert!(app.accessibility()[1].focused);
}

#[test]
fn retained_links_follow_the_anchor_not_its_visible_position() {
    use inuit_window::{Frames, Input, Key};
    use std::{cell::RefCell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"groups","itemName":"group","itemBody":[
        {"kind":"forEach","bind":"group.rows","itemName":"row","itemBody":[{"kind":"text","parts":[
            {"kind":"expr","value":"row.left","link":"left","onClick":"open"},
            {"kind":"expr","value":"row.right","link":"right","onClick":"open"}]}]}]}]}"#;
    let data = |left, right| json!({"groups":[{"id":1,"rows":[{"id":7,"left":left,"right":right}]}]}).to_string();
    for (before, after, survives) in [
        (data("Open", ""), data("", "Open"), false),
        (data("", "Open"), data("Open", "Open"), true),
    ] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), before.as_bytes())
            .unwrap().on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
        app.frame(300., 180., 1., &[Input::Key(Key::Tab)], &mut |_| {}).unwrap();
        assert!(app.accessibility()[0].focused);
        events.take();
        let press = app.accessibility()[0].activate.clone();
        app.apply(&Input::Key(Key::Enter)).unwrap();
        app.handle().set_data(after.as_bytes()).unwrap();
        press();
        app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        let events = events.take();
        assert_eq!(events.len(), if survives { 2 } else { 0 }, "{events:?}");
        for event in events { assert_eq!(event["path"], "screen/groups[0].rows[0]/right"); }
        assert!(!app.accessibility()[0].focused);
        if survives { assert!(app.accessibility()[1].focused); }
    }
}

#[test]
fn reordered_links_distinguish_key_types_and_retire_removed_actions() {
    use inuit_window::Frames;
    use std::{cell::RefCell, rc::Rc};

    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
        {"kind":"text","parts":[{"kind":"literal","value":"A","link":"a","onClick":"go"},
        {"kind":"literal","value":"B","link":"b","onClick":"go"}]}]}]}"#;
    let data = br#"{"rows":[{"id":0},{"id":1},{"id":"1"},{"key":1},{"id":2}]}"#;
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), data).unwrap()
        .on_event(move |s| sink.borrow_mut().push(serde_json::from_str::<Value>(s).unwrap()["path"].clone()));
    app.frame(320., 240., 1., &[], &mut |_| {}).unwrap();
    let presses: Vec<_> = app.accessibility().iter().skip(1).step_by(2).map(|c| c.activate.clone()).collect();
    for press in &presses { press(); }
    app.handle().set_data(br#"{"rows":[{"id":0},{"key":1},{"id":3},{"id":1},{"id":"1"}]}"#).unwrap();
    app.frame(320., 240., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(events.take(), ["screen/rows[0]/b", "screen/rows[3]/b", "screen/rows[4]/b", "screen/rows[1]/b"]);
    app.handle().set_data(data).unwrap();
    app.frame(320., 240., 1., &[], &mut |_| {}).unwrap();
    presses[4]();
    app.frame(320., 240., 1., &[], &mut |_| {}).unwrap();
    assert!(events.take().is_empty());
}

#[test]
fn sibling_links_with_one_path_keep_separate_keyboard_stops_across_retries() {
    use inuit_window::{Frames, Input, Key};
    use std::{cell::RefCell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"groups","itemName":"group","itemBody":[
        {"kind":"forEach","bind":"group.rows","itemName":"row","itemBody":[{"kind":"text","parts":[
            {"kind":"expr","value":"row.left","link":"x","onClick":"{row.action}"},
            {"kind":"expr","value":"row.gap"},
            {"kind":"expr","value":"row.right","link":"x","onClick":"open"}]}]}]},
        {"kind":"text","bind":"body","adaptive":[{"tier":1,"style":{"hidden":true}}]}]}"#;
    let data = |left, action, gap, moved, n| {
        let group = |id, left, right| json!({"id":id,"rows":[{"id":7,"left":left,"action":action,"gap":gap,"right":right}]});
        let mut groups = [group(1, left, "Open"), group(2, "", "")];
        if moved { groups.reverse(); }
        serde_json::to_vec(&json!({"groups":groups,"body":"wrap me ".repeat(n)})).unwrap()
    };
    for refuse in [false, true] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let host = Host::with_room(font.to_vec(), 0, 524_288).unwrap();
        let mut app = inuit::ScreenFrames::from_ir(host, ir.to_vec(), &data("", "other", "", false, 1)).unwrap()
            .on_event(move |line| {
                if let Some(event) = serde_json::from_str::<Value>(line).unwrap().get("event") {
                    log.borrow_mut().push(event.clone());
                }
            });
        let show = |app: &mut inuit::ScreenFrames, input: &[Input]| app.show(input, 800., 240., 1., &mut |_| {}).unwrap();
        let focused = |app: &inuit::ScreenFrames| app.accessibility().iter().filter(|c| c.focused)
            .map(|c| c.name.clone()).collect::<Vec<_>>();
        show(&mut app, &[Input::Key(Key::Tab)]);
        let saved = app.accessibility()[0].activate.clone();
        app.handle().set_data(&data("Other", "other", "", true, 2000)).unwrap();
        if refuse {
            assert!(app.show(&[], 180., 240., 1., &mut |_| panic!("refused frame drew")).is_err());
            assert_eq!(focused(&app), ["Open"]);
        }
        app.apply(&Input::Key(Key::Enter)).unwrap();
        show(&mut app, &[Input::Key(Key::Enter)]);
        assert_eq!(focused(&app), ["Open"]);
        assert_eq!(events.take(), ["open", "open"]);
        show(&mut app, &[Input::Key(Key::BackTab), Input::Key(Key::Enter)]);
        assert_eq!(focused(&app), ["Other"]);
        assert_eq!(events.take(), ["other"]);
        saved();
        show(&mut app, &[Input::Key(Key::Tab)]);
        assert_eq!(events.take(), ["open"]);
        assert_eq!(focused(&app), ["Open"]);
        // Change the byte range without changing the path, then make the identity ambiguous.
        app.handle().set_data(&data("猫", "other", "", true, 1)).unwrap();
        show(&mut app, &[Input::Key(Key::Enter)]);
        assert_eq!(focused(&app), ["Open"]);
        assert_eq!(events.take(), ["open"]);
        app.handle().set_data(&data("Open", "open", " / ", true, 1)).unwrap();
        saved();
        app.apply(&Input::Key(Key::Enter)).unwrap();
        show(&mut app, &[Input::Key(Key::Enter)]);
        assert!(focused(&app).is_empty());
        assert!(events.take().is_empty());
    }
}

#[test]
fn editing_a_link_retires_its_action_unless_it_moved_within_the_row() {
    use inuit_window::Frames;
    use std::{cell::RefCell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
        {"kind":"text","parts":[
            {"kind":"expr","value":"row.left","link":"x","onClick":"{row.action}"},
            {"kind":"expr","value":"row.right","link":"x","onClick":"open"}]}]}]}"#;
    let data = |left, action, right| json!({"rows":[{"id":1,"left":left,"action":action,"right":right}]}).to_string();
    let one = data("Open", "open", "");
    let two = data("Save", "save", "Open");
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), one.as_bytes()).unwrap()
        .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
    let original = app.reader_key(0).into_owned();
    let press = app.accessibility()[0].activate.clone();
    for (doc, part) in [(&two, 1), (&one, 0)] {
        press();
        app.handle().set_data(doc.as_bytes()).unwrap();
        app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        assert_eq!(app.reader_key(part), original);
        assert_eq!(events.take()[0]["event"], "open");
    }
    for (name, action) in [("Next", "open"), ("Next", "save"), ("Open", "open")] {
        let prior = app.reader_key(0).into_owned();
        (app.accessibility()[0].activate)();
        press();
        app.handle().set_data(data(name, action, "").as_bytes()).unwrap();
        app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        assert_eq!(app.accessibility()[0].name, name);
        assert_ne!(app.reader_key(0), prior);
        assert_ne!(app.reader_key(0), original);
        assert!(events.borrow().is_empty());
    }
}

#[test]
fn indistinguishable_links_keep_actions_only_on_unchanged_redraws() {
    use inuit_window::Frames;
    use std::{cell::Cell, rc::Rc};
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
        {"kind":"text","parts":[
            {"kind":"expr","value":"row.left","link":"x","onClick":"go"},
            {"kind":"literal","value":" / "},
            {"kind":"expr","value":"row.right","link":"x","onClick":"go"}]}]}]}"#;
    let data = |left, right, version| json!({"rows":[{"id":1,"left":left,"right":right}],"version":version}).to_string();
    let both = data("Open", "Open", 0);
    for (before, after, expected) in [
        (both.clone(), data("Open", "", 1), 0),
        (both.clone(), data("", "Open", 1), 0),
        (data("Open", "", 0), both.clone(), 0),
        (data("", "Open", 0), both.clone(), 0),
        (both.clone(), data("Open", "Open", 1), 0),
        (data("Other", "Open", 0), data("", "Open", 1), 1),
    ] {
        let hits = Rc::new(Cell::new(0));
        let log = hits.clone();
        let mut app = inuit::ScreenFrames::from_ir(host(), ir.to_vec(), before.as_bytes()).unwrap()
            .on_event(move |_| log.set(log.get() + 1));
        app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        let actions: Vec<_> = app.accessibility().iter().enumerate().filter(|(_, c)| c.name == "Open")
            .map(|(i, c)| (i, app.reader_key(i).into_owned(), c.activate.clone())).collect();
        assert_eq!(actions.len(), if before == both { 2 } else { 1 });
        for (_, _, press) in &actions { press(); }
        app.frame(301., 180., 1., &[], &mut |_| {}).unwrap();
        assert_eq!(hits.replace(0), actions.len());
        for (i, key, press) in &actions {
            assert_eq!(app.reader_key(*i).as_ref(), key);
            press();
        }
        app.handle().set_data(after.as_bytes()).unwrap();
        app.frame(301., 180., 1., &[], &mut |_| {}).unwrap();
        assert_eq!(hits.get(), expected, "{before} -> {after}");
    }
}

fn entry<'a>(tree: &'a Value, key: &str) -> &'a Value {
    let find = |section: &str| {
        tree[section]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["key"] == key)
            .unwrap_or_else(|| panic!("missing {key} in {section}"))
    };
    let element = find("elements");
    let control = find("accessibility");
    assert_eq!(control["path"], element["path"]);
    assert_eq!(control["rect"], element["rect"]);
    assert_eq!(control["label"], control["name"]);
    control
}

#[test]
fn general_names_the_nested_switch_and_reports_tab_focus() {
    let mut host = host();
    let ir = inuit_crepus::lower_for_inuit(GENERAL).unwrap();
    let frame = host.frame(ir.as_bytes(), DEFAULT, 460., 420., 2.).unwrap();
    let before = tree_json(&frame);
    let launch = entry(&before, "launch-at-login");
    assert_eq!(launch["path"], "screen/#0/launch-at-login");
    assert_eq!(launch["role"], "button");
    assert_eq!(
        launch["name"],
        "Start at sign-in Open the shelf with the desktop"
    );
    assert_eq!(launch["focused"], false);
    assert_eq!(launch["disabled"], false);
    assert_eq!(launch["pressed"], false);
    let title = before["accessibility"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "Start at sign-in")
        .unwrap();
    assert_eq!(title["role"], "text");
    assert_ne!(title["path"], launch["path"]);

    let mut fields = Fields::new();
    let mut context = serde_json::from_slice(DEFAULT).unwrap();
    fields
        .focus_step(&frame, &mut context, false)
        .unwrap()
        .unwrap();
    let data = serde_json::to_vec(&fields.drawing_context(&context)).unwrap();
    let after = tree_json(&host.frame(ir.as_bytes(), &data, 460., 420., 2.).unwrap());
    assert_eq!(entry(&after, "launch-at-login")["focused"], true);
    assert_eq!(entry(&after, "show-recent-apps")["focused"], false);
}

#[test]
fn bar_keeps_the_search_name_separate_from_the_typed_value() {
    let mut host = host();
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/bar/bar.inui")).unwrap();
    let results = include_bytes!("../../../examples/bar/results.json");
    let frame = host.frame(ir.as_bytes(), results, 620., 520., 2.).unwrap();
    let before = tree_json(&frame);
    let search = entry(&before, "search");
    assert_eq!(search["role"], "input");
    assert_eq!(search["name"], "Find a trail…");
    assert_eq!(search["value"], "");
    assert_eq!(search["focused"], false);
    assert_eq!(search["disabled"], false);
    assert_eq!(search["pressed"], false);

    let mut fields = Fields::new();
    let mut context = serde_json::from_slice(results).unwrap();
    fields
        .focus_step(&frame, &mut context, false)
        .unwrap()
        .unwrap();
    replay(
        &frame,
        &mut fields,
        &json!({"key":"search", "type":"window"}),
    )
    .unwrap();
    let data = serde_json::to_vec(&fields.drawing_context(&context)).unwrap();
    let after = tree_json(&host.frame(ir.as_bytes(), &data, 620., 520., 2.).unwrap());
    let typed = entry(&after, "search");
    assert_eq!(typed["focused"], true);
    assert_eq!(typed["name"], search["name"]);
    assert_eq!(typed["value"], "window");
}

#[test]
fn field_reports_a_press_without_a_click_handler() {
    use inuit_window::{Frames, Input};

    let mut screen = inuit::ScreenFrames::new(
        host(),
        include_str!("../../../examples/bar/bar.inui"),
        include_bytes!("../../../examples/bar/results.json"),
    )
    .unwrap()
    .on_event(|line| panic!("unexpected event: {line}"));
    screen.frame(620., 520., 2., &[], &mut |_| {}).unwrap();
    let [x, y, w, h] = screen.accessibility()[0].rect;
    let (x, y) = (2. * x + w, 2. * y + h);
    for (input, pressed) in [
        (Input::PressDown(x, y), true),
        (Input::PressUp(x, y), false),
    ] {
        screen.frame(620., 520., 2., &[input], &mut |_| {}).unwrap();
        let field = &screen.accessibility()[0];
        assert_eq!(field.name, "Find a trail…");
        assert!(field.focused);
        assert_eq!(field.pressed, pressed);
    }
}

#[test]
fn disabled_switch_is_skipped_and_press_needs_no_active_style() {
    let mut host = host();
    let template = GENERAL.replace("#launch-at-login", "#launch-at-login disabled");
    let ir = inuit_crepus::lower_for_inuit(&template).unwrap();
    let frame = host.frame(ir.as_bytes(), DEFAULT, 460., 420., 2.).unwrap();
    let mut context = serde_json::from_slice(DEFAULT).unwrap();
    let mut fields = Fields::new();
    fields
        .focus_step(&frame, &mut context, false)
        .unwrap()
        .unwrap();
    let mut pointer = PressScript::default();
    for (step, pressed) in [("press-down", true), ("press-up", false)] {
        let data = serde_json::to_vec(&fields.drawing_context(&context)).unwrap();
        let frame = host.frame(ir.as_bytes(), &data, 460., 420., 2.).unwrap();
        let action = json!({(step): "compact-mode"});
        assert!(
            pointer
                .replay(&frame, &action, &mut context, |_| {})
                .unwrap()
        );
        let data = serde_json::to_vec(&fields.drawing_context(&context)).unwrap();
        let frame = host.frame(ir.as_bytes(), &data, 460., 420., 2.).unwrap();
        let switch = frame.screen.find("compact-mode").unwrap() as usize;
        let fill = frame.screen.nodes[switch].style.background.unwrap();
        assert_eq!(fill, if pressed { 0x00000026 } else { 0 });
        let tree = tree_json(&frame);
        let disabled = entry(&tree, "launch-at-login");
        assert_eq!(disabled["disabled"], true);
        assert_eq!(disabled["focused"], false);
        assert_eq!(disabled["pressed"], false);
        assert_eq!(entry(&tree, "show-recent-apps")["focused"], true);
        assert_eq!(entry(&tree, "compact-mode")["pressed"], pressed);
    }
}

#[test]
fn explicit_label_overrides_text_and_an_unnamed_button_uses_its_key() {
    let template = r#"div
  button #close label="Close window" @click="close"
    span
      "X"
  button #refresh @click="reload"
    spacer
  input #find bind=query label="Find files" placeholder="Type here"
  input #empty bind=other
"#;
    let ir = inuit_crepus::lower_for_inuit(template).unwrap();
    let tree = tree_json(&host().frame(ir.as_bytes(), b"{}", 460., 420., 2.).unwrap());
    assert_eq!(entry(&tree, "close")["name"], "Close window");
    assert_eq!(entry(&tree, "refresh")["name"], "refresh");
    assert_eq!(entry(&tree, "find")["name"], "Find files");
    assert_eq!(entry(&tree, "empty")["name"], "empty");
}

#[test]
fn activation_targets_the_named_control_and_ignores_disabled_or_missing_keys() {
    use inuit_window::Frames;
    use std::{cell::RefCell, rc::Rc};

    let template = GENERAL.replace("#compact-mode", "#compact-mode disabled");
    let lines = Rc::new(RefCell::new(Vec::new()));
    let sink = lines.clone();
    let mut screen = inuit::ScreenFrames::new(host(), &template, DEFAULT)
        .unwrap()
        .on_event(move |line| {
            sink.borrow_mut()
                .push(serde_json::from_str::<Value>(line).unwrap())
        });
    let handle = screen.handle();
    handle.activate("compact-mode");
    handle.activate("missing");
    handle.activate("launch-at-login");
    assert!(screen.needs_frame());
    screen.frame(460., 420., 2., &[], &mut |_| {}).unwrap();
    assert_eq!(
        lines.take(),
        [json!({"type": "event", "event": "toggle:launch_at_login",
        "key": "launch-at-login", "path": "screen/#0/launch-at-login"})]
    );
    assert!(!screen.needs_frame());
}
