use inuit::{Fields, Host, PressScript, replay, tree_json};
use serde_json::{Value, json};

const GENERAL: &str = include_str!("../../../examples/settings/general.inui");
const DEFAULT: &[u8] = include_bytes!("../../../examples/settings/default.json");

fn host() -> Host {
    let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    Host::new(font.to_vec(), 0).unwrap()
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
        "Launch at Login Automatically start Rover when you log in"
    );
    assert_eq!(launch["focused"], false);
    assert_eq!(launch["disabled"], false);
    assert_eq!(launch["pressed"], false);
    let title = before["accessibility"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "Launch at Login")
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
    assert_eq!(search["name"], "Search for apps and commands…");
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
        assert_eq!(field.name, "Search for apps and commands…");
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
