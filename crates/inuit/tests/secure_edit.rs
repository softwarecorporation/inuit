use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input};

#[test]
fn a_scrolled_password_keeps_the_caret_inside_the_unpadded_edge() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","secure":true,"style":{"width":36,"paddingHorizontal":0}}]}"#;
    let frame = host.frame(ir, br#"{"s":"abcdefg"}"#, 100., 50., 1.).unwrap();
    let mut fields = inuit::Fields::new();
    fields.focus_key(&frame, "#0").unwrap();
    fields.apply(&Input::Replace { range: 6..7, text: "😀".into() }).unwrap();
    fields.apply(&Input::Select { caret: 8, anchor: 6 }).unwrap();
    let data = fields.drawing_context(&serde_json::json!({})).to_string();
    for scale in [1., 2.] {
        let frame = host.frame(ir, data.as_bytes(), 36., 50., scale).unwrap();
        assert_eq!(frame.screen.nodes[1].text, "••••••••");
        let input = frame.layout.nodes[1];
        assert!(input.text_origin.0 < input.rect.x);
        let caret = input.caret.unwrap();
        assert!((caret.anchor_x - input.text_origin.0 - input.cells()[6].left).abs() < 0.01);
        assert_eq!(inuit::caret_rect(&frame).map(|(x, _, w, _)| (x, w)), Some((35. * scale, scale)));
    }
}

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
