//! Compare Crepuscularity's native tree directly with Inuit's frame. Reading
//! both through Inuit would hide errors in how it constructs the screen.

use inuit::{Host, kind_name};
use inuit_core::{Kind, Screen, tree::Axis};
use inuit_crepus::{lower, lower_for_inuit};
use serde_json::{Value, json};

fn compare_children(screen: &Screen<'_>, parent: u32, expected: &[Value]) {
    let parent = screen.node(parent).unwrap();
    assert_eq!(parent.children().len(), expected.len(), "{}", parent.path);
    for (index, element) in parent.children().zip(expected) {
        let node = screen.node(index).unwrap();
        assert_eq!(element["kind"], kind_name(node.kind), "{}", node.path);
        if let Some(id) = element["style"]["id"].as_str() {
            assert_eq!(node.key, id, "{}", node.path);
        }
        match node.kind {
            Kind::Stack => {
                let axis = match node.axis {
                    Axis::Column => "column",
                    Axis::Row => "row",
                };
                assert_eq!(element["axis"], axis, "{}", node.path);
                assert_eq!(
                    element["spacing"].as_f64().unwrap_or(0.),
                    f64::from(node.spacing)
                );
                compare_children(screen, index, element["children"].as_array().unwrap());
            }
            Kind::Text => {
                assert_eq!(element["content"], node.text, "{}", node.path);
                assert_eq!(node.child_count, 0);
            }
            _ => panic!("unexpected element at {}", node.path),
        }
    }
}

#[test]
fn indented_and_markup_crepus_keep_the_native_element_tree() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    for source in [
        include_str!("../../../examples/react/card.crepus"),
        include_str!("../../../examples/react/groups.crepus"),
    ] {
        let native: Value = serde_json::from_str(&lower(source, &json!({})).unwrap()).unwrap();
        let ir = lower_for_inuit(source).unwrap();
        let frame = host.frame(ir.as_bytes(), b"{}", 320., 180., 1.).unwrap();
        // Inuit adds a screen root above the template's top-level elements.
        compare_children(&frame.screen, 0, native["root"].as_array().unwrap());
    }
}
