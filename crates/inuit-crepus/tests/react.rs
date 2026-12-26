use inuit_crepus::{ReactScreen, lower_for_inuit, lower_react, lower_tsx};
use serde_json::{Value, json};

fn screen(body: &str) -> String {
    format!("export default function A(p) {{ return {body}; }}")
}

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
        (
            include_str!("../../../examples/react/groups.jsx"),
            include_str!("../../../examples/react/groups.json"),
            include_str!("../../../examples/react/groups.crepus"),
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

#[test]
fn spreads_follow_react_ordering_in_every_direction() {
    for (body, data, template) in [
        // A later spread overrides an earlier spread.
        (
            r#"<div {...p.a} {...p.b}/>"#,
            json!({"a":{"id":"a","className":"x"},"b":{"id":"b"}}),
            r#"<div id="b" class="x"/>"#,
        ),
        // A named prop after a spread overrides the spread.
        (
            r#"<div {...p.a} id="b"/>"#,
            json!({"a":{"id":"a","className":"x"}}),
            r#"<div id="b" class="x"/>"#,
        ),
        // A spread after a named prop overrides the name.
        (
            r#"<div id="b" {...p.a}/>"#,
            json!({"a":{"id":"a","className":"x"}}),
            r#"<div id="a" class="x"/>"#,
        ),
        // A spread inside an object literal overrides what it follows.
        (
            r#"<div {...{...p.a, id:"b"}}/>"#,
            json!({"a":{"id":"a","className":"x"}}),
            r#"<div id="b" class="x"/>"#,
        ),
        // A style after a spread replaces the whole spread style.
        (
            "<span {...p.a} style={{color:'#163c36'}}/>",
            json!({"a":{"style":{"backgroundColor":"#fbf8f0"}}}),
            r#"<span class="text-[#163c36]"/>"#,
        ),
        // A spread after a style replaces the whole literal style.
        (
            "<span style={{color:'#163c36'}} {...p.a}/>",
            json!({"a":{"style":{"backgroundColor":"#fbf8f0"}}}),
            r#"<span class="bg-[#fbf8f0]"/>"#,
        ),
    ] {
        assert_eq!(
            lower_react(&screen(body), &data).unwrap(),
            lower_for_inuit(template).unwrap(),
            "{body}"
        );
    }
}

#[test]
fn a_spread_key_names_the_element_and_an_absent_value_adds_nothing() {
    // A key inside a spread names the element and never reaches the component.
    let source = "function Row({ name }) { return <span>{name}</span>; }
        export default function A(p) { return <Row {...p.row} />; }";
    let ir: Value = serde_json::from_str(
        &lower_react(source, &json!({"row":{"key":"row-1","name":"North"}})).unwrap(),
    )
    .unwrap();
    assert_eq!(ir["root"][0]["style"]["id"], "row-1");
    assert_eq!(ir["root"][0]["content"], "North");
    // A spread of null or false contributes nothing, as in React.
    for value in [serde_json::Value::Null, json!(false)] {
        assert_eq!(
            lower_react(
                &screen(r#"<span {...p.extra}>Same</span>"#),
                &json!({"extra":value})
            )
            .unwrap(),
            lower_for_inuit("<span>Same</span>").unwrap(),
            "{value}"
        );
    }
}

#[test]
fn explicit_fragments_render_their_children_like_the_shorthand() {
    for (body, template) in [
        (
            "<React.Fragment><span>A</span><span>B</span></React.Fragment>",
            "<span>A</span><span>B</span>",
        ),
        (
            "< React.Fragment ><span>A</span></ React.Fragment >",
            "<span>A</span>",
        ),
        (
            "<div><React.Fragment><b>x</b></React.Fragment></div>",
            "<div><b>x</b></div>",
        ),
        (
            "<span><React.Fragment>x</React.Fragment></span>",
            "<span>x</span>",
        ),
    ] {
        assert_eq!(
            lower_react(&screen(body), &json!({})).unwrap(),
            lower_for_inuit(template).unwrap(),
            "{body}"
        );
    }
    // An empty fragment renders nothing, as in React.
    let empty: Value =
        serde_json::from_str(&lower_react(&screen("<React.Fragment/>"), &json!({})).unwrap())
            .unwrap();
    assert_eq!(empty["root"], json!([]));
    // The typed reader erases annotations around the same forms.
    let jsx = screen(
        r#"<React.Fragment key="g"><span {...p.extra} className="text-sm">Note</span></React.Fragment>"#,
    );
    let tsx = r#"export default function A({ extra }: {extra: {className: string}}): JSX.Element { return <React.Fragment key="g"><span {...extra} className="text-sm">Note</span></React.Fragment>; }"#;
    let data = json!({"extra":{"className":"font-bold"}});
    assert_eq!(
        lower_tsx(tsx, &data).unwrap(),
        lower_react(&jsx, &data).unwrap()
    );
    assert_eq!(
        lower_tsx(tsx, &data).unwrap(),
        lower_for_inuit(r#"<span id="g" class="text-sm">Note</span>"#).unwrap()
    );
}

#[test]
fn a_fragment_children_prop_follows_the_child_convention() {
    for (body, data, template) in [
        (
            "<React.Fragment children={p.label}/>",
            json!({"label":"North"}),
            "<span>North</span>",
        ),
        (
            "<React.Fragment {...p.attrs}/>",
            json!({"attrs":{"children":"North"}}),
            "<span>North</span>",
        ),
        (
            "<React.Fragment children={p.count}/>",
            json!({"count":42}),
            "<span>42</span>",
        ),
        (
            "<React.Fragment children={p.count}/>",
            json!({"count":4.5}),
            "<span>4.5</span>",
        ),
        (
            "<React.Fragment children={p.label}>Nested</React.Fragment>",
            json!({"label":"North"}),
            "<span>Nested</span>",
        ),
        (
            "<React.Fragment children={p.label}>{p.shown && <span>Live</span>}</React.Fragment>",
            json!({"label":"North","shown":true}),
            "<span>Live</span>",
        ),
    ] {
        assert_eq!(
            lower_react(&screen(body), &data).unwrap(),
            lower_for_inuit(template).unwrap(),
            "{body}"
        );
    }
    // Booleans and null contribute nothing, as in React.
    for (body, data) in [
        ("<React.Fragment children={false}/>", json!({})),
        ("<React.Fragment children={null}/>", json!({})),
        (
            "<React.Fragment children={p.missing}/>",
            json!({"missing":null}),
        ),
        ("<React.Fragment {...p.maybe}/>", json!({"maybe":null})),
        (
            "<React.Fragment children={p.label}>{p.shown && <span>Live</span>}</React.Fragment>",
            json!({"label":"North","shown":false}),
        ),
    ] {
        let ir: Value = serde_json::from_str(&lower_react(&screen(body), &data).unwrap()).unwrap();
        assert_eq!(ir["root"], json!([]), "{body}");
    }
}

#[test]
fn a_keyed_fragment_names_each_row_host() {
    let body = r#"<div>{p.rows.map(r => <React.Fragment key={r.id}><span>{r.name}</span></React.Fragment>)}</div>"#;
    for (rows, first, second) in [
        (
            json!([{"id":"a","name":"North"},{"id":"b","name":"South"}]),
            ("a", "North"),
            ("b", "South"),
        ),
        (
            json!([{"id":"row-2","name":"East"}]),
            ("row-2", "East"),
            ("row-2", "East"),
        ),
    ] {
        let count = rows.as_array().unwrap().len();
        let ir: Value =
            serde_json::from_str(&lower_react(&screen(body), &json!({"rows":rows})).unwrap())
                .unwrap();
        let children = ir["root"][0]["children"].as_array().unwrap();
        assert_eq!(children.len(), count);
        for (child, (id, name)) in children
            .iter()
            .zip([first, second].into_iter().take(children.len()))
        {
            assert_eq!(child["style"]["id"], id);
            assert_eq!(child["content"], name);
        }
    }
}

#[test]
fn refused_spreads_and_fragments_keep_their_names_and_positions() {
    for (source, data, name, location) in [
        // A spread of a value with no object shape is refused by name.
        (
            "export default function A({ flag }) { return <div {...flag}/>; }",
            json!({"flag":true}),
            "spread of a non-object",
            "1:46",
        ),
        (
            "export default function A({ flag }) { return <div {...flag}/>; }",
            json!({"flag":5}),
            "spread of a non-object",
            "1:46",
        ),
        (
            "export default function A({ flag }) { return <div {...flag}/>; }",
            json!({"flag":"ab"}),
            "spread of a non-object",
            "1:46",
        ),
        (
            "export default function A({ flag }) { return <div {...flag}/>; }",
            json!({"flag":[1]}),
            "spread of a non-object",
            "1:46",
        ),
        (
            "export default function A() { return <div {...p.missing}/>; }",
            json!({}),
            "unbound path p.missing",
            "1:47",
        ),
        // A member tag is refused unless it names the React fragment.
        (
            "export default function A() { return <Foo.Bar/>; }",
            json!({}),
            "component Foo.Bar",
            "1:38",
        ),
        (
            "export default function A() { return <React.StrictMode><span/></React.StrictMode>; }",
            json!({}),
            "component React.StrictMode",
            "1:38",
        ),
        // The fragment closing tag must spell the opening tag.
        (
            "export default function A() { return <React.Fragment><span/></>; }",
            json!({}),
            "expected React.Fragment",
            "1:63",
        ),
        (
            "export default function A() { return <><span/></React.Fragment>; }",
            json!({}),
            "expected >",
            "1:49",
        ),
        // A key on a fragment names one host root, so several hosts are refused.
        (
            "export default function A({ rows }) { return <div>{rows.map(r => <React.Fragment key={r.id}><span/><span/></React.Fragment>)}</div>; }",
            json!({"rows":[{"id":"a"}]}),
            "single host root",
            "1:66",
        ),
        (
            "export default function A({ rows }) { return <div>{rows.map(r => <React.Fragment key={r.id}>text</React.Fragment>)}</div>; }",
            json!({"rows":[{"id":"a"}]}),
            "single host root",
            "1:66",
        ),
        (
            "export default function A({ rows }) { return <div>{rows.map(r => <React.Fragment><span/></React.Fragment>)}</div>; }",
            json!({"rows":[{"id":"a"}]}),
            "explicit key",
            "1:66",
        ),
    ] {
        let err = lower_react(source, &data).unwrap_err().to_string();
        assert!(err.contains(name) && err.contains(location), "{err}");
    }
}

#[test]
fn fragment_props_and_shadowing_are_refused_by_name_and_position() {
    for (source, data, name, location) in [
        // A fragment takes no props but children.
        (
            "export default function A({ label }) { return <React.Fragment className=\"x\"/>; }",
            json!({"label":"North"}),
            "React.Fragment prop className",
            "1:47",
        ),
        (
            "export default function A({ attrs }) { return <React.Fragment {...attrs}/>; }",
            json!({"attrs":{"className":"x"}}),
            "React.Fragment prop className",
            "1:47",
        ),
        // A children prop follows the child convention: an object is refused
        // where the expression stands and a spread falls back to the fragment.
        (
            "export default function A({ p }) { return <React.Fragment children={p.label}/>; }",
            json!({"p":{"label":{"a":1}}}),
            "non-scalar child p.label",
            "1:69",
        ),
        (
            "export default function A({ attrs }) { return <React.Fragment {...attrs}/>; }",
            json!({"attrs":{"children":{"a":1}}}),
            "non-scalar child children",
            "1:47",
        ),
        // A component or a variable named React shadows the explicit fragment.
        (
            "function React() { return <span/>; } export default function A() { return <React.Fragment><span>x</span></React.Fragment>; }",
            json!({}),
            "React.Fragment shadowed",
            "1:75",
        ),
        (
            "export default function A({ React }) { return <React.Fragment><span>x</span></React.Fragment>; }",
            json!({"React":{}}),
            "React.Fragment shadowed",
            "1:47",
        ),
        (
            "export default function A({ rows }) { return <div>{rows.map(React => <React.Fragment key={React.id}><span/></React.Fragment>)}</div>; }",
            json!({"rows":[{"id":"a"}]}),
            "React.Fragment shadowed",
            "1:70",
        ),
        // A destructured parameter is declared even when the prop is absent,
        // and the lexical error precedes props and children.
        (
            "export default function App({ React }) { return <React.Fragment><view/></React.Fragment>; }",
            json!({}),
            "React.Fragment shadowed",
            "1:49",
        ),
        (
            "export default function App({React}) { return <React.Fragment/>; }",
            json!({}),
            "React.Fragment shadowed",
            "1:47",
        ),
        (
            "function Inner({ React }) { return <React.Fragment><span>x</span></React.Fragment>; } export default function App() { return <Inner/>; }",
            json!({}),
            "React.Fragment shadowed",
            "1:36",
        ),
        (
            "function Inner({ React }) { return <React.Fragment><span>x</span></React.Fragment>; } export default function App(props) { return <Inner {...props}/>; }",
            json!({"React":{}}),
            "React.Fragment shadowed",
            "1:36",
        ),
        (
            "export default function App(React) { return <React.Fragment/>; }",
            json!({}),
            "React.Fragment shadowed",
            "1:45",
        ),
        (
            "export default function App({ React }) { return <React.Fragment><span>x</span></React.Fragment>; }",
            json!({"React":null}),
            "React.Fragment shadowed",
            "1:49",
        ),
        // Only the exact spelling React.Fragment is the fragment.
        (
            "export default function A() { return <React.fragment/>; }",
            json!({}),
            "component React.fragment",
            "1:38",
        ),
        (
            "export default function A() { return <props.children/>; }",
            json!({}),
            "component props.children",
            "1:38",
        ),
        (
            "export default function A() { return <Foo.Bar.Baz/>; }",
            json!({}),
            "component Foo.Bar",
            "1:38",
        ),
    ] {
        let err = lower_react(source, &data).unwrap_err().to_string();
        assert!(err.contains(name) && err.contains(location), "{err}");
    }
    // The shorthand writes no React name, so a component named React does not
    // affect it.
    assert_eq!(
        lower_react(
            "function React() { return <span/>; } export default function A() { return <><span>x</span></>; }",
            &json!({}),
        )
        .unwrap(),
        lower_for_inuit("<span>x</span>").unwrap()
    );
}
