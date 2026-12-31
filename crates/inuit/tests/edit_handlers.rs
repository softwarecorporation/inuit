//! Keep Way's process-wide selector isolated from other drawing tests.
use inuit::{Handler, HandlerBinding, Handlers, Host, ScreenFrames};
use inuit_abi::{edit, inuit_edit, inuit_render, EditReport, EditRequest, RenderReport, RenderRequest, OK};
use inuit_inaug::{choose, Way};
use inuit_window::{Frames, Input};
use std::{cell::RefCell, rc::Rc};

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const DATA: &[u8] = br#"{"draft":"a","id":7}"#;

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
    let input = if way == Way::Rust {
        Input::Text("é".into())
    } else {
        // The guest returns bytes, never callback addresses. Feed its committed
        // replacement to the same host that owns the declarations.
        let mut out = [0; 8];
        let req = EditRequest {
            text: b"a".as_ptr(), text_len: 1, caret: 1, anchor: 1, op: edit::INSERT,
            inserted: "é".as_ptr(), inserted_len: 2, extend: 0, out: out.as_mut_ptr(), out_len: 8,
        };
        let mut report = EditReport { code: 0, needed: 0, caret: 0, anchor: 0 };
        // SAFETY: the spans are live and the output has room for both inputs.
        assert_eq!(unsafe { inuit_edit(&req, &mut report) }, OK);
        assert_eq!((report.needed, report.caret, report.anchor), (3, 3, 3));
        Input::Replace { range: 0..1, text: String::from_utf8(out[..3].to_vec()).unwrap() }
    };
    let mut result = None;
    view.show(&[input], 160., 48., 1., &mut |frame| {
        result = Some((inuit::tree_json(frame), inuit::software(frame)));
    }).unwrap();
    let (tree, pixels) = result.unwrap();
    assert_eq!(view.field().unwrap().text, "aé");
    assert_eq!(tree["accessibility"][0]["value"], "aé");
    view.frame(160., 48., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(calls.take(), ["row:7", "save"]);

    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    let data = r#"{"draft":"aé","id":7,"inuit":{"focusPath":"screen/title","fields":{"title":{"caret":3,"anchor":3}}}}"#;
    let mut scratch = vec![0; 1 << 20];
    let mut guest = vec![0; 160 * 48 * 4];
    let request = RenderRequest {
        view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: data.as_ptr(), context_len: data.len() as u32,
        font: FONT.as_ptr(), font_len: FONT.len() as u32, font_index: 0,
        width: 160., height: 48., scale: 1., pixels: guest.as_mut_ptr(), stride: 160 * 4,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
    };
    // SAFETY: all inputs live through render; scratch and pixels are disjoint.
    assert_eq!(unsafe { inuit_render(&request, &mut RenderReport::default()) }, OK);
    assert!(pixels == guest, "guest pixels differ");

    let tickets = Rc::new(RefCell::new(Vec::new()));
    let queue = tickets.clone();
    let deferred = program().defer(move |ticket| queue.borrow_mut().push(ticket));
    let mut view = ScreenFrames::new_with_handlers(host(), source, DATA, deferred).unwrap();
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
}
