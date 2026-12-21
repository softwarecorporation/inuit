use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input, Key};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};

fn screen(source: &str, data: &[u8]) -> ScreenFrames {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    ScreenFrames::new(Host::new(font.to_vec(), 0).unwrap(), source, data).unwrap()
}

#[test]
fn panel_events_and_data_updates() {
    let source = r#"div
  input #search bind=query h-10
  button #files @click="open" w-full h-10
    "Files"
"#;
    let data = br#"{"query":""}"#;
    let mut bar = screen(source, data);
    let handle = bar.handle();
    let lines = Rc::new(RefCell::new(Vec::new()));
    let log = lines.clone();
    let update = handle.clone();
    bar = bar.on_event(move |line| {
        assert!(!line.contains('\n'));
        let event: Value = serde_json::from_str(line).unwrap();
        if event["type"] == "change" {
            update.set_data(br#"{"query":"new"}"#).unwrap();
        }
        log.borrow_mut().push(event);
    });
    assert!(!handle.set_data(data).unwrap());
    assert!(handle.set_data(b"[]").is_err());
    assert!(!bar.needs_frame());
    let draw = &mut |source: inuit_gpu::Source<'_>| assert!(!source.records.is_empty());
    bar.frame(
        300.,
        100.,
        1.,
        &[Input::Text("a".into()), Input::Key(Key::Enter)],
        draw,
    )
    .unwrap();
    assert!(bar.caret_rect().is_some());
    assert!(bar.needs_frame());
    bar.frame(
        300.,
        100.,
        1.,
        &[Input::Text("b".into()), Input::Tap(16., 60.)],
        draw,
    )
    .unwrap();
    assert!(!bar.needs_frame());
    let events = lines.borrow();
    assert_eq!(events.len(), 4);
    assert_eq!(events[0]["change"], "a");
    assert_eq!(events[0]["key"], "search");
    assert_eq!(events[0]["type"], "change");
    assert_ne!(events[0]["id"], events[2]["id"]);
    assert_eq!(events[1], json!({"key":"enter","type":"key"}));
    assert_eq!(events[2]["change"], "newb");
    assert_eq!(events[3]["type"], "event");
    assert_eq!(events[3]["event"], "open");
    assert_eq!(events[3]["key"], "files");
    assert!(events[3]["path"].as_str().unwrap().ends_with("/files"));
}
