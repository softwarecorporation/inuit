use inuit::{Fields, Host};
use inuit_window::Input;

#[test]
fn replacing_a_combining_mark_keeps_the_base_letter() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s"}]}"#;
    let frame = host.frame(ir, br#"{"s":"e\u0301"}"#, 200., 60., 1.).unwrap();
    let mut fields = Fields::new();
    fields.focus_key(&frame, "#0").unwrap();
    fields.apply(&Input::Replace { range: 1..2, text: String::new() }).unwrap();
    assert_eq!(fields.field().unwrap().text, "e");
}
