#[test]
fn a_final_newline_after_a_semicolon_is_whitespace() {
    let source = "export default function A(){return <div/>};";
    inuit_crepus::ReactScreen::parse(source).unwrap();
    inuit_crepus::ReactScreen::parse(&format!("{source}\n")).unwrap();
}
