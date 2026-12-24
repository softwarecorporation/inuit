use inuit::{Fields, Host, ScreenFrames, replay};
use inuit_core::edit::Move;
use inuit_window::{Frames, Input, Key};
use serde_json::json;

fn host() -> Host {
    Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap()
}

#[test]
fn composing_reveals_the_active_end_in_a_scrolled_editor() {
    use std::{cell::RefCell, rc::Rc};
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let source = "scroll h-[80px] w-full\n  textarea #notes bind=notes h-[160px] w-full\n";
    let original = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight";
    let data = json!({"notes":original}).to_string();
    let mut app = ScreenFrames::new(host(), source, data.as_bytes()).unwrap().on_event(move |line| {
        let event: serde_json::Value = serde_json::from_str(line).unwrap();
        if let Some(value) = event["change"].as_str() { log.borrow_mut().push(value.to_owned()); }
    });
    let draw = |app: &mut ScreenFrames, events: &[Input]| {
        app.frame(240., 120., 1., events, &mut |_| {}).unwrap();
    };
    let select = Input::Select { caret: 0, anchor: 7 };
    let scroll = Input::Scroll { x: 40., y: 40., dx: 0., dy: 80. };
    draw(&mut app, &[select.clone()]);
    let first = app.caret_rect().unwrap();
    draw(&mut app, &[scroll.clone()]);
    assert_eq!(app.caret_rect(), None);
    let field = app.field().unwrap();
    assert_eq!((field.caret, field.anchor), (0, 7));
    let mark = Input::Marked { text: "ni".into(), selected: 0..0 };
    draw(&mut app, &[mark.clone()]);
    assert_eq!(app.field().unwrap().marked, Some((0, 2)));
    let (_, y, _, h) = app.caret_rect().expect("the candidate needs a visible caret");
    assert!(y >= 0. && y + h <= 80. && h == first.3);
    draw(&mut app, &[Input::Marked { text: "nin".into(), selected: 3..3 }, scroll]);
    assert_eq!(app.caret_rect(), None);
    app.apply(&Input::Marked { text: "你😀".into(), selected: 3..3 }).unwrap();
    draw(&mut app, &[]);
    let field = app.field().unwrap();
    assert_eq!((field.caret, field.anchor, field.marked), (3, 3, Some((0, 3))));
    assert_eq!(field.text, "你😀\nthree\nfour\nfive\nsix\nseven\neight");
    let (x, top, _, height) = app.caret_rect().unwrap();
    assert!(x > first.0 && top == y && height == h);
    draw(&mut app, &[Input::PressDown(40., 110.)]);
    assert!(app.field().is_none() && app.caret_rect().is_none());
    app.handle().activate("notes");
    draw(&mut app, &[]);
    assert_eq!(app.field().unwrap().text, original);
    assert!(changes.borrow().is_empty());
    draw(&mut app, &[select, mark, Input::Text("你".into()), Input::Unmarked]);
    let field = app.field().unwrap();
    assert_eq!((field.caret, field.anchor, field.marked), (1, 1, None));
    assert_eq!(field.text, "你\nthree\nfour\nfive\nsix\nseven\neight");
    assert_eq!(*changes.borrow(), [field.text]);
}

#[test]
fn enter_and_vertical_keys_in_one_batch_reflow_before_moving() {
    let mut screen = ScreenFrames::new(host(), "textarea #notes bind=notes w-60 h-24\n", br#"{"notes":"abc"}"#).unwrap();
    let events = [Input::Key(Key::Enter), Input::Text("abc".into()), Input::Key(Key::Up)];
    screen.frame(240., 100., 1., &events, &mut |_| {}).unwrap();
    let field = Frames::field(&screen).unwrap();
    assert_eq!((field.text.as_str(), field.caret), ("abc\nabc", 3));
    screen.apply(&Input::Key(Key::Down)).unwrap();
    assert_eq!(Frames::field(&screen).unwrap().caret, 7);
}

#[test]
fn a_tap_and_shift_down_use_the_same_wrapped_rows() {
    let ir = inuit_crepus::lower_for_inuit("input #notes bind=notes multiline w-24 h-32\n").unwrap();
    let mut host = host();
    let frame = host.frame(ir.as_bytes(), br#"{"notes":"one two three four five six"}"#, 96., 128., 1.).unwrap();
    let field = frame.layout.nodes[1];
    assert!(frame.screen.nodes[1].multiline);
    let mut rows = field.cells().chunk_by(|a,b| a.top == b.top);
    let first = rows.next().unwrap()[0];
    let second = rows.next().unwrap()[0];
    let mut fields = Fields::new();
    fields.focus(&frame, field.text_origin.0, field.text_origin.1 + first.bottom / 2.);
    assert_eq!(fields.field().unwrap().caret, 0);
    replay(&frame, &mut fields, &json!({"key":"notes","press":"shift+down"})).unwrap();
    let selected = fields.field().unwrap();
    assert_eq!((selected.anchor, selected.caret), (0, second.start));
    fields.apply(&Input::Key(Key::Up)).unwrap();
    assert_eq!(fields.field().unwrap().caret, 0);
}

#[test]
fn composition_and_selection_draw_each_visible_row() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"notes","multiline":true,"style":{"fontSize":16,"width":150,"height":60}}]}"#;
    let mut host = host();
    let data = br##"{"notes":"a\nb\ncc\ndd","inuit":{"fields":{"#0":{"caret":4,"anchor":9,"marked":[4,9]}}}}"##;
    let frame = host.frame(ir, data, 150., 60., 1.).unwrap();
    let input = frame.layout.nodes[1];
    let caret = input.caret.unwrap();
    assert!(input.text_origin.1 < 0. && caret.top >= 7.99);
    let color = frame.screen.nodes[1].style.color;
    let bars: Vec<_> = frame.records.iter().filter(|r| r.color == color && r.rect[3] == 1. && r.rect[2] > 1.).collect();
    assert_eq!(bars.len(), 2);
    assert!(bars[0].rect[1] < bars[1].rect[1] && bars[1].rect[1] <= 51.);
    assert_eq!(frame.records.iter().filter(|r| r.color == (color & !255) | 63).count(), 2);
}

#[test]
fn scrolled_fractional_row_aligns_the_caret_and_preedit_underline() {
    let mut host = host();
    for (line, height, rows, at) in [(13.3, 32., 8, 14), (12.1, 39., 6, 6)] {
        let ir = json!({"version":7,"root":[{"kind":"input","bind":"notes","multiline":true,
            "style":{"width":96,"height":height,"padding":0.5,"fontSize":11,"lineHeight":line}}]}).to_string();
        let data = json!({"notes":"M\n".repeat(rows - 1) + "M",
            "inuit":{"fields":{"#0":{"caret":at,"anchor":at,"marked":[at,at + 1]}}}}).to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 96., 80., 1.).unwrap();
        let (x, y, _, h) = inuit::caret_rect(&frame).unwrap();
        let color = frame.screen.nodes[1].style.color;
        let underline = frame.records.iter().find(|r| r.color == color && r.rect[3] == 1. && r.rect[2] > 1.).unwrap();
        assert_eq!(underline.rect[1] + underline.rect[3], height);
        assert_eq!(y + h, height);
        let mut fields = Fields::new();
        fields.focus(&frame, x, y + h / 2.);
        assert_eq!(fields.field().unwrap().caret, at);
    }
}

#[test]
fn arrows_and_deletions_cross_whole_visible_characters() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"notes"}]}"#;
    let mut host = host();
    for (text, end, rtl) in [("e\u{301}", 3, false), ("👍🏽", 8, false), ("🇲🇾", 8, false),
        ("👨‍👩‍👧‍👦", 25, false), ("بِ", 4, true), ("שׁ", 4, true)] {
        let mut context = json!({"notes":text});
        let bytes = context.to_string();
        let frame = host.frame(ir, bytes.as_bytes(), 300., 80., 1.).unwrap();
        let mut fields = Fields::new();
        fields.focus_key(&frame, "#0").unwrap();
        let back = if rtl { Move::Forward } else { Move::Backward };
        fields.apply(&Input::Key(Key::Move { to: back, extend: true })).unwrap();
        fields.bind(&mut context);
        assert_eq!(context["inuit"]["fields"]["#0"], json!({"caret":0,"anchor":end}), "{text}");
        fields.apply(&Input::Key(Key::Delete)).unwrap();
        assert_eq!(fields.field().unwrap().text, "");
        fields.apply(&Input::Text(text.into())).unwrap();
        fields.apply(&Input::Key(Key::Backspace)).unwrap();
        assert_eq!(fields.field().unwrap().text, "");
    }
}
