use inuit::{Fields, Host, caret_rect, software};
use serde_json::json;

fn compare(grid: bool, input: bool) {
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let data = br#"{"s":"abc defg","inuit":{"fields":{"q":{"caret":7}}}}"#;
    for scale in [1., 2.] {
        let mut render = |fixed| {
            let mut child = if input {
                json!({"kind":"input","bind":"s","multiline":true})
            } else {
                json!({"kind":"text","bind":"s"})
            };
            child["style"] =
                json!({"id":"q","fontSize":20,"paddingHorizontal":4,"textAlign":"end"});
            let width = if input { 64 } else { 56 };
            child["style"][if fixed { "width" } else { "maxWidth" }] = json!(width);
            if input && !fixed {
                child["style"]["width"] = json!(-1);
            }
            let mut parent = json!({"kind":"stack","axis":"overlay","style":{"width":180,"height":80},"children":[child]});
            if grid {
                parent["axis"] = json!("column");
                parent["style"]["classes"] = json!(["grid", "grid-cols-1"]);
            }
            let ir = json!({"version":7,"root":[parent]}).to_string();
            let frame = host.frame(ir.as_bytes(), data, 180., 80., scale).unwrap();
            let node = frame.layout.nodes[2];
            let mut hits = vec![];
            if input {
                for y in [13., 39.] {
                    for x in [13., 37., 60.] {
                        let mut fields = Fields::new();
                        fields.focus(&frame, x * scale, y * scale);
                        hits.push(fields.field().unwrap().caret);
                    }
                }
            }
            (
                (
                    node.rect.w,
                    node.text.unwrap().lines,
                    node.text_origin,
                    caret_rect(&frame),
                    hits,
                ),
                software(&frame),
            )
        };
        let (fixed, expected_pixels) = render(true);
        let (capped, pixels) = render(false);
        assert_eq!(fixed.1, 2);
        assert_eq!(fixed.3.is_some(), input);
        assert_eq!(capped, fixed);
        assert!(pixels == expected_pixels);
    }
}

#[test]
fn grid_text() {
    compare(true, false);
}
#[test]
fn overlay_text() {
    compare(false, false);
}
#[test]
fn grid_multiline() {
    compare(true, true);
}
#[test]
fn overlay_multiline() {
    compare(false, true);
}
