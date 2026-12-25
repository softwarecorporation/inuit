use inuit_core::{Kind, read_view_ir, scratch::Scratch};
use inuit_crepus::{lower_for_inuit, lower_snapshot};

fn assert_texts(ir: &str, data: &[u8], expected: &[&str]) {
    let mut arena = [0; 64 * 1024];
    let screen = read_view_ir(
        ir.as_bytes(),
        Some(data),
        1.0,
        &mut Scratch::new(&mut arena),
    )
    .unwrap();
    let texts: Vec<_> = screen
        .nodes
        .iter()
        .filter(|node| node.kind == Kind::Text)
        .map(|node| node.text)
        .collect();
    assert_eq!(texts, expected);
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
