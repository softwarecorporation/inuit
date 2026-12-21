use inuit_core::{Kind, read_view_ir, scratch::Scratch};
use inuit_crepus::lower_for_inuit;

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
