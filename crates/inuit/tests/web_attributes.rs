use inuit::{Host, ScreenFrames, tap_line, tree_json};
use inuit_crepus::{lower_html, lower_react, lower_svelte, lower_tsx};
use inuit_window::Frames;
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};

fn host() -> Host {
    Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap()
}

fn screens(html: &str) -> [String; 4] {
    let jsx = format!(
        "export default function Page() {{ return {}; }}",
        html.replace(" for=", " htmlFor=")
    );
    let data = json!({});
    [
        lower_html(html).unwrap(),
        lower_svelte(html).unwrap(),
        lower_react(&jsx, &data).unwrap(),
        lower_tsx(&jsx, &data).unwrap(),
    ]
}

#[test]
fn label_and_field_metadata_reach_the_native_reader() {
    for ir in screens(
        r#"<form><label for="count">Count</label><input id="count" name="items" type="number" min="1" max="9" step="2" value="3" required aria-label="Item count" aria-invalid="false" /><hr /><button disabled>Send</button></form>"#,
    ) {
        let mut host = host();
        let frame = host.frame(ir.as_bytes(), b"{}", 320., 160., 1.).unwrap();
        let tree = tree_json(&frame);
        let entries = tree["accessibility"].as_array().unwrap();
        let field = entries.iter().find(|c| c["key"] == "count").unwrap();
        assert_eq!(field["name"], "Item count");
        assert_eq!(field["formName"], "items");
        assert_eq!(field["inputType"], "number");
        assert_eq!(field["value"], "3");
        assert_eq!(field["min"], "1");
        assert_eq!(field["max"], "9");
        assert_eq!(field["step"], "2");
        assert_eq!(field["required"], true);
        assert_eq!(field["invalid"], false);
        assert!(entries.iter().any(|c| c["labelFor"] == field["path"]));
        assert!(
            entries
                .iter()
                .any(|c| c["role"] == "button" && c["disabled"] == true)
        );
    }
}

#[test]
fn link_names_do_not_replace_ink_or_change_actions() {
    for ir in screens(
        r#"<nav><a href="/news" aria-label="Latest news">News</a><p>Read<br />the <a href="/archive" aria-label="Browse archives">archive</a>.</p></nav>"#,
    ) {
        let mut h = host();
        let frame = h.frame(ir.as_bytes(), b"{}", 320., 160., 1.).unwrap();
        assert!(frame.screen.nodes.iter().any(|n| n.text == "News"));
        assert!(
            frame
                .screen
                .nodes
                .iter()
                .any(|n| n.text == "Read\nthe archive.")
        );
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let mut view = ScreenFrames::from_ir(host(), ir.as_bytes().to_vec(), b"{}")
            .unwrap()
            .on_event(move |line| {
                sink.borrow_mut()
                    .push(serde_json::from_str::<Value>(line).unwrap())
            });
        view.frame(320., 160., 1., &[], &mut |_| {}).unwrap();
        for (name, target) in [("Latest news", "/news"), ("Browse archives", "/archive")] {
            let controls = view.accessibility();
            let link = controls
                .iter()
                .find(|c| c.name == name && c.semantics.role == "link")
                .unwrap();
            let [x, y, w, h] = link.rect;
            assert_eq!(
                tap_line(&frame, x + w / 2., y + h / 2., Value::Null)["event"],
                target
            );
            (link.activate)();
            view.frame(320., 160., 1., &[], &mut |_| {}).unwrap();
            assert_eq!(events.borrow().last().unwrap()["event"], target);
        }
    }
}
