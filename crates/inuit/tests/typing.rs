//! A script types into a field, and the screen drawn afterwards shows it: the
//! text in the tree, a caret in the picture, and a line for each change.

use inuit::{change_line, replay, Change, Fields};
use serde_json::{json, Value};

const BAR: &str = include_str!("../../../examples/field/Search.inui");

fn host() -> (inuit::Host, Vec<u8>) {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let ir = inuit_crepus::lower_for_inuit(BAR).unwrap().into_bytes();
    (inuit::Host::new(font.to_vec(), 0).unwrap(), ir)
}

/// The context as the reader takes it.
fn bytes(context: &Value) -> Vec<u8> {
    context.to_string().into_bytes()
}

/// The element of the tree that is the input.
fn input_of(tree: &Value) -> &Value {
    tree["elements"].as_array().unwrap().iter().find(|element| element["kind"] == "input").expect("the bar has an input")
}

#[test]
fn tree_bounds_cover_the_selected_rows_in_either_direction() {
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,"style":{"fontSize":20,"width":36,"height":104,"paddingHorizontal":0}}]}"#;
    for (a, b, bounds) in [
        (2, 4, [0., 0., 36., 52.]),
        (1, 7, [0., 0., 36., 78.]),
        (3, 6, [0., 26., 36., 26.]),
        (4, 4, [0.; 4]),
    ] {
        for (caret, anchor) in [(a, b), (b, a)] {
            let data = bytes(&json!({"s":"abcdefghi","inuit":{"fields":{"#0":{"caret":caret,"anchor":anchor}}}}));
            for scale in [1., 2.] {
                let frame = host.frame(ir, &data, 36., 104., scale).unwrap();
                let tree = inuit::tree_json(&frame);
                assert_eq!(input_of(&tree)["caret"]["selection"], json!(bounds), "{anchor} → {caret} at {scale}×");
            }
        }
    }
}

#[test]
fn option_arrows_move_and_select_words() {
    use inuit_window::{Chord, Input, Key};

    let (mut host, ir) = host();
    let frame = host.frame(&ir, br#"{"query":"","results":[]}"#, 400.0, 100.0, 2.0).unwrap();
    let mut fields = Fields::new();
    replay(&frame, &mut fields, &json!({ "key": "search", "type": "alpha beta" })).unwrap();
    for press in ["cmd+left", "alt+right"] {
        assert_eq!(replay(&frame, &mut fields, &json!({ "key": "search", "press": press })).unwrap(), None);
    }
    let change = fields.apply(&Input::Text("!".into())).unwrap().unwrap();
    assert_eq!(change.value, "alpha! beta");

    // A captured chord is a report, not another edit.
    fields.apply(&Input::Key(Key::Command(Chord::named("alt+right")))).unwrap();
    for press in ["alt+left", "alt+shift+right"] {
        replay(&frame, &mut fields, &json!({ "key": "search", "press": press })).unwrap();
    }
    let change = fields.apply(&Input::Text("cafe\u{301}".into())).unwrap().unwrap();
    assert_eq!(change.value, "cafe\u{301}! beta");
    for press in ["cmd+left", "alt+right", "shift+alt+right", "ctrl+alt+left"] {
        assert_eq!(replay(&frame, &mut fields, &json!({ "key": "search", "press": press })).unwrap(), None);
    }
    let change = fields.apply(&Input::Text("done".into())).unwrap().unwrap();
    assert_eq!(change.value, "cafe\u{301}done");
    replay(&frame, &mut fields, &json!({ "key": "search", "press": "alt+shift+left" })).unwrap();
    let change = fields.apply(&Input::Text("ok".into())).unwrap().unwrap();
    assert_eq!(change.value, "ok");
}

#[test]
fn a_script_types_into_a_field_and_the_screen_shows_it() {
    let (mut host, ir) = host();
    let mut context = json!({ "query": "", "results": ["files", "filed"] });
    let bound = bytes(&context);
    let frame = host.frame(&ir, &bound, 400.0, 100.0, 2.0).unwrap();
    let before = inuit::tree_json(&frame);
    assert_eq!(input_of(&before)["text"], "Search", "the empty field shows its placeholder");
    assert_eq!(input_of(&before)["caret"], Value::Null);

    let mut fields = Fields::new();
    let mut lines = Vec::new();
    for step in [
        json!({ "key": "search", "type": "files" }),
        json!({ "key": "search", "press": "shift+left" }),
        json!({ "key": "search", "press": "backspace" }),
        json!({ "key": "search", "paste": "d" }),
        json!({ "key": "search", "press": "cmd+a" }),
        json!({ "key": "search", "type": "file" }),
        json!({ "key": "search", "press": "shift+cmd+left" }),
    ] {
        if let Some(change) = replay(&frame, &mut fields, &step).unwrap() {
            lines.push(change_line(&change, "id-1").to_string());
        }
    }
    assert_eq!(
        lines,
        [
            r##"{"change":"files","id":"id-1","key":"search","path":"screen/#0/search","type":"change"}"##,
            r##"{"change":"file","id":"id-1","key":"search","path":"screen/#0/search","type":"change"}"##,
            r##"{"change":"filed","id":"id-1","key":"search","path":"screen/#0/search","type":"change"}"##,
            r##"{"change":"file","id":"id-1","key":"search","path":"screen/#0/search","type":"change"}"##,
        ],
        "each change of the text prints one line; a move, a selection or a key that changes nothing prints none"
    );
    assert_eq!(fields.focused_key(), Some("search"));

    fields.bind(&mut context);
    assert_eq!(context["query"], "file", "the text is written where the field is bound");
    assert_eq!(context["inuit"]["fields"]["search"], json!({ "caret": 0, "anchor": 4 }), "and the caret and the anchor are written where the reader looks for them");
    drop(frame);
    let bound = bytes(&context);
    let frame = host.frame(&ir, &bound, 400.0, 100.0, 2.0).unwrap();
    let after = inuit::tree_json(&frame);
    let input = input_of(&after);
    assert_eq!(input["text"], "file", "the field shows what was typed");
    assert_eq!((input["key"].as_str(), input["path"].as_str()), (Some("search"), Some("screen/#0/search")));
    let caret = input["caret"]["rect"].as_array().unwrap();
    assert_eq!(caret[0], json!(input["rect"][0].as_f64().unwrap() + 12.0), "the caret is at the padding of the field, where Command-Left put it");
    assert!(caret[3].as_f64().unwrap() > 10.0, "and as tall as the line: {caret:?}");
    let selection = input["caret"]["selection"].as_array().unwrap();
    assert!((selection[0].as_f64().unwrap() - caret[0].as_f64().unwrap()).abs() < 0.01, "the selection starts at the caret: {selection:?}");
    assert!(selection[2].as_f64().unwrap() > 5.0, "and runs to the end of the text, as Shift-Command-Left extends it");

    // The picture shows the caret: the pixel at it is the colour of the text,
    // and the pixel above it is the field.
    let laid = frame.layout.nodes.iter().find(|laid| laid.caret.is_some()).unwrap().caret.unwrap();
    let pixels = inuit::software(&frame);
    let (x, y) = (laid.x as usize, ((laid.top + laid.bottom) / 2.0) as usize);
    let at = (y * frame.layout.width as usize + x) * 4;
    assert_eq!(&pixels[at..at + 3], &[0xf5u8, 0xf4, 0xf4], "the caret is drawn in the colour of the text, over the dark field");
    let above = ((laid.top as usize - 2) * frame.layout.width as usize + x) * 4;
    assert_eq!(&pixels[above..above + 3], &[0x2au8, 0x27, 0x27], "and the pixel above it is the field");
}

#[test]
fn a_tap_on_an_input_gives_it_the_focus_and_one_elsewhere_takes_it() {
    let (mut host, ir) = host();
    let context = json!({ "query": "files", "results": [] });
    let bound = bytes(&context);
    let frame = host.frame(&ir, &bound, 400.0, 100.0, 2.0).unwrap();
    let mut fields = Fields::new();
    let index = frame.screen.nodes.iter().position(|node| node.kind == inuit_core::tree::Kind::Input).unwrap() as u32;
    let rect = frame.layout.nodes[index as usize].rect;
    assert!(fields.focus(&frame, rect.x + 10.0, rect.y + rect.h / 2.0), "a tap on the field gives it the focus");
    assert_eq!(fields.focused_key(), Some("search"));
    let mut bound = context.clone();
    fields.bind(&mut bound);
    assert_eq!(bound["inuit"]["fields"]["search"], json!({ "caret": 5, "anchor": 5 }), "the caret starts at the end of the text");
    assert!(!fields.focus(&frame, rect.x + 10.0, rect.y + rect.h / 2.0), "a second tap on the same field changes nothing");
    assert!(fields.focus(&frame, 1.0, 99.0), "a tap outside every field takes the focus away");
    assert_eq!(fields.focused_key(), None);
    let mut bound = context.clone();
    fields.bind(&mut bound);
    assert_eq!(bound["inuit"]["fields"], json!({}), "and nothing is left of its state");
    assert_eq!(bound["query"], "files");
    assert!(replay(&frame, &mut fields, &json!({ "key": "screen", "type": "x" })).is_err(), "a node that is not an input cannot be typed into");
}

#[test]
fn marked_text_is_shown_underlined_until_it_is_confirmed() {
    use inuit_window::{Input, Key};
    let (mut host, ir) = host();
    let context = json!({ "query": "", "results": [] });
    let bound = bytes(&context);
    let frame = host.frame(&ir, &bound, 400.0, 100.0, 2.0).unwrap();
    let mut fields = Fields::new();
    replay(&frame, &mut fields, &json!({ "key": "search", "type": "n" })).unwrap();
    // An input method composes `ni`, then `nin`, and confirms `你`. Each
    // composed text takes the place of the one before it, after the `n` that
    // was typed.
    assert_eq!(fields.apply(&Input::Marked { text: "ni".into(), selected: 2..2 }), Ok(None), "composed text is not a change yet");
    let mut bound = context.clone();
    fields.bind(&mut bound);
    assert_eq!(bound["query"], "nni", "the composed text stands in the field");
    assert_eq!(bound["inuit"]["fields"]["search"], json!({ "caret": 3, "anchor": 3, "marked": [1, 3] }), "and the reader is told to underline it");
    fields.apply(&Input::Marked { text: "nin".into(), selected: 3..3 }).unwrap();
    let mut bound = context.clone();
    fields.bind(&mut bound);
    assert_eq!(bound["query"], "nnin", "a second composed text takes the place of the first");
    assert_eq!(bound["inuit"]["fields"]["search"]["marked"], json!([1, 4]));
    fields.apply(&Input::Marked { text: "ni".into(), selected: 2..2 }).unwrap();
    let change = fields.apply(&Input::Text("你".into())).unwrap().unwrap();
    assert_eq!(change, Change { key: "search".into(), path: "screen/#0/search".into(), value: "n你".into() }, "the confirmed text replaces what was being composed");
    let mut bound = context.clone();
    fields.bind(&mut bound);
    assert_eq!(bound["inuit"]["fields"]["search"], json!({ "caret": 4, "anchor": 4 }), "nothing is composed any more");
    // A composition that is dropped keeps its text, as the system's own text
    // views do, and that counts as one change.
    assert_eq!(fields.apply(&Input::Marked { text: "hao".into(), selected: 3..3 }), Ok(None));
    assert_eq!(fields.apply(&Input::Unmarked).unwrap().map(|change| change.value), Some("n你hao".into()));
    // A key during a composition ends it, and an edit is reported only when
    // the text differs from what was last reported.
    fields.apply(&Input::Marked { text: "x".into(), selected: 1..1 }).unwrap();
    assert_eq!(fields.apply(&Input::Key(Key::Backspace)).unwrap(), None, "the composed `x` goes with the backspace, leaving the reported text");
    assert_eq!(fields.apply(&Input::Key(Key::Backspace)).unwrap().map(|change| change.value), Some("n你ha".into()));
}

#[test]
fn confirming_a_joiner_keeps_paste_and_selection_deletion_on_whole_emoji() {
    use inuit_window::{Input, Key};
    let (mut host, ir) = host();
    let bound = bytes(&json!({ "query": "👩👧!", "results": [] }));
    let frame = host.frame(&ir, &bound, 400., 100., 1.).unwrap();
    for selected in [1..1, 0..1] {
        let mut fields = Fields::new();
        fields.focus_key(&frame, "search").unwrap();
        fields.apply(&Input::Select { caret: 2, anchor: 2 }).unwrap();
        let collapsed = selected.is_empty();
        assert_eq!(fields.apply(&Input::Marked { text: "\u{200d}".into(), selected }), Ok(None));
        assert_eq!(fields.apply(&Input::Unmarked).unwrap().unwrap().value, "👩‍👧!");
        let field = fields.field().unwrap();
        assert_eq!((field.caret, field.anchor, field.marked), (if collapsed { 5 } else { 0 }, 5, None));
        if collapsed {
            assert_eq!(fields.apply(&Input::Pasted("x".into())).unwrap().unwrap().value, "👩‍👧x!");
        } else {
            assert_eq!(fields.apply(&Input::Key(Key::Delete)).unwrap().unwrap().value, "!");
            assert_eq!(fields.apply(&Input::Pasted("👩‍👧".into())).unwrap().unwrap().value, "👩‍👧!");
        }
    }
    // Backspace can end composition itself, without a preceding Unmarked.
    let mut fields = Fields::new();
    fields.focus_key(&frame, "search").unwrap();
    fields.apply(&Input::Select { caret: 2, anchor: 2 }).unwrap();
    fields.apply(&Input::Marked { text: "\u{200d}".into(), selected: 1..1 }).unwrap();
    assert_eq!(fields.apply(&Input::Key(Key::Backspace)).unwrap().unwrap().value, "!");
    assert_eq!(fields.apply(&Input::Unmarked), Ok(None));
}

#[test]
fn echoing_a_marked_selection_does_not_commit_it_before_paste() {
    use inuit_window::Input;
    let (mut host, ir) = host();
    let bound = bytes(&json!({ "query": "👩👧!", "results": [] }));
    let frame = host.frame(&ir, &bound, 400., 100., 1.).unwrap();
    let mut fields = Fields::new();
    fields.focus_key(&frame, "search").unwrap();
    fields.apply(&Input::Select { caret: 2, anchor: 2 }).unwrap();
    fields.apply(&Input::Marked { text: "\u{200d}".into(), selected: 0..1 }).unwrap();
    let field = fields.field().unwrap();
    assert_eq!((field.caret, field.anchor, field.marked), (2, 3, Some((2, 3))));
    assert_eq!(fields.apply(&Input::Select { caret: field.caret, anchor: field.anchor }), Ok(None));
    assert_eq!(fields.apply(&Input::Pasted("x".into())).unwrap().unwrap().value, "👩x👧!");
    assert_eq!(fields.apply(&Input::Unmarked), Ok(None));
}

#[test]
fn the_keyboard_of_a_phone_replaces_a_range_and_sets_a_selection_in_utf16_units() {
    use inuit_window::{Frames, Input};
    let (mut host, ir) = host();
    let mut context = json!({ "query": "a😀b", "results": [] });
    let bound = bytes(&context);
    let frame = host.frame(&ir, &bound, 400.0, 100.0, 2.0).unwrap();
    let mut fields = Fields::new();
    let index = frame.screen.nodes.iter().position(|node| node.kind == inuit_core::tree::Kind::Input).unwrap() as u32;
    let rect = frame.layout.nodes[index as usize].rect;
    assert!(fields.focus(&frame, rect.x + 10.0, rect.y + rect.h / 2.0));
    // The keyboard replaces the second and third units, which the smiley takes,
    // and the caret stands after what it wrote: after `a你` are two units.
    assert_eq!(
        fields.apply(&Input::Replace { range: 1..3, text: "你".into() }).unwrap().map(|change| change.value),
        Some("a你b".into())
    );
    assert_eq!((fields.field().unwrap().caret, fields.field().unwrap().anchor), (2, 2));
    // It then selects from the first unit to the end of the text, as a long
    // press on a word does, and that is reported as no change.
    assert_eq!(fields.apply(&Input::Select { caret: 3, anchor: 1 }), Ok(None));
    let field = fields.field().unwrap();
    assert_eq!((field.text, field.caret, field.anchor), ("a你b".into(), 3, 1));
    // A range that runs backwards and past the end names the characters
    // between its ends, each taken as the nearest one.
    assert_eq!(
        fields.apply(&Input::Replace { range: 9..2, text: String::new() }).unwrap().map(|change| change.value),
        Some("a你".into())
    );
    fields.bind(&mut context);
    assert_eq!(context["query"], "a你", "the text is written where the field is bound");
    assert_eq!(context["inuit"]["fields"]["search"], json!({ "caret": 4, "anchor": 4 }), "and the reader is told the caret in bytes: the selection went with what it covered");
    drop(frame);
    let bound = bytes(&context);
    let frame = host.frame(&ir, &bound, 400.0, 100.0, 2.0).unwrap();
    let tree = inuit::tree_json(&frame);
    let input = input_of(&tree);
    assert_eq!(input["text"], "a你", "the field shows what the keyboard wrote");

    // A view that answers the keyboard takes the same inputs with a frame.
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = lines.clone();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut bar = inuit::ScreenFrames::new(inuit::Host::new(font.to_vec(), 0).unwrap(), BAR, &bytes(&json!({ "query": "a😀b", "results": [] })))
        .unwrap()
        .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    bar.frame(
        400.0,
        100.0,
        2.0,
        &[
            Input::Replace { range: 0..4, text: "文件".into() },
            Input::Select { caret: 0, anchor: 2 },
        ],
        &mut |_| {},
    )
    .unwrap();
    let field = Frames::field(&bar).unwrap();
    assert_eq!((field.text, field.caret, field.anchor), ("文件".into(), 0, 2));
    assert_eq!(lines.borrow().len(), 1, "the replacement is reported once and the selection not at all: {:?}", lines.borrow());
    assert_eq!(lines.borrow()[0]["change"], "文件");
}

#[test]
fn a_view_applies_one_input_at_once_and_reads_the_field_back_before_the_frame() {
    use inuit_window::{Frames, Input, Key};
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = lines.clone();
    let data = || bytes(&json!({ "query": "a😀b", "results": [] }));
    let mut bar = inuit::ScreenFrames::new(inuit::Host::new(font.to_vec(), 0).unwrap(), BAR, &data())
        .unwrap()
        .on_event(move |line| log.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
    let show = |bar: &mut inuit::ScreenFrames, input: &[Input]| bar.frame(400.0, 100.0, 2.0, input, &mut |_| {}).unwrap();
    show(&mut bar, &[]);
    assert!(!bar.needs_frame());
    // A tap needs the drawn screen and is refused, and nothing is left for a frame to do.
    let refused = bar.apply(&Input::Tap(10.0, 10.0)).unwrap_err();
    assert!(refused.contains("needs the drawn screen"), "{refused}");
    assert!(!bar.needs_frame());
    // The keyboard replaces a range and asks for the field before any frame is drawn.
    bar.apply(&Input::Replace { range: 1..3, text: "你".into() }).unwrap();
    let field = Frames::field(&bar).unwrap();
    assert_eq!((field.text, field.caret, field.anchor), ("a你b".into(), 2, 2), "the keyboard reads what it just wrote");
    bar.apply(&Input::Select { caret: 3, anchor: 1 }).unwrap();
    let field = Frames::field(&bar).unwrap();
    assert_eq!((field.caret, field.anchor), (3, 1));
    assert!(bar.needs_frame(), "a frame must show what the keyboard did");
    assert_eq!(lines.borrow().len(), 1, "the replacement is reported once, as a frame reports it, and the selection not at all");
    assert_eq!(lines.borrow()[0]["change"], "a你b");
    // The frame that follows shows the field and does not apply the input again.
    show(&mut bar, &[]);
    assert_eq!(Frames::field(&bar).unwrap().text, "a你b");
    assert!(!bar.needs_frame());
    // A key is applied the same way, and reports its change.
    bar.apply(&Input::Key(Key::Backspace)).unwrap();
    assert_eq!(Frames::field(&bar).unwrap().text, "a", "the selection went with the backspace");
    assert_eq!(lines.borrow().len(), 2);
    assert_eq!(lines.borrow()[1]["change"], "a");
}

#[test]
fn a_selection_inside_text_being_composed_keeps_the_composition() {
    use inuit_window::Input;
    let (mut host, ir) = host();
    let context = json!({ "query": "", "results": [] });
    let bound = bytes(&context);
    let frame = host.frame(&ir, &bound, 400.0, 100.0, 2.0).unwrap();
    let mut fields = Fields::new();
    let index = frame.screen.nodes.iter().position(|node| node.kind == inuit_core::tree::Kind::Input).unwrap() as u32;
    let rect = frame.layout.nodes[index as usize].rect;
    assert!(fields.focus(&frame, rect.x + 10.0, rect.y + rect.h / 2.0));
    fields.apply(&Input::Text("n".into())).unwrap();
    assert_eq!(fields.apply(&Input::Marked { text: "你".into(), selected: 1..1 }), Ok(None));
    // The keyboard moves the selection inside the text being composed. The
    // composition stands, and nothing is reported.
    assert_eq!(fields.apply(&Input::Select { caret: 2, anchor: 1 }), Ok(None));
    let field = fields.field().unwrap();
    assert_eq!((field.text, field.caret, field.anchor, field.marked), ("n你".into(), 2, 1, Some((1, 2))));
    // A selection outside that text ends the composition, and what it composed is reported as a change.
    assert_eq!(fields.apply(&Input::Select { caret: 0, anchor: 0 }).unwrap().map(|change| change.value), Some("n你".into()));
    assert_eq!(fields.field().unwrap().marked, None);
}
