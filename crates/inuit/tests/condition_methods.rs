use inuit_core::{Kind, read_view_ir, scratch::Scratch};
use inuit_crepus::{lower, lower_for_inuit, lower_snapshot};

fn assert_texts(ir: &str, data: &[u8], expected: &[&str]) {
    let mut arena = [0; 64 * 1024];
    let screen = read_view_ir(
        ir.as_bytes(),
        Some(data),
        1.0,
        &mut Scratch::new(&mut arena),
    )
    .unwrap();
    // Follow the tree: sibling subtrees are not stored in display order.
    let mut texts = Vec::new();
    let mut pending = vec![0];
    while let Some(index) = pending.pop() {
        let node = screen.node(index).unwrap();
        if node.kind == Kind::Text {
            texts.push(node.text);
        }
        pending.extend(node.children().rev());
    }
    assert_eq!(texts, expected);
}

#[test]
fn childless_button_literals_match_native_and_only_paths_stay_live() {
    let source = "button label=\"{name}\"\nbutton label={true}\nbutton label={42}\nbutton label={name}\n";
    let live = lower_for_inuit(source).unwrap();
    let mut host = inuit::Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
    for name in [" Alice ", "Bob", "\tClaire  "] {
        let data = serde_json::json!({"name":name});
        let native: serde_json::Value = serde_json::from_str(&lower(source, &data).unwrap()).unwrap();
        let labels: Vec<_> = native["root"].as_array().unwrap().iter()
            .map(|button| button["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["{name}", "true", "42", name.trim()]);
        let data = data.to_string();
        assert_texts(&live, data.as_bytes(), &labels);
        let frame = host.frame(live.as_bytes(), data.as_bytes(), 240., 240., 1.).unwrap();
        let visible: Vec<_> = frame.screen.nodes[0].children().map(|id| {
            let child = frame.screen.node(id).unwrap().children().next().unwrap();
            frame.screen.node(child).unwrap().text
        }).collect();
        assert_eq!(visible, labels);
        let tree = inuit::tree_json(&frame);
        let names: Vec<_> = tree["accessibility"].as_array().unwrap().iter()
            .filter(|node| node["role"] == "button").map(|node| node["name"].as_str().unwrap()).collect();
        assert_eq!(names, labels);
    }
}

#[test]
fn declarations_alone_do_not_hide_a_button_label() {
    let source = "button label=\"Open\" @click=\"open\"\n  $: let unused = \"x\"\n";
    assert_texts(&lower_for_inuit(source).unwrap(), b"{}", &["Open"]);
    let bound = r#"<button label={title}><let name="title" value="inner"/></button>"#;
    assert_texts(&lower_for_inuit(bound).unwrap(), br#"{"title":"Save"}"#, &["Save"]);
    let invalid = source.replace("\"x\"", "count + 1");
    assert!(lower_for_inuit(&invalid).unwrap_err().to_string().contains("count + 1"));
    let live = lower_for_inuit(&source.replace("\"x\"", "name")).unwrap();
    assert_texts(&live, br#"{"name":"Alice"}"#, &["Open"]);
    let mut arena = [0; 64 * 1024];
    let result = read_view_ir(live.as_bytes(), Some(br#"{"name":[]}"#), 1., &mut Scratch::new(&mut arena));
    let error = result.expect_err("the button must validate the unused declaration");
    assert!(error.to_string().contains("name"), "{error}");
}

#[test]
fn generated_labels_center_unless_the_button_sets_alignment() {
    use inuit_core::tree::Justify;
    let live = lower_for_inuit("div w-[240px]\n  button #open label=\"Open\" h-[48px]\n  button label=\"Next\" justify-end\n  button\n    span\n      \"{name}\"").unwrap();
    let mut host = inuit::Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
    let frame = host.frame(live.as_bytes(), br#"{"name":" Alice "}"#, 240., 240., 1.).unwrap();
    let screen = &frame.screen;
    let open = screen.find("open").unwrap();
    let label = screen.node(open).unwrap().children().next().unwrap();
    let button = frame.layout.nodes[open as usize].rect;
    let text = frame.layout.nodes[label as usize].rect;
    assert!(text.h < button.h);
    assert!((text.x + text.w / 2. - button.x - button.w / 2.).abs() < 1.);
    assert!((text.y + text.h / 2. - button.y - button.h / 2.).abs() < 1.);
    let positions: Vec<_> = screen.nodes.iter().filter(|n| n.kind == Kind::Button).map(|n| n.justify).collect();
    assert_eq!(positions, [Justify::Center, Justify::End, Justify::Start]);
    assert!(screen.nodes.iter().any(|n| n.text == " Alice "));
}

#[test]
fn generated_labels_follow_responsive_text_styles() {
    use inuit_core::tree::Align;
    let live = lower_for_inuit(r#"button label={title} w-[80px] text-left line-clamp-1 sm:text-right sm:line-clamp-2 dark:truncate"#).unwrap();
    let mut host = inuit::Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
    for (width, appearance, align, lines) in [
        (639., "light", Align::Start, 1),
        (640., "light", Align::End, 2),
        (640., "dark", Align::End, 1),
        (639., "light", Align::Start, 1),
    ] {
        let data = serde_json::json!({"title":"One two three", "inuit":{"appearance":appearance}}).to_string();
        let frame = host.frame(live.as_bytes(), data.as_bytes(), width, 160., 1.).unwrap();
        let label = frame.screen.nodes.iter().find(|n| n.kind == Kind::Text).unwrap();
        assert_eq!(label.text, "One two three");
        assert_eq!((label.style.text_align, label.style.line_clamp), (align, lines), "{width} {appearance}");
    }
}

#[test]
fn generated_labels_leave_spacing_on_the_button() {
    use inuit_core::tree::Edges;
    let live = lower_for_inuit(r#"button label="Open" p-4 m-2 sm:p-2 sm:m-1"#).unwrap();
    let mut host = inuit::Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
    for width in [639., 640.] {
        let frame = host.frame(live.as_bytes(), b"{}", width, 160., 1.).unwrap();
        let button = frame.screen.nodes.iter().find(|n| n.kind == Kind::Button).unwrap();
        let label = frame.screen.node(button.children().next().unwrap()).unwrap();
        assert!(button.style.padding.left > 0. && button.style.margin.top > 0.);
        assert_eq!((label.style.padding, label.style.margin), (Edges::ZERO, Edges::ZERO));
    }
}

#[test]
fn responsive_mesh_keeps_only_the_generated_name() {
    let source = "vstack sm:mesh-3d w-[256px] h-[192px]\n  button label=\"Port\" sm:triangle-[-3,-2,2,6,-4,4,0,5,4] bg-[#ec5247]";
    let live = lower_for_inuit(source).unwrap();
    let mut host = inuit::Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
    for width in [639., 640., 639.] {
        let frame = host.frame(live.as_bytes(), b"{}", width, 240., 1.).unwrap();
        let button = frame.screen.nodes.iter().find(|n| n.kind == Kind::Button).unwrap();
        assert_eq!(button.name, "Port");
        assert_eq!(button.children().len(), usize::from(width < 640.));
    }
    let local = lower_for_inuit(&format!("{source}\n    $: let unused = name")).unwrap();
    let frame = host.frame(local.as_bytes(), br#"{"name":"A"}"#, 640., 240., 1.).unwrap();
    let button = frame.screen.nodes.iter().find(|n| n.kind == Kind::Button).unwrap();
    assert_eq!((button.name, button.children().len()), ("Port", 0));
    assert!(host.frame(local.as_bytes(), br#"{"name":[]}"#, 640., 240., 1.).is_err());
    let explicit = lower_for_inuit(&format!("{source}\n    span\n      \"{{name}}\"")).unwrap();
    assert!(host.frame(explicit.as_bytes(), br#"{"name":"Port"}"#, 640., 240., 1.).is_err());
}

#[test]
fn match_keeps_one_column_and_the_first_arm() {
    let indent = r#"match {state}
  "a&&b" =>
    span "first"
  a&&b =>
    span "duplicate"
  "_" =>
    span "literal"
  _ =>
    span "other"
  later =>
    span "unreachable"
"#;
    let markup = r#"<match on={state}>
      <case pattern="a&&b"><span>first</span></case>
      <case when="a&&b"><span>duplicate</span></case>
      <case pattern={"_"}><span>literal</span></case>
      <case><span>other</span></case>
      <case match="later"><span>unreachable</span></case>
    </match>"#;
    let live = lower_for_inuit(indent).unwrap();
    assert_eq!(live, lower_for_inuit(markup).unwrap());
    for (state, label) in [("a&&b", "first"), ("_", "literal"), ("later", "other"), ("a&&b", "first")] {
        let data = serde_json::json!({"state":state});
        for source in [indent, markup] {
            assert_texts(&lower(source, &data).unwrap(), b"{}", &[label]);
            assert_texts(&lower_snapshot(source, &data).unwrap(), b"{}", &[label]);
        }
        assert_texts(&live, data.to_string().as_bytes(), &[label]);
    }
    let no_default = indent.split("  _ =>").next().unwrap();
    let ir = lower_for_inuit(no_default).unwrap();
    let mut arena = [0; 64 * 1024];
    let screen = read_view_ir(ir.as_bytes(), Some(b"{}"), 1.0, &mut Scratch::new(&mut arena)).unwrap();
    assert_eq!(screen.nodes.len(), 2); // Root and the empty match column.
}

#[test]
fn match_depth_includes_the_enclosing_screen_and_arm_contents() {
    let arm = "<case pattern=\"x\"><span>item</span></case>";
    let limit = format!("<match on={{state}}>{}</match>", arm.repeat(21));
    assert_texts(&lower_for_inuit(&limit).unwrap(), b"{}", &[]);
    for source in [
        &format!("<div>{limit}</div>"),
        "<match on={state + 1}><case/></match>",
        "<match on={state.upper}><case/></match>",
        "<match on={null.kind}><case/></match>",
        r#"<match on={state}><case pattern={""}/></match>"#,
        r#"<match on={state}><case pattern="[1 items]"/></match>"#,
        "<match on={x} value={y}></match>",
        "match {x}\n  {} =>\n    span \"bad\"\n",
    ] {
        assert!(lower_for_inuit(source).is_err(), "{source}");
    }
}

#[test]
fn each_loop_item_selects_its_own_match_arm() {
    let source = r#"<for let="row" in={rows}><match on={row.kind}>
        <case pattern="file"><span>{row.name}</span></case>
        <case><span>folder</span></case>
    </match></for>"#;
    let data = serde_json::json!({"rows":[{"kind":"file","name":"a"},{"kind":"dir"},{"kind":"file","name":"b"}]});
    let expected = ["a", "folder", "b"];
    // Native View IR retains the loop but resolves match before row is bound.
    // The snapshot evaluates the same Crepus expression in each row's scope.
    assert_texts(&lower_snapshot(source, &data).unwrap(), b"{}", &expected);
    assert_texts(&lower_for_inuit(source).unwrap(), data.to_string().as_bytes(), &expected);
}

#[test]
fn live_declarations_capture_before_shadowing_and_default_only_absent_names() {
    let indent = r#"$: default name = " Guest "
$: let title = name.trim.upper
$: let size = title.len
span "[{title}:{size}]"
div
  $: let title = title
  $: default title = "wrong"
  match {title}
    GUEST =>
      $: let title = name.trim
      span "{title}"
    _ =>
      $: let title = other
      span "{title}"
  span "after:{title}"
"#;
    let jsx = r#"<let-default name="name" value=" Guest "/>
      <let name="title" value={name.trim.upper}/><let name="size" value={title.len}/>
      <span>[{title}:{size}]</span><div>
        <let name="title" value={title}/><let-default name="title" value="wrong"/>
        <match on={title}>
          <case pattern="GUEST"><let name="title" value={name.trim}/><span>{title}</span></case>
          <case><let name="title" value={other}/><span>{title}</span></case>
        </match><span>after:{title}</span>
      </div>"#;
    for source in [indent, jsx] {
        let live = lower_for_inuit(source).unwrap();
        for (data, expected) in [
            (serde_json::json!({}), ["[GUEST:5]", "Guest", "after:GUEST"]),
            (serde_json::json!({"name":" éß ", "other":"alt"}), ["[ÉSS:3]", "alt", "after:ÉSS"]),
            (serde_json::json!({"name":null, "other":"empty"}), ["[:]", "empty", "after:"]),
        ] {
            assert_texts(&lower_snapshot(source, &data).unwrap(), b"{}", &expected);
            assert_texts(&live, data.to_string().as_bytes(), &expected);
        }
    }
}

#[test]
fn declarations_do_not_escape_their_loop_iteration() {
    let source = r#"$: let title = "outside"
for group in {groups}
  $: let title = group.name
  for row in {group.rows}
    $: default label = row.name
    $: let title = label
    span "{title}"
  span "{title}"
span "{title}"
"#;
    let data = serde_json::json!({"groups":[
        {"name":"a", "rows":[{"name":"one"},{"name":"two"}]},
        {"name":"b", "rows":[{"name":"three"}]}
    ]});
    let expected = ["one", "two", "a", "three", "b", "outside"];
    assert_texts(&lower_snapshot(source, &data).unwrap(), b"{}", &expected);
    assert_texts(&lower_for_inuit(source).unwrap(), data.to_string().as_bytes(), &expected);
}

#[test]
fn quoted_section_marker_is_live_text() {
    let source = r#"$: let title = "ok"
span
  "first
  --- Example
  {title}"
"#;
    let expected = ["first\n--- Example\nok"];
    assert_texts(&lower_snapshot(source, &serde_json::json!({})).unwrap(), b"{}", &expected);
    assert_texts(&lower_for_inuit(source).unwrap(), b"{}", &expected);
}

#[test]
fn live_declaration_errors_name_the_expression() {
    let library = "--- One\n$: default title = \"one\"\n--- Two\nspan \"{title}\"\n";
    assert!(lower_for_inuit(library).unwrap_err().to_string().contains("component library"));
    let bad = "$: let title = name.upper()\n";
    assert_eq!(lower_for_inuit(bad).unwrap_err(), lower(bad, &serde_json::json!({})).unwrap_err());
    for expr in ["count + 1", "name.lower", "12"] {
        let error = lower_for_inuit(&format!("$: let title = {expr}\n")).unwrap_err();
        assert!(error.to_string().contains(expr), "{error}");
    }
    let deep = "$: let title = name\n".repeat(24);
    assert!(lower_for_inuit(&deep).unwrap_err().to_string().contains("depth"));
    for (tail, data, name) in [
        ("span \"{title}\"", r#"{"name":[]}"#, "name"),
        ("input bind={title}", r#"{"name":"A"}"#, "title"),
    ] {
        let live = lower_for_inuit(&format!("$: let title = name\n{tail}\n")).unwrap();
        let mut arena = [0; 64 * 1024];
        let error = read_view_ir(live.as_bytes(), Some(data.as_bytes()), 1., &mut Scratch::new(&mut arena)).unwrap_err();
        assert!(error.to_string().contains(name), "{error}");
    }
}

#[test]
fn license_lines_choose_a_branch_for_each_crlf_line() {
    let ir = lower_for_inuit(
        r#"div
  for line in {license.lines()}
    if {line.is_empty()}
      span
        "blank"
    else
      span
        "{line}"
"#,
    )
    .unwrap();
    let data = br#"{"license":"First\r\n\r\nLast\r\n"}"#;
    assert_texts(&ir, data, &["First", "blank", "Last"]);
}

#[test]
fn a_single_if_shows_text_only_for_an_empty_line() {
    let ir = lower_for_inuit("if {line.is_empty()}\n  span\n    \"blank\"\n").unwrap();
    assert_texts(&ir, br#"{"line":""}"#, &["blank"]);
    assert_texts(&ir, br#"{"line":"text"}"#, &[]);
}

#[test]
fn quoted_operators_select_the_same_live_and_snapshot_branch() {
    let source = r#"div
  if {ready && state == "a&&b" && state != "=="}
    span
      "match"
  else
    span
      "other"
"#;
    let live = lower_for_inuit(source).unwrap();
    for (state, label) in [("a&&b", "match"), ("==", "other")] {
        let data = serde_json::json!({"ready": true, "state": state});
        let snapshot = lower_snapshot(source, &data).unwrap();
        assert_texts(&snapshot, b"{}", &[label]);
        assert_texts(&live, data.to_string().as_bytes(), &[label]);
    }
}

#[test]
fn missing_numbers_select_the_same_live_and_snapshot_branch() {
    for (condition, context, label) in [
        ("self.count > 0", "{}", "no"),
        ("score <= 80", "{}", "yes"),
        ("score >= 90", r#"{"score":null}"#, "no"),
        ("score < -1", "{}", "yes"),
        ("-1.5 > score", "{}", "yes"),
        ("count <= missing", r#"{"count":0}"#, "no"),
        ("score <= missing", "{}", "yes"),
        ("score >= 90", r#"{"score":90}"#, "yes"),
    ] {
        let source = format!("if {{{condition}}}\n  span \"yes\"\nelse\n  span \"no\"\n");
        let snapshot = lower_snapshot(&source, &serde_json::from_str(context).unwrap()).unwrap();
        assert_texts(&snapshot, b"{}", &[label]);
        assert_texts(&lower_for_inuit(&source).unwrap(), context.as_bytes(), &[label]);
    }
}

#[test]
fn adjacent_integers_stay_distinct_in_live_conditions() {
    for (left, right) in [
        ("9007199254740992", "9007199254740993"),
        ("-10000000000000000", "-9999999999999999"),
        ("-9223372036854775808", "-9223372036854775807"),
        ("9223372036854775806", "9223372036854775807"),
        ("9999999999999999999", "10000000000000000000"),
        ("18446744073709551614", "18446744073709551615"),
        ("9007199254740992.0", "9007199254740993"),
        ("-9007199254740993", "-9007199254740992e0"),
        ("9223372036854775807", "9223372036854775808e0"),
        ("18446744073709551615", "18446744073709551616"),
    ] {
        let condition = format!("a != b && a < {right} && {left} < b && b > a && {left} == a && b == {right}");
        let data = format!(r#"{{"a":{left},"b":{right}}}"#);
        for source in [
            format!("if {{{condition}}}\n  span \"distinct\"\n"),
            format!("<if condition={{{condition}}}><span>distinct</span></if>"),
        ] {
            assert_texts(&lower_for_inuit(&source).unwrap(), data.as_bytes(), &["distinct"]);
        }
    }
}

#[test]
fn only_plain_in_range_integers_keep_their_original_digits() {
    let ir = lower_for_inuit(r#"<if condition={id == peer}><span>{id}</span></if>"#).unwrap();
    for (id, peer, label) in [
        ("-9223372036854775808", "-9223372036854775808e0", "-9223372036854775808"),
        ("-9223372036854775809", "-9223372036854775808", "-9223372036854776000"),
        ("18446744073709551616", "18446744073709551616e0", "18446744073709552000"),
        ("9007199254740993e0", "9007199254740992", "9007199254740992"),
        ("9007199254740993.0", "9007199254740994", "9007199254740994"),
    ] {
        let data = format!(r#"{{"id":{id},"peer":{peer}}}"#);
        assert_texts(&ir, data.as_bytes(), &[label]);
    }
}

#[test]
fn boolean_and_null_literals_select_the_same_live_and_snapshot_branch() {
    for source in [
        r#"div
  if {ready == false}
    span
      "offline"
  if {ready == null && None == none && !Null}
    span
      "connecting"
  if {true == ready}
    span
      "online"
"#,
        r#"<div>
          <if condition={ready == false}><span>offline</span></if>
          <if condition={ready == null && None == none && !Null}><span>connecting</span></if>
          <if condition={true == ready}><span>online</span></if>
        </div>"#,
    ] {
        let live = lower_for_inuit(source).unwrap();
        for (ready, label) in [("true", "online"), ("false", "offline"), ("null", "connecting")] {
            let data = format!(r#"{{"ready":{ready},"true":false,"false":true,"None":42}}"#);
            let snapshot = lower_snapshot(source, &serde_json::from_str(&data).unwrap()).unwrap();
            assert_texts(&snapshot, b"{}", &[label]);
            assert_texts(&live, data.as_bytes(), &[label]);
        }
    }
}

#[test]
fn file_frames_resolve_scoped_declarations_in_both_syntaxes() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/template-expressions");
    let data = include_bytes!("../../../examples/template-expressions/data.json");
    for file in ["indent.crepus", "jsx.crepus"] {
        let path = dir.join(file);
        let empty = serde_json::json!({});
        let source = std::fs::read_to_string(&path).unwrap();
        let native: serde_json::Value = serde_json::from_str(&lower(&source, &empty).unwrap()).unwrap();
        let actual = inuit_crepus::lower_for_frame_at(&path, &empty).unwrap();
        // Native retains the loop and the binding alongside its resolved text.
        let outer = native["root"][0]["children"][1]["content"].as_str().unwrap();
        assert_eq!(outer, "Outer");
        assert_texts(&actual, b"{}", &[outer]);
        let actual = inuit_crepus::lower_for_frame_at(&path, &serde_json::from_slice(data).unwrap()).unwrap();
        assert_texts(&actual, data, &["EAST", "photos", "EAST", "WEST", "Outer"]);
    }
}
