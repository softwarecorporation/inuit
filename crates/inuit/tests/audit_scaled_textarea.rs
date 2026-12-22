use inuit::{Fields, Host};

#[test]
fn scaled_textarea_tap_uses_local_coordinates() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    for scale in [1, 2] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
            "style":{"width":150,"height":60,"fontSize":20,"scaleX":scale,"classes":["origin-top-left"]}}]}).to_string();
        let frame = host.frame(ir.as_bytes(), br#"{"s":"mmmm"}"#, 300., 60., 1.).unwrap();
        let input = frame.layout.nodes[1];
        let x = input.text_origin.0 + input.text.unwrap().glyphs[1].x;
        let mut fields = Fields::new();
        fields.focus(&frame, x * scale as f32, input.text_origin.1 + 10.);
        assert_eq!(fields.field().unwrap().caret, 1, "scale {scale}");
    }
}
