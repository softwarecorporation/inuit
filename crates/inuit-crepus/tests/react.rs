use inuit_crepus::{ReactScreen, lower_for_inuit, lower_react};
use serde_json::{Value, json};

const ROWS: &str = include_str!("../../../examples/react/rows.jsx");

#[test]
fn both_readers_give_the_same_view_ir() {
    for (jsx, data, template) in [
        (
            include_str!("../../../examples/react/card.jsx"),
            include_str!("../../../examples/react/card.json"),
            include_str!("../../../examples/react/card.crepus"),
        ),
        (
            ROWS,
            include_str!("../../../examples/react/rows.json"),
            include_str!("../../../examples/react/rows.crepus"),
        ),
    ] {
        let ir = lower_react(jsx, &serde_json::from_str(data).unwrap()).unwrap();
        assert_eq!(ir, lower_for_inuit(template).unwrap());
    }
}

#[test]
fn each_render_uses_the_current_keys_condition_and_action() {
    let screen = ReactScreen::parse(ROWS).unwrap();
    for (ids, shown, action) in [
        (["a", "b"], false, "pick"),
        (["b", "a"], true, "open"),
        (["b", "c"], false, "pick"),
    ] {
        let rows = ids.map(|id| json!({"id":id,"name":"{literal}"}));
        let ir = screen
            .render(&json!({"rows":rows,"shown":shown,"onPick":action}))
            .unwrap();
        let ir: Value = serde_json::from_str(&ir).unwrap();
        let children = ir["root"][0]["children"].as_array().unwrap();
        assert_eq!(children.len(), 2 + usize::from(shown));
        for (row, id) in children.iter().zip(ids) {
            assert_eq!(row["style"]["id"], id);
            assert_eq!(row["onClick"], action);
            assert_eq!(row["children"][0]["content"], "{literal}");
        }
        if shown {
            assert_eq!(children[2]["content"], "Picked");
        }
    }
}

#[test]
fn refuses_unsupported_code_by_name_and_position() {
    for (source, name, location) in [
        ("import React from 'react';", "import", "1:1"),
        (
            "export default function A() {\n  const [x] = useState(0); return <span/>; }",
            "useState",
            "2:3",
        ),
        (
            "export default function A() { return <span>{run()}</span>; }",
            "run",
            "1:45",
        ),
        (
            "export default function A() { return <span>{missing}</span>; }",
            "missing",
            "1:45",
        ),
        (
            "export default function A() { return <div style={{ float: 'left' }}/>; }",
            "float",
            "1:38",
        ),
        (
            "export default function A() { return <div>{rows.map(r => <span/>)}</div>; }",
            "key",
            "1:58",
        ),
        (
            "export default function A() { return <div>{ok && <span>{x + y}</span>}</div>; }",
            "+",
            "1:59",
        ),
        (
            "export default function A() { return <A/>; }",
            "recursive",
            "1:38",
        ),
    ] {
        let err = lower_react(source, &json!({})).unwrap_err().to_string();
        assert!(err.contains(name) && err.contains(location), "{err}");
    }
}

#[test]
fn duplicate_keys_are_not_positions() {
    let row = json!({"name":"Same", "id":"a"});
    let err = lower_react(
        ROWS,
        &json!({"rows":[row,row],"shown":false,"onPick":"pick"}),
    )
    .unwrap_err();
    assert!(err.to_string().contains("duplicate sibling key a"));
}

#[test]
fn numeric_keys_follow_the_row_across_json_spellings() {
    let screen = ReactScreen::parse(ROWS).unwrap();
    let render = |ids: &str| {
        let ids: Vec<Value> = serde_json::from_str(ids).unwrap();
        let rows: Vec<_> = ids
            .into_iter()
            .map(|id| json!({"id":id,"name":"Sam"}))
            .collect();
        screen.render(&json!({"rows":rows,"shown":false,"onPick":"pick"}))
    };
    for (ids, expected) in [
        (
            r#"[1,0,1000,"01",9007199254740993]"#,
            ["1", "0", "1000", "01", "9007199254740993"],
        ),
        (
            r#"[1e3,"01",1.0,-0.0,9007199254740993]"#,
            ["1000", "01", "1", "0", "9007199254740993"],
        ),
    ] {
        let ir: Value = serde_json::from_str(&render(ids).unwrap()).unwrap();
        let rows = ir["root"][0]["children"].as_array().unwrap();
        assert!(rows.iter().map(|row| &row["style"]["id"]).eq(expected));
    }
    for ids in ["[1,1.0]", r#"["0",-0.0]"#] {
        assert!(
            render(ids)
                .unwrap_err()
                .to_string()
                .contains("duplicate sibling key")
        );
    }
    for ids in ["[1.5]", "[1e-7]", "[9007199254740992.0]"] {
        assert!(render(ids).is_err(), "{ids}");
    }
}
