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
        (
            include_str!("../../../examples/react/spread.jsx"),
            include_str!("../../../examples/react/spread.json"),
            include_str!("../../../examples/react/spread.crepus"),
        ),
    ] {
        let ir = lower_react(jsx, &serde_json::from_str(data).unwrap()).unwrap();
        assert_eq!(ir, lower_for_inuit(template).unwrap());
    }
}

#[test]
fn spread_objects_take_quoted_keys_and_shorthand() {
    for (jsx, template) in [
        (
            r#"export default function A() { return <button {...{ "aria-label": "Go" }}/>; }"#,
            "button aria-label=\"Go\"",
        ),
        (
            "export default function A({ id }) { return <main {...{ id }}/>; }",
            "main #m",
        ),
        // A duplicate literal key takes the later value, as in JavaScript.
        (
            r#"export default function A() { return <main {...{ id: "a", id: "m" }}/>; }"#,
            "main #m",
        ),
    ] {
        let ir = lower_react(jsx, &json!({ "id": "m" })).unwrap();
        assert_eq!(ir, lower_for_inuit(template).unwrap(), "{jsx}");
    }
    // The shorthand names a path, so a misspelled key is refused with its
    // position, in both the JSX and the TSX mode.
    for lower in [lower_react, lower_tsx] {
        let err = lower(
            "export default function A() { return <main {...{ name }}/>; }",
            &json!({ "id": "m" }),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("unbound path name") && err.contains("1:50"), "{err}");
    }
}

#[test]
fn fragments_flatten_in_order_and_in_slots() {
    let jsx = "function Card({ children }) { return <main className=\"card\">{children}</main>; }\n\
        export default function A({ shown }) {\n\
        \x20 return <Card>\n\
        \x20   <>\n\
        \x20     <span>One</span>\n\
        \x20     {shown && <span>Opt</span>}\n\
        \x20     <>\n\
        \x20       <span>Three</span>\n\
        \x20     </>\n\
        \x20   </>\n\
        \x20 </Card>;\n}";
    let ir = lower_react(jsx, &json!({"shown": true})).unwrap();
    assert_eq!(
        ir,
        lower_for_inuit(
            "main card\n  span\n    \"One\"\n  span\n    \"Opt\"\n  span\n    \"Three\""
        )
        .unwrap()
    );
}

#[test]
fn children_props_fall_back_and_lose_to_nested_jsx() {
    for (jsx, template) in [
        (
            "function Card({ children }) { return <main className=\"card\">{children}</main>; }\n\
             export default function A() { return <Card {...{ children: \"Hi\" }}/>; }",
            "main card\n  \"Hi\"",
        ),
        (
            "export default function A() { return <main {...{ children: \"Hi\" }}/>; }",
            "main\n  \"Hi\"",
        ),
        (
            "function Card({ children }) { return <main className=\"card\">{children}</main>; }\n\
             export default function A() { return <Card {...{ children: \"No\" }}>Yes</Card>; }",
            "main card\n  \"Yes\"",
        ),
        (
            "export default function A() { return <main {...{ children: \"No\" }}><span/></main>; }",
            "main\n  span",
        ),
        (
            "export default function A({ hidden }) { return <main {...{ children: \"No\" }}>{hidden && <span/>}</main>; }",
            "main",
        ),
    ] {
        let ir = lower_react(jsx, &json!({"hidden": false})).unwrap();
        assert_eq!(ir, lower_for_inuit(template).unwrap(), "{jsx}");
    }
    let err = lower_react(
        "export default function A({ o }) { return <main {...{ children: o }}/>; }",
        &json!({"o": {"deep": 1}}),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("non-scalar child children"), "{err}");
}

#[test]
fn a_children_prop_follows_one_scalar_convention_in_all_three_paths() {
    // The JSX mode passes a whole props object; the TSX mode erases typed
    // fields. Both modes read the same bodies, so every row proves the
    // convention in both readers.
    for (jsx, head, entry, card) in [
        (
            true,
            "",
            "export default function A(p) { return {body}; }",
            "function Card({ children }) { return <main className=\"card\">{children}</main>; }",
        ),
        (
            false,
            "type Props = { tags: string[]; o: object; flag: boolean; count: number;\n  label: string; empty: string; hidden: boolean; };\n",
            "export default function A(p: Props): JSX.Element { return {body}; }",
            "function Card({ children }: { children?: string }) { return <main className=\"card\">{children}</main>; }",
        ),
    ] {
        let lower = |source: &str, data: &Value| {
            if jsx {
                lower_react(source, data)
            } else {
                lower_tsx(source, data)
            }
        };
        let screen = |card: &str, body: &str| {
            let mut source = String::from(head);
            if !card.is_empty() {
                source.push_str(card);
                source.push('\n');
            }
            source.push_str(&entry.replace("{body}", body));
            source
        };
        // Arrays and objects are refused where the prop stands, as a binding
        // child is refused at its path. A spread names the prop itself, and
        // an empty array is still an array.
        for (body, data, why) in [
            (r#"<main children={p.tags}/>"#, json!({"tags": ["a", "b"]}), "non-scalar child p.tags"),
            (r#"<main {...{ children: p.tags }}/>"#, json!({"tags": ["a", "b"]}), "non-scalar child children"),
            (r#"<main children={p.o}/>"#, json!({"o": {"deep": 1}}), "non-scalar child p.o"),
            (r#"<main children={p.nothing}/>"#, json!({"nothing": []}), "non-scalar child p.nothing"),
            ("<React.Fragment children={p.tags}/>", json!({"tags": ["a", "b"]}), "non-scalar child p.tags"),
            ("<React.Fragment {...p.attrs}/>", json!({"attrs": {"children": ["a"]}}), "non-scalar child children"),
            ("<React.Fragment children={p.o}/>", json!({"o": {"deep": 1}}), "non-scalar child p.o"),
            ("<Card children={p.tags}/>", json!({"tags": ["a", "b"]}), "non-scalar child children"),
            ("<Card children={p.o}/>", json!({"o": {"deep": 1}}), "non-scalar child children"),
            // A later spread that overwrites a direct attribute is blamed at
            // the tag; one that supplies no children leaves the direct site,
            // and a later direct attribute wins over an earlier spread. A
            // direct attribute whose value has no name, an object literal,
            // is also blamed at the tag.
            ("<main children={p.good} {...p.bad}/>", json!({"good": "keep", "bad": {"children": ["a"]}}), "non-scalar child children"),
            ("<main children={p.good} {...p.other}/>", json!({"good": ["a"], "other": {"n": 1}}), "non-scalar child p.good"),
            ("<main {...p.bad} children={p.good}/>", json!({"bad": {"children": ["a"]}, "good": ["x"]}), "non-scalar child p.good"),
            ("<main children={{deep: 1}}/>", json!({}), "non-scalar child children"),
            ("<React.Fragment children={p.good} {...p.bad}/>", json!({"good": "keep", "bad": {"children": ["a"]}}), "non-scalar child children"),
            ("<React.Fragment children={p.good} {...p.other}/>", json!({"good": ["a"], "other": {}}), "non-scalar child p.good"),
            ("<React.Fragment children={{deep: 1}}/>", json!({}), "non-scalar child children"),
            ("<Card children={{deep: 1}}/>", json!({}), "non-scalar child children"),
        ] {
            let card = if body.contains("Card") { card } else { "" };
            let err = lower(&screen(card, body), &data).unwrap_err().to_string();
            assert!(err.contains(why), "{body}: {err}");
        }
        // Scalars render alike: numbers and strings as text, a boolean or
        // null as nothing, an empty string as empty text.
        for (body, data, template) in [
            (r#"<main children={p.count}/>"#, json!({"count": 42}), "main\n  \"42\""),
            (r#"<main children={p.count}/>"#, json!({"count": 4.5}), "main\n  \"4.5\""),
            (r#"<main children={p.empty}/>"#, json!({"empty": ""}), "main\n  \"\""),
            (r#"<main children={p.flag}/>"#, json!({"flag": true}), "main"),
            (r#"<main children={p.flag}/>"#, json!({"flag": false}), "main"),
            (r#"<main children={p.missing}/>"#, json!({"missing": null}), "main"),
        ] {
            let ir = lower(&screen("", body), &data).unwrap();
            assert_eq!(ir, lower_for_inuit(template).unwrap(), "{body}");
        }
        for (body, data, template) in [
            ("<Card children={p.count}/>", json!({"count": 42}), "main card\n  \"42\""),
            ("<Card children={p.empty}/>", json!({"empty": ""}), "main card\n  \"\""),
            ("<Card children={p.flag}/>", json!({"flag": true}), "main card"),
            ("<Card children={p.flag}/>", json!({"flag": false}), "main card"),
            ("<Card children={p.missing}/>", json!({"missing": null}), "main card"),
        ] {
            let ir = lower(&screen(card, body), &data).unwrap();
            assert_eq!(ir, lower_for_inuit(template).unwrap(), "{body}");
        }
        // A fragment's scalars render where the fragment stands, and its
        // booleans and null render nothing.
        for (body, data, template) in [
            ("<React.Fragment children={p.count}/>", json!({"count": 42}), "<span>42</span>"),
            ("<React.Fragment children={p.count}/>", json!({"count": 4.5}), "<span>4.5</span>"),
            ("<React.Fragment children={p.empty}/>", json!({"empty": ""}), "<span></span>"),
        ] {
            let ir = lower(&screen("", body), &data).unwrap();
            assert_eq!(ir, lower_for_inuit(template).unwrap(), "{body}");
        }
        for (body, data) in [
            ("<React.Fragment children={p.flag}/>", json!({"flag": true})),
            ("<React.Fragment children={p.flag}/>", json!({"flag": false})),
            ("<React.Fragment children={p.missing}/>", json!({"missing": null})),
        ] {
            let ir: Value = serde_json::from_str(&lower(&screen("", body), &data).unwrap()).unwrap();
            assert_eq!(ir["root"], json!([]), "{body}");
        }
        // Nested JSX replaces the prop even when the condition hides it,
        // before the prop's value is inspected.
        for (body, data, needs_card, template) in [
            (r#"<main children={p.label}>Yes</main>"#, json!({"label": "No"}), "", "main\n  \"Yes\""),
            (r#"<main children={p.label}><span/></main>"#, json!({"label": "No"}), "", "main\n  span"),
            (r#"<main children={p.tags}>{p.hidden && <span/>}</main>"#, json!({"tags": ["a"], "hidden": false}), "", "main"),
            ("<Card children={p.label}>Yes</Card>", json!({"label": "No"}), "CARD", "main card\n  \"Yes\""),
            ("<Card children={p.label}>{p.hidden && <span/>}</Card>", json!({"label": "No", "hidden": false}), "CARD", "main card"),
            ("<Card children={p.tags}>{p.hidden && <span/>}</Card>", json!({"tags": ["a"], "hidden": false}), "CARD", "main card"),
            ("<React.Fragment children={p.label}>Yes</React.Fragment>", json!({"label": "No"}), "", "<span>Yes</span>"),
        ] {
            let card = if needs_card == "CARD" { card } else { "" };
            let ir = lower(&screen(card, body), &data).unwrap();
            assert_eq!(ir, lower_for_inuit(template).unwrap(), "{body}");
        }
        let body = "<React.Fragment children={p.tags}>{p.hidden && <span/>}</React.Fragment>";
        let data = json!({"tags": ["a"], "hidden": false});
        let ir: Value = serde_json::from_str(&lower(&screen("", body), &data).unwrap()).unwrap();
        assert_eq!(ir["root"], json!([]), "{body}");
    }
}

#[test]
fn malformed_shorthands_and_quoted_keys_refuse_or_keep_whitespace() {
    // Both readers share one expression grammar, so every refusal lands at
    // the same column in both.
    for lower in [lower_react, lower_tsx] {
        let screen = |body: &str| format!("export default function A(p) {{ return {body}; }}");
        // A shorthand stops at its identifier: a spaced name and a quoted
        // key without a value are refused, not split or guessed.
        for (body, at, why) in [
            (r#"<main {...{ spaced key }}/>"#, "1:58", "expected })"),
            (r#"<main {...{ "aria label" }}/>"#, "1:64", "expected :"),
        ] {
            let err = lower(&screen(body), &json!({})).unwrap_err().to_string();
            assert!(err.contains(at) && err.contains(why), "{body}: {err}");
        }
        // A quoted key keeps its whitespace as one name, refused by the host
        // as that whole name.
        let err = lower(
            &screen(r#"<main {...{ "aria label": "Go", id: "m" }}/>"#),
            &json!({}),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("1:39") && err.contains("main prop aria label"), "{err}");
        // An unterminated quote, an escape and a newline are refused where
        // they stand.
        for (body, at, why) in [
            (r#"<main {...{ "aria-label: "Go" }}/>"#, "1:65", "expected :"),
            (r#"<main {...{ "a\tb": 1 }}/>"#, "1:51", "plain string without escapes"),
            ("<main {...{ \"a\nb\": 1 }}/>", "1:51", "plain string without escapes"),
        ] {
            let err = lower(&screen(body), &json!({})).unwrap_err().to_string();
            assert!(err.contains(at) && err.contains(why), "{body}: {err}");
        }
    }
    // A whitespace quoted key forwards intact to a component that ignores it.
    let card = "function Card({ children }) { return <main>{children}</main>; }";
    let body = r#"<Card {...{ "note text": "Hi" }}>Yes</Card>"#;
    let source = format!("{card}\nexport default function A() {{ return {body}; }}");
    let ir = lower_react(&source, &json!({})).unwrap();
    assert_eq!(ir, lower_for_inuit("main\n  \"Yes\"").unwrap());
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
