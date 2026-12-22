use inuit_crepus::lower_react;
use serde_json::json;

#[test]
fn explicit_children_and_nested_children_agree() {
    let source = r#"function Label({children}) { return <span>{children}</span> }
        export default function A() { return <Label children="Hello"/> }"#;
    let nested = source.replace(r#"<Label children="Hello"/>"#, "<Label>Hello</Label>");
    assert_eq!(
        lower_react(source, &json!({})).unwrap(),
        lower_react(&nested, &json!({})).unwrap()
    );
}

#[test]
fn nested_children_override_a_spread_even_when_they_render_nothing() {
    let source = r#"function Label(props) { return <span>{props.children}</span> }
        export default function A({attrs, show}) { return <Label {...attrs}>{show && <span>New</span>}</Label> }"#;
    for show in [false, true] {
        let data = json!({"attrs":{"children":"Old"}, "show":show});
        let expected = source.replace(" {...attrs}", "");
        assert_eq!(
            lower_react(source, &data).unwrap(),
            lower_react(&expected, &data).unwrap()
        );
    }
}
