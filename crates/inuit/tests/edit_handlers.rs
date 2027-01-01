//! Keep Way's process-wide selector isolated from other drawing tests.
use inuit::{Handler, HandlerBinding, Handlers, Host, ScreenFrames};
use inuit_abi::{edit, inuit_edit, inuit_render, EditReport, EditRequest, RenderReport, RenderRequest, OK};
use inuit_inaug::{choose, Way};
use inuit_window::{Frames, Input};
use std::{cell::RefCell, rc::Rc};

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const DATA: &[u8] = br#"{"draft":"a","id":7}"#;

fn guest_insert(text: &str, inserted: &str) -> (String, EditReport) {
    let end = text.len() as u32;
    let mut out = [0; 8];
    let req = EditRequest {
        text: text.as_ptr(), text_len: end, caret: end, anchor: end, op: edit::INSERT,
        inserted: inserted.as_ptr(), inserted_len: inserted.len() as u32, extend: 0, out: out.as_mut_ptr(), out_len: 8,
    };
    let mut report = EditReport { code: 0, needed: 0, caret: 0, anchor: 0 };
    // SAFETY: the spans are live and the output has room for both inputs.
    assert_eq!(unsafe { inuit_edit(&req, &mut report) }, OK);
    (std::str::from_utf8(&out[..report.needed as usize]).unwrap().to_owned(), report)
}

fn guest_pixels(ir: &str, data: &str, height: usize, scratch: &mut [u8]) -> Vec<u8> {
    let mut guest = vec![0; 160 * height * 4];
    let request = RenderRequest {
        view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: data.as_ptr(), context_len: data.len() as u32,
        font: FONT.as_ptr(), font_len: FONT.len() as u32, font_index: 0,
        width: 160., height: height as f32, scale: 1., pixels: guest.as_mut_ptr(), stride: 160 * 4,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
    };
    // SAFETY: all inputs live through render; scratch and pixels are disjoint.
    assert_eq!(unsafe { inuit_render(&request, &mut RenderReport::default()) }, OK);
    guest
}

fn compare(source: &str, way: Way) -> (serde_json::Value, Vec<u8>, Vec<String>) {
    choose(way);
    let host = || Host::new(FONT.to_vec(), 0).unwrap();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let program = || {
        let preview = calls.clone();
        let save = calls.clone();
        Handlers::new(&[
            HandlerBinding { event: "preview:7", export: "preview", argument: Some("row:7") },
            HandlerBinding { event: "save", export: "save", argument: None },
            HandlerBinding { event: "extra", export: "save", argument: Some("") },
            HandlerBinding { event: "short", export: "preview", argument: None },
        ], vec![
            ("save", Handler::Action(Box::new(move |_| save.borrow_mut().push(String::from("save"))))),
            ("preview", Handler::Text(Box::new(move |_, arg| preview.borrow_mut().push(arg.to_owned())))),
        ]).unwrap()
    };
    let mut diagnostics = Vec::new();
    for (event, original) in [("@input", "preview:{id}"), ("@change", "save")] {
        for (name, reason) in [("unknown", "missing"), ("extra", "signature"), ("short", "signature")] {
            let bad = source.replace(original, name);
            let error = ScreenFrames::new_with_handlers(host(), &bad, DATA, program()).err().expect("invalid call compiled");
            for part in [event, "title", name, reason] { assert!(error.contains(part), "{error}"); }
            diagnostics.push(error);
        }
    }
    let mut view = ScreenFrames::new_with_handlers(host(), source, DATA, program()).unwrap()
        .on_event(|line| panic!("duplicate JSON delivery: {line}"));
    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    let mut model: serde_json::Value = serde_json::from_slice(DATA).unwrap();
    let text = model["draft"].as_str().unwrap();
    let (edited, report) = guest_insert(text, "é");
    assert_eq!((report.needed, report.caret, report.anchor), (3, 3, 3));
    let input = if way == Way::Rust {
        Input::Text("é".into())
    } else {
        Input::Replace { range: 0..text.encode_utf16().count(), text: edited.to_owned() }
    };
    model["draft"] = edited.into();
    model["inuit"] = serde_json::json!({"focusPath":"screen/title", "fields":{
        "title":{"caret":report.caret,"anchor":report.anchor}
    }});
    let data = model.to_string();
    let mut scratch = vec![0; 1 << 20];
    // Use the guest reader and single-face layout with the exact same inputs
    // as inuit_render. Pixel comparisons alone cannot detect a lost event.
    let arena = &mut inuit_core::scratch::Scratch::new(&mut scratch);
    let viewport = inuit_core::lower::Viewport { width: 160., scale: 1. };
    let guest_tree = inuit_core::read_view_ir(ir.as_bytes(), Some(data.as_bytes()), viewport, arena).unwrap();
    let face = inuit_text::Face::new(FONT, 0, 400).unwrap();
    let layout = inuit_layout::layout(&guest_tree, 160., 48., &mut inuit_text::SingleFace(&face), arena).unwrap();
    assert_eq!(guest_tree.nodes[1].semantics.unwrap().edit_events, ["preview:7", "save"]);
    let mut result = None;
    view.show(&[input], 160., 48., 1., &mut |frame| {
        assert_eq!(guest_tree.nodes, frame.screen.nodes);
        assert_eq!(layout.nodes.len(), frame.layout.nodes.len());
        for (actual, expected) in layout.nodes.iter().zip(frame.layout.nodes) {
            assert_eq!((actual.rect, actual.caret), (expected.rect, expected.caret));
        }
        result = Some((inuit::tree_json(frame), inuit::software(frame)));
    }).unwrap();
    let (tree, pixels) = result.unwrap();
    assert_eq!(view.field().unwrap().text, "aé");
    assert_eq!(tree["accessibility"][0]["value"], "aé");
    view.frame(160., 48., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(calls.take(), ["row:7", "save"]);

    let guest = guest_pixels(&ir, &data, 48, &mut scratch);
    assert!(pixels == guest, "guest pixels differ");

    let tickets = Rc::new(RefCell::new(Vec::new()));
    let queue = tickets.clone();
    let deferred = program().defer(move |ticket| queue.borrow_mut().push(ticket));
    let mut view = ScreenFrames::new_with_handlers(host(), source, DATA, deferred).unwrap();
    view.show(&[Input::Text("é".into())], 160., 48., 1., &mut |frame| {
        assert_eq!(inuit::tree_json(frame), tree);
    }).unwrap();
    assert!(calls.borrow().is_empty());
    let queued = tickets.take();
    assert_eq!(queued.len(), 2);
    for ticket in queued {
        view.dispatch(ticket).unwrap();
        assert!(view.dispatch(ticket).is_err());
    }
    assert_eq!(calls.take(), ["row:7", "save"]);
    view.frame(160., 48., 1., &[], &mut |_| {}).unwrap();
    view.apply(&Input::Marked { text: "x".into(), selected: 1..1 }).unwrap();
    assert!(tickets.borrow().is_empty());
    view.apply(&Input::Unmarked).unwrap();
    let queued = tickets.take();
    assert_eq!(queued.len(), 2);
    assert!(view.replace_ir(ir.as_bytes().to_vec(), br#"{"id":8}"#).is_err());
    view.dispatch(queued[0]).unwrap();
    assert!(view.dispatch(queued[0]).is_err());
    view.frame(160., 48., 1., &[], &mut |_| {}).unwrap();
    assert!(view.dispatch(queued[1]).is_err());
    assert_eq!(calls.take(), ["row:7"]);
    (tree, pixels, diagnostics)
}

fn deferred_relayout() {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let tickets = Rc::new(RefCell::new(Vec::new()));
    let screen = |source: &str| {
        let queue = tickets.clone();
        let action = |name: &'static str| {
            let log = calls.clone();
            (name, Handler::Action(Box::new(move |_| log.borrow_mut().push(name))))
        };
        let program = Handlers::new(&[
            HandlerBinding { event: "preview", export: "preview", argument: None },
            HandlerBinding { event: "save", export: "save", argument: None },
        ], vec![action("preview"), action("save")]).unwrap()
            .defer(move |ticket| queue.borrow_mut().push(ticket));
        let host = Host::new(FONT.to_vec(), 0).unwrap();
        ScreenFrames::new_with_handlers(host, source, br#"{"draft":"","other":"second","deny":true}"#, program)
            .unwrap().on_event(|line| panic!("unexpected {line}"))
    };
    let dispatch = |view: &mut ScreenFrames| {
        let queued = tickets.take();
        assert_eq!(queued.len(), 2);
        for ticket in queued { view.dispatch(ticket).unwrap(); }
        assert_eq!(calls.take(), ["preview", "save"]);
    };
    let edit = [Input::Text("x".into())];
    let moving = r#"div
  if {draft}
    div #hint h-4
  input #title bind=draft @input="preview" @change="save""#;
    let mut moved = screen(moving);
    moved.show(&[], 160., 96., 1., &mut |frame| assert_eq!(frame.screen.find("title"), Some(2))).unwrap();
    moved.show(&edit, 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.find("title"), Some(3));
        assert_eq!(frame.screen.nodes[3].text, "x");
    }).unwrap();
    dispatch(&mut moved);
    let next = [Input::Text("y".into())];
    moved.show(&next, 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.nodes[3].text, "xy");
    }).unwrap();
    dispatch(&mut moved);

    let paired = r#"div
  if {draft}
    div #hint h-4
  input #title bind=draft @input="preview" @change="save"
  input #title bind=draft @input="preview" @change="preview""#;
    let mut twins = screen(paired);
    twins.show(&[], 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.nodes[2].path, frame.screen.nodes[3].path);
        assert_eq!(frame.screen.nodes[2].bind, frame.screen.nodes[3].bind);
    }).unwrap();
    twins.show(&edit, 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.nodes[3].text, "x");
        assert_eq!(frame.screen.nodes[4].text, "x");
    }).unwrap();
    dispatch(&mut twins);
    twins.show(&next, 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.nodes[3].text, "xy");
    }).unwrap();
    dispatch(&mut twins);

    let replacing = r#"div
  if {draft}
    input #title bind=other @input="preview" @change="save"
  else
    input #title bind=draft @input="preview" @change="save""#;
    let mut replaced = screen(replacing);
    replaced.show(&[], 160., 96., 1., &mut |frame| assert_eq!(frame.screen.nodes[2].bind, "draft")).unwrap();
    replaced.show(&edit, 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.find("title"), Some(2));
        assert_eq!(frame.screen.nodes[2].bind, "other");
    }).unwrap();
    assert!(tickets.borrow().is_empty() && calls.borrow().is_empty());
    replaced.show(&next, 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.nodes[2].text, "second");
    }).unwrap();
    assert!(replaced.field().is_none());
    assert!(tickets.borrow().is_empty() && calls.borrow().is_empty());

    let disappearing = r#"div
  if {!draft}
    input #title bind=draft @input="preview" @change="save"
  input #title bind=draft @input="save" @change="preview""#;
    let keys = |view: &ScreenFrames| view.accessibility().iter().enumerate()
        .filter(|(_, control)| control.role == inuit_core::tree::Role::Input)
        .map(|(i, _)| view.reader_key(i).into_owned()).collect::<Vec<_>>();
    let renamed = r#"div
  if {draft}
    div #hint h-4
  input #title bind=draft aria-label={draft} @input="preview" @change="save""#;
    let labelled = r#"<div><input id="title" bind={draft} onInput="preview" onChange="save" /><label for="title">Title {draft}</label></div>"#;
    for source in [moving, paired, replacing, disappearing, renamed, labelled] {
        let name_changes = source == renamed || source == labelled;
        let survives = source == moving || source == paired || name_changes;
        let mut expected = None;
        for (way, together) in [(Way::Rust, true), (Way::Rust, false), (Way::Inauguration, true), (Way::Inauguration, false)] {
            choose(way);
            let mut view = screen(source);
            let mut path = String::new();
            view.show(&[], 160., 96., 1., &mut |frame| {
                path = frame.screen.nodes[2].path.to_owned();
                if source == disappearing { assert_eq!(frame.screen.nodes[2].path, frame.screen.nodes[3].path); }
            }).unwrap();
            let before = keys(&view);
            assert_eq!(before.len(), if source == paired || source == disappearing { 2 } else { 1 });
            if before.len() == 2 { assert_ne!(before[0], before[1]); }
            let batch = if way == Way::Rust {
                [Input::Text("x".into()), Input::Text("y".into())]
            } else {
                let (first, _) = guest_insert("", "x");
                let (second, _) = guest_insert(&first, "y");
                [Input::Replace { range: 0..0, text: first }, Input::Replace { range: 0..1, text: second }]
            };
            let mut log = Vec::new();
            let mut last = None;
            for inputs in batch.chunks(if together { 2 } else { 1 }) {
                view.show(inputs, 160., 96., 1., &mut |frame| {
                    if source == disappearing {
                        assert_eq!(frame.screen.nodes.len(), 3);
                        assert_eq!(frame.screen.nodes[2].text, "x");
                    }
                    if source == replacing { assert_eq!(frame.screen.nodes[2].text, "second"); }
                    last = Some((inuit::tree_json(frame), inuit::software(frame)));
                }).unwrap();
                assert_eq!(view.field().is_some(), survives);
                assert!(calls.borrow().is_empty());
                let queued = tickets.take();
                assert_eq!(queued.len(), if survives { 2 * inputs.len() } else { 0 });
                for ticket in queued { view.dispatch(ticket).unwrap(); }
                log.extend(calls.take());
            }
            let after = keys(&view);
            if survives {
                if name_changes {
                    assert_ne!(before, after);
                } else {
                    assert_eq!(before, after);
                }
                assert_eq!(view.field().unwrap().text, "xy");
                assert_eq!(log, ["preview", "save", "preview", "save"]);
            } else {
                assert!(!after.contains(&before[0]));
                if source == disappearing { assert_eq!(after, before[1..]); }
                assert!(log.is_empty());
            }
            let (tree, pixels) = last.unwrap();
            if let [Input::Replace { text: first, .. }, Input::Replace { text: second, .. }] = &batch {
                let mut model = serde_json::json!({"draft": if survives { second } else { first }, "other":"second"});
                if survives {
                    model["inuit"] = serde_json::json!({"focusPath":path, "focusNode":if source == labelled { 2 } else { 3 },
                        "fields":{"title":{"caret":2,"anchor":2}}});
                }
                let ir = inuit_crepus::lower_for_inuit(source).unwrap();
                let guest = guest_pixels(&ir, &model.to_string(), 96, &mut vec![0; 1 << 20]);
                assert!(pixels == guest, "guest pixels differ for {source}");
            }
            let actual = (before, after, log, tree, pixels);
            if let Some(first) = &expected { assert!(&actual == first, "{source} {way:?} together={together}"); }
            expected = Some(actual);
        }
    }
    for way in [Way::Rust, Way::Inauguration] {
        choose(way);
        let mut view = screen(renamed);
        view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
        let before = keys(&view);
        view.handle().set_data(br#"{"draft":"a"}"#).unwrap();
        let input = if way == Way::Rust {
            Input::Text("x".into())
        } else {
            Input::Replace {
                range: 0..1,
                text: guest_insert("a", "x").0,
            }
        };
        view.show(&[input], 160., 96., 1., &mut |frame| {
            assert_eq!(frame.screen.find("title"), Some(3));
            assert_eq!(frame.screen.nodes[3].text, "ax");
        })
        .unwrap();
        assert_ne!(before, keys(&view));
        assert_eq!(view.field().unwrap().text, "ax");
        dispatch(&mut view);
    }
    choose(Way::Built);

    let mut failed = screen(r#"div
  if {draft}
    div #hint h-4
  input #title bind=draft @input="preview" @change="save"
  if {draft}
    if {deny}
      button @click="unknown""#);
    failed.show(&[], 160., 96., 1., &mut |frame| assert_eq!(frame.screen.find("title"), Some(2))).unwrap();
    let error = failed.show(&edit, 160., 96., 1., &mut |_| panic!("invalid frame drawn")).unwrap_err();
    assert!(error.contains("unknown"), "{error}");
    assert!(tickets.borrow().is_empty() && calls.borrow().is_empty());
    failed.handle().set_data(br#"{"draft":"","deny":false}"#).unwrap();
    failed.show(&edit, 160., 96., 1., &mut |frame| {
        assert_eq!(frame.screen.find("title"), Some(3));
        assert_eq!(frame.screen.nodes[3].text, "x");
    }).unwrap();
    dispatch(&mut failed);
}

#[test]
fn declared_field_edits_match_guest_replay() {
    if inuit_inaug::handler().is_none() {
        assert!(Handlers::new(&[], vec![]).is_err());
        return;
    }
    let mut previous = None;
    for source in [
        r#"input #title w-40 h-12 bind={draft} @input="preview:{id}" @change="save""#,
        r#"<input id="title" class="w-40 h-12" bind={draft} onInput="preview:{id}" onChange="save" />"#,
    ] {
        for way in [Way::Rust, Way::Inauguration] {
            let result = compare(source, way);
            if let Some(expected) = &previous { assert!(expected == &result, "{source} {way:?}"); }
            previous = Some(result);
        }
    }
    choose(Way::Built);
    deferred_relayout();
}
