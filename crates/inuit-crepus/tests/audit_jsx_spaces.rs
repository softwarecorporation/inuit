use inuit_crepus::lower_react;
use serde_json::json;

#[test]
fn indentation_preserves_spaces_around_a_binding() {
    let source =
        "export default function A({name}) { return <span>\n  Hello {name} today\n</span> }";
    let data = json!({"name":"Ada"});
    let single = source.replace("\n  ", "").replace('\n', "");
    assert_eq!(
        lower_react(source, &data).unwrap(),
        lower_react(&single, &data).unwrap()
    );
}
