use crepuscularity_core::{ast::Node, parser::parse_template};
use inuit_crepus::lower_for_inuit;
use serde_json::Value;

const JSX: &str = include_str!("../../../examples/template-handlers/jsx.crepus");
const INDENT: &str = include_str!("../../../examples/template-handlers/indent.crepus");

#[test]
fn both_syntaxes_keep_the_field_binding_and_handler_arguments() {
    for source in [JSX, INDENT] {
        let nodes = parse_template(source).unwrap();
        let [Node::Element(root)] = nodes.as_slice() else {
            panic!("expected one container: {nodes:?}");
        };
        let [Node::Element(field), Node::Element(button)] = root.children.as_slice() else {
            panic!("expected an input and a button: {root:?}");
        };
        let ir: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        let children = &ir["root"][0]["children"];
        let bind = field.bindings.iter().find(|b| b.matches_prop("bind")).unwrap();
        assert_eq!(bind.value, "draft.title");
        assert_eq!(children[0]["bind"], bind.value);

        for (element, node, event, key, expected) in [
            (field, &children[0], "input", "onInput", "preview:{draft.id}"),
            (field, &children[0], "change", "onChange", "save:{draft.id}:{draft.title}"),
            (button, &children[1], "click", "onClick", "publish:{draft.id}:{draft.title}"),
        ] {
            assert_eq!(node["kind"], element.tag);
            let handler = element.event_handlers.iter().find(|h| h.event == event).unwrap();
            assert_eq!(handler.handler, expected, "{source}");
            assert_eq!(node[key], handler.handler, "{source}");
        }
    }
}
