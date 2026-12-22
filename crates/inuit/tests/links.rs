use inuit::{Host, ScreenFrames, tap_line, tree_json};
use inuit_window::{Frames, Input, Key};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc};

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const INDENT: &str = include_str!("../../../examples/inline/links.inui");
const MARKUP: &str = include_str!("../../../examples/inline/links-html.inui");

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
