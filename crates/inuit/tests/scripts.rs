//! A script keeps every edit it makes, and takes each step on the screen as
//! the step before it left it.

use serde_json::{Value, json};
use std::process::Command;

const FORM: &str = "div p-4\n  input #search bind=query placeholder=\"Search\" w-40 bg-[#27272a]\n  input #other bind=other placeholder=\"Other\" w-40 bg-[#27272a]\n  span text-zinc-100\n    \"{query}\"\n  button #save @click=\"save\" w-20 h-8 bg-[#3b82f6]\n    \"Save\"\n";

/// Runs a script on a form with two empty fields. Gives the lines it printed
/// and the tree of the screen as it is drawn afterwards, when a step changed
/// the screen.
fn script(name: &str, steps: Value) -> (Vec<Value>, Option<Value>) {
    render(name, FORM, r#"{"query":"","other":""}"#, steps)
}

fn render(name: &str, source: &str, data: &str, steps: Value) -> (Vec<Value>, Option<Value>) {
    let (output, tree) = run_script(name, source, data, steps);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let lines = String::from_utf8(output.stdout).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    (lines, tree)
}

fn run_script(name: &str, source: &str, data: &str, steps: Value) -> (std::process::Output, Option<Value>) {
    let folder = std::env::temp_dir();
    let file = |part: &str| folder.join(format!("inuit-{}-{name}-{part}", std::process::id()));
    let (screen, context, script, after) = (file("screen.inui"), file("context.json"), file("script.json"), file("after.json"));
    std::fs::write(&screen, source).unwrap();
    std::fs::write(&context, data).unwrap();
    std::fs::write(&script, steps.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_inuit"))
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"))
        .args([
            "render",
            screen.to_str().unwrap(),
            "--context",
            context.to_str().unwrap(),
            "--font",
            "fonts/Geist-Regular.ttf",
            "--script",
            script.to_str().unwrap(),
            "--after-tree",
            after.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let tree = std::fs::read(&after).ok().map(|bytes| serde_json::from_slice(&bytes).unwrap());
    for path in [screen, context, script, after] {
        let _ = std::fs::remove_file(path);
    }
    (output, tree)
}

/// The rectangle of the element a key names, in points, or its value when it
/// is an input.
fn element<'a>(tree: &'a Value, key: &str) -> &'a Value {
    tree["elements"].as_array().unwrap().iter().find(|element| element["key"] == key).unwrap_or_else(|| panic!("no element has the key {key}"))
}

#[test]
fn script_focus_cannot_keep_moving_its_own_input() {
    use std::time::{Duration, Instant};
    let folder = std::env::temp_dir();
    let file = |part: &str| folder.join(format!("inuit-{}-cycle-{part}", std::process::id()));
    let (screen, context, script, after) = (file("screen.inui"), file("context.json"), file("script.json"), file("after.json"));
    std::fs::write(&context, r#"{"draft":""}"#).unwrap();
    std::fs::write(&script, r#"[{"key":"title","type":"x"}]"#).unwrap();
    for order in [1, 2] {
        let source = format!("div\n  if {{inuit.focusNode == {order}}}\n    div #hint h-4\n  input #title bind=draft");
        std::fs::write(&screen, source).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_inuit"))
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"))
            .arg("render").arg(&screen).arg("--context").arg(&context)
            .args(["--font", "fonts/Geist-Regular.ttf", "--script"]).arg(&script)
            .arg("--after-tree").arg(&after).spawn().unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(5) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("script timed out for focusNode == {order}");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(child.wait().unwrap().success());
        let tree: Value = serde_json::from_slice(&std::fs::read(&after).unwrap()).unwrap();
        assert_eq!(element(&tree, "title")["text"], "x");
        assert_eq!(tree["accessibility"][0]["focused"], order == 1);
    }
    for path in [screen, context, script, after] {
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn live_focus_cannot_keep_moving_its_own_input() {
    use inuit::{Host, ScreenFrames};
    use inuit_window::{Frames, Input};
    let (done, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let source = "div\n  if {draft && inuit.focusNode == 2}\n    div #hint h-4\n  input #title bind=draft";
        let mut view = ScreenFrames::new(Host::new(font.to_vec(), 0).unwrap(), source, br#"{"draft":""}"#).unwrap();
        view.show(&[], 160., 96., 1., &mut |_| {}).unwrap();
        assert!(view.accessibility()[0].focused);
        view.show(&[Input::Text("x".into())], 160., 96., 1., &mut |_| {}).unwrap();
        let title = &view.accessibility()[0];
        assert_eq!(title.value.as_deref(), Some("x"));
        assert!(!title.focused && view.field().is_none());
        done.send(()).unwrap();
    });
    result.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
}

#[test]
fn a_script_follows_the_caret_when_a_hint_appears_and_disappears() {
    let source = "div\n  if {draft}\n    div #hint h-4\n  input #title bind=draft";
    let mut steps = vec![json!({"key":"title", "type":"x"})];
    for (name, expected) in [("insert-hint", "x"), ("remove-hint", "")] {
        let (lines, tree) = render(name, source, r#"{"draft":""}"#, json!(steps));
        let tree = tree.unwrap();
        let title = element(&tree, "title");
        assert_eq!(lines.last().unwrap()["change"], expected);
        assert_eq!(title["text"], expected);
        assert_eq!(tree["accessibility"][0]["key"], "title");
        assert_eq!(tree["accessibility"][0]["focused"], true);
        let [x, y, w, h]: [f64; 4] = serde_json::from_value(title["rect"].clone()).unwrap();
        let [cx, cy, cw, ch]: [f64; 4] = serde_json::from_value(title["caret"]["rect"].clone()).unwrap();
        assert!(cx >= x && cy >= y && cx + cw <= x + w && cy + ch <= y + h, "{title}");
        steps.push(json!({"press":"backspace"}));
    }
}

#[test]
fn tab_accepts_text_before_a_twin_disappears() {
    let source = "div\n  if {!draft}\n    input #title bind=draft\n  input #title bind=draft";
    let (_, tree) = render("twin-tab", source, r#"{"draft":""}"#, json!([{"press":"tab"}]));
    let tree = tree.unwrap();
    assert_eq!(tree["accessibility"][0]["focused"], true);
    assert_eq!(tree["accessibility"][1]["focused"], false);
    let (lines, tree) = render("twin-edit", source, r#"{"draft":""}"#, json!([{"press":"tab"}, {"type":"x"}]));
    let tree = tree.unwrap();
    assert_eq!(lines.last().unwrap()["change"], "x");
    assert_eq!(tree["accessibility"].as_array().unwrap().len(), 1);
    assert_eq!(tree["accessibility"][0]["focused"], false);
    assert_eq!(element(&tree, "title")["text"], "x");
}

#[test]
fn a_script_uses_the_line_mode_revealed_by_a_caret_move() {
    let source = "div\n  if {inuit.fields.title.caret == 1}\n    input #title bind=draft multiline\n  input #title bind=draft\n  input #title bind=draft";
    let steps = json!([{"key":"title", "press":"left"}, {"press":"enter"}]);
    let (lines, tree) = render("twin-enter", source, r#"{"draft":"ab"}"#, steps);
    assert_eq!(lines.last().unwrap()["change"], "a\nb");
    assert_eq!(element(&tree.unwrap(), "title")["text"], "a\nb");
}

#[test]
fn moving_the_caret_keeps_a_twin_focused_until_typing() {
    let source = "div\n  input #title bind=draft\n  input #title bind=draft";
    let data = r#"{"draft":"ab"}"#;
    let left = json!({"key":"title", "press":"left"});
    let (_, tree) = render("twin-left", source, data, json!([left]));
    assert_eq!(tree.unwrap()["accessibility"][0]["focused"], true);
    let (lines, tree) = render("twin-insert", source, data, json!([left, {"type":"x"}]));
    assert_eq!(lines.last().unwrap()["change"], "axb");
    assert!(tree.unwrap()["accessibility"].as_array().unwrap().iter().all(|node| node["focused"] == false));
}

#[test]
fn a_script_drops_focus_when_an_edit_removes_or_disables_the_input() {
    for (name, input) in [("missing", "if {!draft}\n    input #title bind=draft"), ("disabled", "input #title bind=draft disabled={draft}")] {
        let source = format!("div\n  {input}\n  input #mirror bind=draft");
        let (_, tree) = render(name, &source, r#"{"draft":""}"#, json!([{"key":"title", "type":"x"}]));
        let tree = tree.unwrap();
        assert_eq!(element(&tree, "mirror")["text"], "x");
        assert!(tree["accessibility"].as_array().unwrap().iter().all(|node| node["focused"] == false));
        if name == "disabled" {
            assert_eq!(tree["accessibility"][0]["disabled"], true);
        } else {
            assert_eq!(tree["accessibility"][0]["key"], "mirror");
        }
        let steps = json!([{"key":"title", "type":"x"}, {"type":"y"}]);
        let (output, _) = run_script(name, &source, r#"{"draft":""}"#, steps);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("a step that types names the field by its key"));
    }
}

#[test]
fn a_script_keeps_the_edit_of_a_field_when_it_moves_to_another() {
    let (lines, tree) = script(
        "edits",
        json!([
            { "key": "search", "type": "one" },
            { "key": "other", "type": "two" },
            { "key": "search", "press": "shift+left" },
        ]),
    );
    let tree = tree.unwrap();
    assert_eq!(
        (element(&tree, "search")["text"].clone(), element(&tree, "other")["text"].clone()),
        (json!("one"), json!("two")),
        "the edit of the first field is still there after the second was edited"
    );
    let changes: Vec<&str> = lines.iter().map(|line| line["change"].as_str().unwrap()).collect();
    assert_eq!(changes, ["one", "two"], "each edit is reported once, and moving back to the first field is no change: {lines:?}");
}

#[test]
fn select_all_without_a_key_replaces_text_after_focus_by_key() {
    let (lines, tree) = script(
        "select-all-by-key",
        json!([{ "key": "search", "type": "Seed" }, { "press": "cmd+a" }, { "type": "Z" }]),
    );
    assert_eq!(element(&tree.unwrap(), "search")["text"], "Z");
    assert_eq!(lines[1], json!({ "type": "key", "key": "cmd+a", "physical": "cmd+a" }));
    assert_eq!(lines[2]["change"], "Z");
}

#[test]
fn select_all_without_a_key_replaces_the_keyboard_focused_text() {
    let (lines, tree) = script(
        "select-all",
        json!([{ "press": "tab" }, { "type": "Seed" }, { "press": "cmd+a" }, { "type": "Z" }]),
    );
    assert_eq!(element(&tree.unwrap(), "search")["text"], "Z");
    assert_eq!(lines[2], json!({ "type": "key", "key": "cmd+a", "physical": "cmd+a" }));
    assert_eq!(lines[3]["change"], "Z");
}

#[test]
fn a_tap_that_names_a_node_by_its_key_reaches_that_node() {
    // A recorded tap may include a timestamp. A script may omit the type.
    let (lines, tree) = script(
        "taps",
        json!([{ "type": "tap", "key": "save", "t": 0.1 }, { "key": "save" }, { "key": "search" }]),
    );
    assert_eq!(lines, [
        json!({ "event": "save", "key": "save", "path": "screen/#0/save", "type": "event" }),
        json!({ "event": "save", "key": "save", "path": "screen/#0/save", "type": "event" }),
        json!({ "hit": false, "key": "search", "type": "tap" }),
    ]);
    assert!(tree.is_none(), "a tap changes nothing that the screen must be drawn again to show");
}

#[test]
fn a_step_that_types_the_word_tap_into_a_field_still_types_it() {
    // Before a tap could be written with a key, this step typed `tap` into
    // the field, and a script that does so keeps doing it.
    let (lines, tree) = script("types-tap", json!([{ "key": "search", "type": "tap" }]));
    assert_eq!(lines, [json!({ "change": "tap", "id": lines[0]["id"], "key": "search", "path": "screen/#0/search", "type": "change" })]);
    assert_eq!(element(&tree.unwrap(), "search")["text"], "tap");
}

#[test]
fn a_tap_after_an_edit_is_taken_where_the_edit_drew_the_screen() {
    let long = "a query long enough to wrap over several lines and move the button below it";
    let rect = |tree: &Value, key: &str| -> [f64; 4] {
        element(tree, key)["rect"].as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect::<Vec<_>>().try_into().unwrap()
    };
    let [x, y, w, h] = rect(&script("moved", json!([{ "key": "search", "type": long }])).1.unwrap(), "save");
    let (lines, _) = script(
        "tap",
        json!([{ "key": "search", "type": long }, { "x": x + w / 2.0, "y": y + h / 2.0 }]),
    );
    assert_eq!(lines[1], json!({ "event": "save", "key": "save", "path": "screen/#0/save", "type": "event" }), "the tap hits the button where the long text moved it: {lines:?}");
}
