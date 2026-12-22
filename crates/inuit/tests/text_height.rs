use inuit::{Fields, Host, caret_rect, software, tap_line};
use serde_json::json;

#[test]
fn centered_text_uses_the_final_height_inside_asymmetric_padding() {
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let data = br#"{"s":"abcd","inuit":{"fields":{"input":{"caret":2}}}}"#;
    for (axis, classes) in [("column", vec!["grid", "grid-cols-1"]), ("overlay", vec![])] {
        for kind in ["input", "text"] {
            for (limit, height) in [("maxHeight", -1), ("minHeight", 40)] {
                for scale in [1., 2.] {
                    let mut render = |fixed: bool| {
                        let mut child = if kind == "input" {
                            json!({"kind":"input","bind":"s"})
                        } else {
                            json!({"kind":"text","parts":[{"kind":"expr","value":"s","link":"go","onClick":"/go"}]})
                        };
                        child["style"] = json!({"id":kind,"width":120,"height":if fixed {60} else {height},
                            "textAlign":"center","fontSize":20,"paddingTop":10,"paddingBottom":4});
                        if !fixed {
                            child["style"][limit] = json!(60);
                        }
                        let ir = json!({"version":7,"root":[{"kind":"stack","axis":axis,
                            "style":{"width":120,"height":100,"classes":classes},"children":[child]}]}).to_string();
                        let frame = host.frame(ir.as_bytes(), data, 120., 100., scale).unwrap();
                        let node = frame.layout.nodes[2];
                        let hits = [15., 25., 45., 55., 61.].map(|y| {
                            let (x, y) = (60. * scale, y * scale);
                            if kind == "input" {
                                let mut fields = Fields::new();
                                fields.focus(&frame, x, y);
                                fields.field().map(|field| field.caret)
                            } else {
                                (tap_line(&frame, x, y, json!(null))["type"] == "event")
                                    .then_some(0)
                            }
                        });
                        (
                            (node.rect.h, node.text_origin.1, caret_rect(&frame), hits),
                            software(&frame),
                        )
                    };
                    let (fixed, reference) = render(true);
                    let (bounded, pixels) = render(false);
                    assert_eq!((fixed.0, fixed.1), (60. * scale, 20. * scale));
                    assert_eq!(fixed.2.is_some(), kind == "input");
                    assert!(fixed.3[1].is_some());
                    assert_eq!(bounded, fixed, "{axis} {kind} {limit} at {scale}x");
                    assert!(pixels == reference, "{axis} {kind} {limit} at {scale}x");
                }
            }
        }
    }
}
