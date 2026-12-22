use inuit_crepus::lower_react;
use serde_json::json;

#[test]
fn renaming_a_map_parameter_to_children_preserves_the_row() {
    let source = "export default function A({rows, children}) { return <div>{rows.map(item => <span key={item}>{item}</span>)}</div> }";
    let data = json!({"rows":["north"]});
    assert_eq!(
        lower_react(&source.replace("item", "children"), &data).unwrap(),
        lower_react(source, &data).unwrap()
    );
}

#[test]
fn shadowing_the_props_object_is_local_to_the_map() {
    let source = r#"function List(props) { return <div>{props.rows.map(item => <span key={item.id}>{item.children}</span>)}{props.children}</div> }
        export default function A({rows}) { return <List rows={rows}>Footer</List> }"#;
    let data = json!({"rows":[{"id":"one","children":"north"}]});
    assert_eq!(
        lower_react(&source.replace("item", "props"), &data).unwrap(),
        lower_react(source, &data).unwrap()
    );
}
