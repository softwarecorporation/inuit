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
