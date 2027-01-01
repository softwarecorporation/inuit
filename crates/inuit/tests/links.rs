use inuit::{Host, ScreenFrames, tap_line, tree_json};
use inuit_window::{Frames, Input, Key};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc};

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const INDENT: &str = include_str!("../../../examples/inline/links.inui");
const MARKUP: &str = include_str!("../../../examples/inline/links-html.inui");

#[test]
fn a_link_inside_a_button_keeps_its_own_reader_action() {
    let ir = inuit_crepus::lower_for_inuit(
        r#"<button onClick="open"><span>Open</span><a href="/help">Help</a></button>"#,
    ).unwrap();
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 300., 80., 1.).unwrap();
    let tree = tree_json(&frame);
    let rows = tree["accessibility"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0]["role"], "button");
    assert_eq!(rows[0]["name"], "Open Help");
    assert_eq!(rows[1]["role"], "link");
    assert_eq!(rows[1]["name"], "Help");

    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = ScreenFrames::from_ir(host, ir.into_bytes(), b"{}").unwrap()
        .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()["event"].clone()));
    app.show(&[], 300., 80., 1., &mut |_| {}).unwrap();
    assert_eq!(app.accessibility().len(), 2);
    assert_eq!(app.accessibility()[0].name, "Open Help");
    let link = &app.accessibility()[1];
    assert_eq!(link.semantics.role, "link");
    assert_eq!(link.path, rows[1]["path"]);
    (link.activate)();
    app.show(&[], 300., 80., 1., &mut |_| {}).unwrap();
    assert_eq!(events.take(), ["/help"]);
}

#[test]
fn an_equal_length_sibling_cannot_take_the_focused_links_place() {
    let ir = br#"{"version":7,"root":[{"kind":"text","parts":[
        {"kind":"expr","value":"a","link":"x","onClick":"edit"},
        {"kind":"expr","value":"b","link":"x","onClick":"open"}]}]}"#;
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut app = ScreenFrames::from_ir(host, ir.to_vec(), br#"{"a":"","b":"Open"}"#).unwrap()
        .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    app.show(&[Input::Key(Key::Tab)], 300., 80., 1., &mut |_| {}).unwrap();
    events.take();
    app.handle().set_data(br#"{"a":"Edit","b":"Open"}"#).unwrap();
    app.show(&[Input::Key(Key::Enter)], 300., 80., 1., &mut |_| {}).unwrap();
    assert_eq!(events.take()[0]["event"], "open");
    assert!(!app.accessibility()[0].focused && app.accessibility()[1].focused);
    app.handle().activate(&app.accessibility()[0].path);
    app.show(&[], 300., 80., 1., &mut |_| {}).unwrap();
    assert!(events.take().is_empty());
}

#[test]
fn repeated_text_ids_give_each_anchor_one_stop_before_the_next_button() {
    // The enclosing stack puts the child nodes in a different storage order
    // from their reading order. Both anchors have the same public path.
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column","children":[
        {"kind":"text","style":{"id":"line"},"parts":[{"kind":"literal","value":"Edit","link":"x","onClick":"edit"}]},
        {"kind":"text","style":{"id":"line"},"parts":[{"kind":"expr","value":"label","link":"x","onClick":"{action}"}]}]},
        {"kind":"button","style":{"id":"go"},"onClick":"go"}]}"#;
    for (label, action) in [("Open", "open"), ("Visit", "visit")] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let data = serde_json::json!({"label":label,"action":action}).to_string();
        let mut app = ScreenFrames::from_ir(Host::new(FONT.to_vec(), 0).unwrap(), ir.to_vec(), data.as_bytes()).unwrap()
            .on_event(move |line| {
                if let Some(event) = serde_json::from_str::<Value>(line).unwrap().get("event") {
                    log.borrow_mut().push(event.clone());
                }
            });
        let show = |app: &mut ScreenFrames, input: &[Input]| app.show(input, 300., 120., 1., &mut |_| {}).unwrap();
        for (key, name, event) in [(Key::Tab, "Edit", "edit"), (Key::Tab, label, action),
            (Key::Tab, "go", "go"), (Key::BackTab, label, action)] {
            show(&mut app, &[Input::Key(key), Input::Key(Key::Enter)]);
            let focused: Vec<_> = app.accessibility().iter().filter(|c| c.focused).map(|c| c.name.as_str()).collect();
            assert_eq!(focused, [name]);
            assert_eq!(events.take(), [event]);
        }
        let first_key = app.reader_key(0).into_owned();
        let second_key = app.reader_key(1).into_owned();
        assert_ne!(first_key, second_key);
        let lookup = |app: &ScreenFrames, key: &str| (0..app.accessibility().len()).find(|&i| app.reader_key(i) == key);
        let second = &app.accessibility()[lookup(&app, &second_key).unwrap()];
        app.handle().activate(&second.path);
        let saved = second.activate.clone();
        let first = app.accessibility()[0].activate.clone();
        saved();
        show(&mut app, &[]);
        assert_eq!(events.take(), [action]);
        assert_eq!(lookup(&app, &second_key), Some(1));
        // Both nodes now expose the same name, event and path.
        app.handle().set_data(br#"{"label":"Edit","action":"edit"}"#).unwrap();
        app.apply(&Input::Key(Key::Enter)).unwrap();
        first();
        saved();
        show(&mut app, &[]);
        assert_eq!(lookup(&app, &first_key), None);
        assert_eq!(lookup(&app, &second_key), None);
        assert_ne!(app.reader_key(0), app.reader_key(1));
        assert!(app.accessibility().iter().all(|c| !c.focused));
        assert!(events.take().is_empty());
    }
}

#[test]
fn repeated_text_ids_follow_the_keyed_row_even_after_a_refused_reorder() {
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
        {"kind":"text","style":{"id":"line"},"parts":[{"kind":"literal","value":"View","link":"x","onClick":"view:{row.id}"}]}]},
        {"kind":"text","bind":"body","adaptive":[{"tier":1,"style":{"hidden":true}}]}]}"#;
    for refuse in [false, true] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let host = Host::with_room(FONT.to_vec(), 0, 524_288).unwrap();
        let mut app = ScreenFrames::from_ir(host, ir.to_vec(), br#"{"rows":[{"id":7},{"id":9}],"body":""}"#).unwrap()
            .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()["event"].clone()));
        app.show(&[Input::Key(Key::Tab)], 800., 240., 1., &mut |_| {}).unwrap();
        events.take();
        let saved = app.accessibility()[0].activate.clone();
        let data = serde_json::json!({"rows":[{"id":9},{"id":7}],"body":"wrap me ".repeat(2000)});
        app.handle().set_data(data.to_string().as_bytes()).unwrap();
        if refuse {
            let error = app.show(&[], 180., 240., 1., &mut |_| panic!("refused frame drew")).unwrap_err();
            assert!(error.contains("arena is full"));
            assert!(app.accessibility()[0].focused && !app.accessibility()[1].focused);
        }
        app.apply(&Input::Key(Key::Enter)).unwrap();
        saved();
        app.show(&[Input::Key(Key::Enter)], 800., 240., 1., &mut |_| {}).unwrap();
        assert_eq!(events.take(), ["view:7"; 3]);
        assert!(!app.accessibility()[0].focused && app.accessibility()[1].focused);
    }
}

#[test]
fn resizing_past_a_hidden_sibling_keeps_the_focused_anchor() {
    let ir = br#"{"version":7,"root":[
        {"kind":"text","content":"prefix","adaptive":[{"tier":1,"style":{"hidden":true}}]},
        {"kind":"text","style":{"id":"line"},"parts":[{"kind":"literal","value":"Edit","link":"x","onClick":"edit"}]},
        {"kind":"text","style":{"id":"line"},"parts":[{"kind":"literal","value":"Open","link":"x","onClick":"open"}]},
        {"kind":"text","style":{"id":"line"},"parts":[{"kind":"literal","value":"Save","link":"x","onClick":"save"}]}]}"#;
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = ScreenFrames::from_ir(Host::new(FONT.to_vec(), 0).unwrap(), ir.to_vec(), b"{}").unwrap()
        .on_event(move |line| {
            if let Some(event) = serde_json::from_str::<Value>(line).unwrap().get("event") {
                log.borrow_mut().push(event.clone());
            }
        });
    let tab = Input::Key(Key::Tab);
    app.show(&[tab.clone(), tab.clone()], 320., 160., 1., &mut |_| {}).unwrap();
    for width in [800., 320.] {
        app.apply(&Input::Key(Key::Enter)).unwrap();
        app.show(&[Input::Key(Key::Enter)], width, 160., 1., &mut |_| {}).unwrap();
        assert_eq!(events.take(), ["open", "open"]);
        let focused: Vec<_> = app.accessibility().iter().filter(|c| c.focused).map(|c| c.name.as_str()).collect();
        assert_eq!(focused, ["Open"]);
    }
    app.show(&[tab, Input::Key(Key::Enter)], 320., 160., 1., &mut |_| {}).unwrap();
    assert_eq!(events.take(), ["save"]);
}

#[test]
fn a_refused_tab_into_an_editor_restores_only_the_published_link() {
    let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
        {"kind":"text","parts":[{"kind":"expr","value":"row.name","link":"x","onClick":"open"}]}]},
        {"kind":"input","bind":"q","style":{"id":"q","width":140,"height":34}}]}"#;
    let initial = br#"{"rows":[{"id":7,"name":"Open"},{"id":9,"name":""}]}"#;
    let tab = Input::Key(Key::Tab);
    for next in [initial.as_slice(), br#"{"rows":[{"id":9,"name":""},{"id":7,"name":"Open"}]}"#, br#"{"rows":[]}"#] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let host = Host::with_room(FONT.to_vec(), 0, 524_288).unwrap();
        let mut app = ScreenFrames::from_ir(host, ir.to_vec(), initial).unwrap().on_event(move |line| {
            if let Some(event) = serde_json::from_str::<Value>(line).unwrap().get("event") {
                log.borrow_mut().push(event.clone());
            }
        });
        app.show(&[tab.clone()], 800., 144., 1., &mut |_| {}).unwrap();
        app.handle().set_data(next).unwrap();
        let input = [tab.clone(), Input::Text("a ".repeat(12_000))];
        let error = app.show(&input, 800., 144., 1., &mut |_| panic!("refused frame drew")).unwrap_err();
        assert!(error.contains("arena is full"));
        assert!(app.field().is_none());
        app.handle().set_data(initial).unwrap();
        app.apply(&Input::Key(Key::Enter)).unwrap();
        app.show(&[Input::Text(" ".into()), Input::Text("Z".into())], 800., 144., 1., &mut |_| {}).unwrap();
        assert_eq!(events.take(), ["open", "open"]);
        assert!(app.field().is_none());
        assert!(app.accessibility()[0].focused);
        app.show(&[tab.clone()], 800., 144., 1., &mut |_| {}).unwrap();
        assert_eq!(app.field().unwrap().text, "");
    }
}

#[test]
fn plain_links_answer_before_focus() {
    let face = inuit_text::Face::new(FONT, 0, 400).unwrap();
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let ir = serde_json::json!({"version":7,"root":[{"kind":"text","style":{"id":"route",
        "width":128,"fontSize":16,"lineHeight":20},"parts":[
        {"kind":"expr","value":"a","link":"one","onClick":"/one"},
        {"kind":"expr","value":"b","link":"two","onClick":"/two"}]}]}).to_string();
    let mut bytes = vec![0; 64 * 1024];
    for (a, b) in [("$", "12"), ("Go to ", "home"), ("Go", " home"), ("fi", "rst"),
        ("A\t", "B"), ("A", "\tB"), ("Go ", " home"), ("A", "\t\tB")] {
        let data = serde_json::json!({"a":a,"b":b}).to_string();
        let mut frame = host.frame(ir.as_bytes(), data.as_bytes(), 128., 32., 1.).unwrap();
        let cells = frame.layout.nodes[frame.screen.find("route").unwrap() as usize].cells();
        let edge = cells.iter().find(|cell| cell.span == 1).unwrap().left;
        frame.layout = inuit_layout::layout(&frame.screen, 128., 32., &mut inuit_text::SingleFace(&face),
            &mut inuit_core::scratch::Scratch::new(&mut bytes)).unwrap();
        assert_eq!(tap_line(&frame, edge - 0.25, 10., Value::Null)["event"], "/one", "{data}");
        assert_eq!(tap_line(&frame, edge, 10., Value::Null)["event"], "/two", "{data}");
        assert_eq!(tap_line(&frame, 120., 10., Value::Null)["hit"], false);
    }
}

#[test]
fn fractional_tracking_has_one_shared_tap_edge() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = inuit_text::Face::new(font, 0, 400).unwrap();
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let mut bytes = vec![0; 64 * 1024];
    for (size, gap, a, b) in [(16, 1.5, "A ", "B"), (13, 1.5, "Go", " home"), (12, 2.3, "abc", "def")] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"text","style":{"id":"route","fontSize":size},"parts":[
            {"kind":"expr","value":"a","link":"one","onClick":"/one","style":{"letterSpacing":gap}},
            {"kind":"expr","value":"b","link":"two","onClick":"/two","style":{"letterSpacing":0.25}}]}]}).to_string();
        let data = serde_json::json!({"a":a,"b":b}).to_string();
        let mut frame = host.frame(ir.as_bytes(), data.as_bytes(), 300., 100., 1.).unwrap();
        let node = frame.screen.find("route").unwrap() as usize;
        let cells = frame.layout.nodes[node].cells();
        let edge = cells.iter().find(|c| c.span == 1).unwrap().left;
        let end = cells.last().unwrap().right;
        let check = |frame: &inuit::Frame<'_>| {
            assert_eq!(tap_line(frame, edge.next_down(), 8., Value::Null)["event"], "/one", "{data}");
            assert_eq!(tap_line(frame, edge, 8., Value::Null)["event"], "/two", "{data}");
            assert_eq!(tap_line(frame, end, 8., Value::Null)["hit"], false, "{data}");
        };
        check(&frame);
        frame.layout = inuit_layout::layout(&frame.screen, 300., 100., &mut inuit_text::SingleFace(&face),
            &mut inuit_core::scratch::Scratch::new(&mut bytes)).unwrap();
        check(&frame);
    }
}

#[test]
fn negative_tracking_does_not_make_the_ellipsis_clickable() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = inuit_text::Face::new(font, 0, 400).unwrap();
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"text","style":{"id":"route","fontSize":18,
        "width":40,"lineHeight":22,"lineClamp":2,"letterSpacing":-1},"parts":[
        {"kind":"expr","value":"a","link":"one","onClick":"/one"},
        {"kind":"expr","value":"b","link":"two","onClick":"/two"}]}]}"#;
    let mut bytes = vec![0; 64 * 1024];
    // Force the control onto the clamped row regardless of the font's pair adjustments.
    let mut frame = host.frame(ir, br#"{"a":"AV\nAR","b":"\u0001XYZ"}"#, 300., 100., 1.).unwrap();
    let node = frame.screen.find("route").unwrap() as usize;
    let check = |frame: &inuit::Frame<'_>| {
        let marker = frame.layout.nodes[node].text.unwrap().glyphs.last().unwrap();
        assert_eq!(marker.glyph, face.glyph('…'));
        assert_eq!(tap_line(frame, marker.x.next_down(), 33., Value::Null)["event"], "/one");
        assert_eq!(tap_line(frame, marker.x, 33., Value::Null)["hit"], false);
    };
    check(&frame);
    frame.layout = inuit_layout::layout(&frame.screen, 300., 100., &mut inuit_text::SingleFace(&face),
        &mut inuit_core::scratch::Scratch::new(&mut bytes)).unwrap();
    check(&frame);
}

#[test]
fn only_visible_link_cells_contribute_to_reader_bounds() {
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    // Show only the narrow line, either by clipping the label or by scrolling past the wide line.
    for scroll in [false, true] {
        let label = serde_json::json!({"kind":"text","style":{"id":"route","width":100,
            "height":if scroll {42} else {20},"overflowHidden":!scroll,"fontSize":16},
            "parts":[{"kind":"expr","value":"a","link":"one","onClick":"/one"}]});
        let root = if scroll {
            serde_json::json!({"kind":"scroll","axis":"column","style":{"id":"rows","width":100,"height":20},"children":[label]})
        } else { label };
        let ir = serde_json::json!({"version":7,"root":[root]}).to_string();
        let data = if scroll { r#"{"a":"WWWW\nW","inuit":{"scroll":{"screen/rows":20.8}}}"# } else { r#"{"a":"W\nWWWW"}"# };
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 120., 60., 1.25).unwrap();
        let tree = tree_json(&frame);
        let pixels = inuit::software(&frame);
        let ink = |x: usize, y: usize| pixels[(y * 150 + x) * 4..][..3] != [255, 255, 255];
        assert!((0..25).any(|y| (0..20).any(|x| ink(x, y))));
        assert!((0..75).all(|y| (0..150).all(|x| (x < 21 && y < 25) || !ink(x, y))));
        let link = tree["accessibility"].as_array().unwrap().iter().find(|c| c["role"] == "link").unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let mut app = ScreenFrames::from_ir(Host::new(FONT.to_vec(), 0).unwrap(), ir.into_bytes(), data.as_bytes()).unwrap()
            .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
        let taps = [Input::Tap(18.5, 12.5), Input::Tap(19.5, 12.5), Input::Tap(6.5, 37.5)];
        app.frame(120., 60., 1.25, &taps, &mut |_| {}).unwrap();
        let events = events.take();
        assert_eq!(events[0]["event"], "/one");
        assert_eq!(events[1]["hit"], false);
        assert_eq!(events[2]["hit"], false);
        let live = app.accessibility().iter().find(|c| c.semantics.role == "link").unwrap();
        assert_eq!(link["rect"], serde_json::json!(live.rect));
        let [x, y, w, h] = live.rect;
        assert_eq!([x, y, h], [0., 0., 20.]);
        assert!((18.5..19.5).contains(&(w * 1.25)), "{:?}", live.rect);
    }
}

#[test]
fn a_clamp_marker_has_no_link_or_reader_bounds() {
    let face = inuit_text::Face::new(FONT, 0, 400).unwrap();
    let width = face.advance(face.glyph('…')) * 16.;
    let ir = serde_json::json!({"version":7,"root":[{"kind":"text","style":{"id":"route",
        "width":width,"fontSize":16,"lineHeight":20,"lineClamp":1},"parts":[
        {"kind":"expr","value":"a","link":"one","onClick":"/one"},
        {"kind":"expr","value":"b","link":"two","onClick":"/two"}]}]}).to_string();
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    for first in ["West", "אבגד"] {
        let data = serde_json::json!({"a":first,"b":"East"}).to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 128., 32., 1.).unwrap();
        let laid = frame.layout.nodes[frame.screen.find("route").unwrap() as usize];
        assert_eq!(laid.text.unwrap().glyphs.len(), 1);
        assert_eq!(laid.text.unwrap().glyphs[0].glyph, face.glyph('…'));
        let tree = tree_json(&frame);
        let links = tree["accessibility"].as_array().unwrap();
        assert_eq!(links.len(), 2);
        assert!(links.iter().all(|link| link["rect"][2].as_f64() == Some(0.)), "{links:?}");
        assert_eq!(tap_line(&frame, width / 2., 10., Value::Null)["hit"], false);
    }
}

#[test]
fn every_piece_of_the_guide_and_both_sides_of_east_west_answer() {
    for source in [INDENT, MARKUP] {
        let ir = inuit_crepus::lower_for_inuit(source).unwrap();
        let mut host = Host::new(FONT.to_vec(), 0).unwrap();
        let frame = host.frame(ir.as_bytes(), b"{}", 410., 230., 2.).unwrap();
        let taps: Vec<Value> = serde_json::from_str(include_str!("../../../examples/inline/tap-links.json")).unwrap();
        let answers: Vec<_> = taps.iter().map(|tap| {
            let pt = |key: &str| tap[key].as_f64().unwrap() as f32 * frame.screen.scale;
            tap_line(&frame, pt("x"), pt("y"), Value::Null)["event"].clone()
        }).collect();
        assert_eq!(answers, ["/guide", "/guide", "/east", "/west", "show:delays"]);
        let index = frame.screen.find("route").unwrap() as usize;
        let node = &frame.screen.nodes[index];
        let laid = frame.layout.nodes[index];
        let (x, y) = laid.text_origin;
        let mut rows = Vec::new();
        for (label, event, color) in [("guide to night trains across the Alps", "/guide", 0x126653ff),
            ("East", "/east", 0x126653ff), ("West", "/west", 0x126653ff), ("service updates", "show:delays", 0xac4129ff)] {
            let start = node.text.find(label).unwrap();
            let cells = laid.cells().iter().filter(|c| (start..start + label.len()).contains(&c.start) && c.right > c.left);
            let mut count = 0;
            for c in cells {
                assert_eq!(node.inline[c.span].color, color);
                let line = tap_line(&frame, x + (c.left + c.right) / 2., y + (c.top + c.bottom) / 2., Value::Null);
                assert_eq!(line["event"], event, "{label} byte {}", c.start);
                if event == "/guide" && !rows.contains(&c.top) { rows.push(c.top); }
                count += 1;
            }
            assert!(count > 0);
        }
        assert!(rows.len() >= 2);
        let boundary = node.text.find("EastWest").unwrap() + 4;
        let west = laid.cells().iter().find(|c| c.start == boundary).unwrap();
        let edge = x + west.left;
        let mid = y + (west.top + west.bottom) / 2.;
        assert_eq!(tap_line(&frame, edge - 0.25, mid, Value::Null)["event"], "/east");
        assert_eq!(tap_line(&frame, edge, mid, Value::Null)["event"], "/west");
        assert_eq!(tap_line(&frame, x + 2., y + 10., Value::Null)["hit"], false);
        let tree = tree_json(&frame);
        let links: Vec<_> = tree["accessibility"].as_array().unwrap().iter().filter(|c| c["role"] == "link")
            .map(|c| c["name"].as_str().unwrap()).collect();
        assert_eq!(links, ["guide to night trains across the Alps", "East", "West", "service updates"]);
    }
}

#[test]
fn component_links_resolve_again_when_the_row_changes() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../inuit-crepus/tests/links/rows.inui");
    let ir = inuit_crepus::lower_for_inuit_at(&file).unwrap();
    let events = Rc::new(RefCell::new(Vec::<Value>::new()));
    let sink = events.clone();
    let host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut app = ScreenFrames::from_ir(host, ir.into_bytes(), b"{}").unwrap()
        .on_event(move |line| sink.borrow_mut().push(serde_json::from_str(line).unwrap()));
    for (slug, expected) in [("snow", "/read/71/snow"), ("ice", "/read/71/ice")] {
        let data = serde_json::json!({"rows":[{"id":71,"slug":slug,"ready":true}]}).to_string();
        app.handle().set_data(data.as_bytes()).unwrap();
        app.frame(190., 160., 2., &[], &mut |_| {}).unwrap();
        let taps = app.accessibility().iter().map(|control| {
            let [x,y,w,h] = control.rect;
            Input::Tap(x + w / 2., y + h / 2.)
        }).collect::<Vec<_>>();
        app.frame(190., 160., 2., &taps, &mut |_| {}).unwrap();
        let lines = events.take();
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|line| line["event"] == expected), "{lines:?}");
    }
}

#[test]
fn pointer_keyboard_and_reader_share_one_action_per_anchor() {
    let source = "p #line text-[24px]\n  \"See \"\n  a href=\"/one\"\n    \"One\"\n  a @click=\"open:{id}\"\n    \"T\"\n    span font-bold\n      \"wo\"\n";
    let events = Rc::new(RefCell::new(Vec::<Value>::new()));
    let sink = events.clone();
    let host = Host::new(FONT.to_vec(), 0).unwrap();
    let mut app = ScreenFrames::new(host, source, br#"{"id":2}"#).unwrap()
        .on_event(move |line| sink.borrow_mut().push(serde_json::from_str(line).unwrap()));
    let draw = |app: &mut ScreenFrames, input: &[Input]| app.frame(320., 80., 1., input, &mut |_| {}).unwrap();
    draw(&mut app, &[]);
    let controls = app.accessibility();
    assert_eq!(controls.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["See ", "One", "Two"]);
    assert_eq!(controls[2].semantics.role, "link");
    let activate = controls[2].activate.clone();
    let center = |[x,y,w,h]: [f32; 4]| (x + w / 2., y + h / 2.);
    let (x, y) = center(controls[1].rect);
    let (u, v) = center(controls[2].rect);
    draw(&mut app, &[Input::Hover(Some((x, y)))]);
    assert!(app.pointing_hand());
    draw(&mut app, &[Input::Hover(Some((1., y)))]);
    assert!(!app.pointing_hand());
    draw(&mut app, &[Input::PressDown(x, y), Input::PressUp(u, v)]);
    assert!(events.borrow().is_empty());
    draw(&mut app, &[Input::PressDown(x, y), Input::PressUp(x, y), Input::Tap(u, v)]);
    assert_eq!(events.borrow().len(), 2);
    assert_eq!(events.borrow()[0]["event"], "/one");
    assert_eq!(events.borrow()[1]["event"], "open:2");
    assert!(app.handle().focus_next(false));
    draw(&mut app, &[]);
    assert!(app.accessibility()[1].focused);
    draw(&mut app, &[Input::Key(Key::Tab), Input::Key(Key::Enter)]);
    assert!(app.accessibility()[2].focused);
    assert_eq!(events.borrow().last().unwrap()["event"], "open:2");
    draw(&mut app, &[Input::Key(Key::BackTab)]);
    assert!(app.accessibility()[1].focused);
    activate();
    draw(&mut app, &[]);
    assert_eq!(events.borrow().last().unwrap()["event"], "open:2");
    events.borrow_mut().clear();
    app.handle().set_data(br#"{"id":3}"#).unwrap();
    activate();
    draw(&mut app, &[]);
    assert!(events.borrow().is_empty());
}
