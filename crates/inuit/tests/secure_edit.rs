use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input};

#[test]
fn tapping_after_three_bullets_places_the_caret_after_a_and_the_smiley() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"user.secret","secure":true}]}"#;
    let data = r#"{"user":{"secret":"a😀b"}}"#;
    let frame = host.frame(ir, data.as_bytes(), 240., 50., 1.).unwrap();
    assert_eq!(frame.screen.nodes[1].text, "••••");
    assert!(!inuit::tree_json(&frame).to_string().contains("a😀b"));
    let laid = frame.layout.nodes[1];
    let mut fields = inuit::Fields::new();
    fields.focus(&frame, laid.text_origin.0 + laid.text.unwrap().cells[2].right, 14.);
    assert_eq!(fields.field().unwrap().caret, 3);
    let change = fields.apply(&Input::Text("X".into())).unwrap().unwrap();
    assert_eq!(change.value, "a😀Xb");
}

#[test]
fn focus_and_host_echo_never_replace_the_binding_with_bullets() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let host = Host::new(font.to_vec(), 0).unwrap();
    let mut app = ScreenFrames::new(host, "input #pass type=password bind=user.secret w-60 h-12\n", br#"{"user":{"secret":"abc"}}"#).unwrap();
    app.frame(240., 48., 1., &[Input::Text("d".into())], &mut |_| {}).unwrap();
    assert_eq!(Frames::field(&app).unwrap().text, "abcd");
    app.handle().set_data(br#"{"user":{"secret":"abcd"}}"#).unwrap();
    app.frame(240., 48., 1., &[], &mut |_| {}).unwrap();
    assert_eq!(Frames::field(&app).unwrap().text, "abcd");
}
