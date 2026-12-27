use inuit_crepus::{lower_for_inuit, lower_html, lower_react, lower_svelte, lower_tsx};
use serde_json::{Value, json};

fn snapshots(body: &str, data: &Value) -> String {
    let jsx = format!("export default function Screen(p) {{ return {body}; }}");
    let tsx = jsx.replace("Screen(p)", "Screen(p: Props)");
    let ir = lower_react(&jsx, data).unwrap();
    assert_eq!(lower_tsx(&tsx, data).unwrap(), ir);
    ir
}

#[test]
fn adaptive_classes_keep_one_body_in_all_readers() {
    let html = r#"<div class="sm:flex-row dark:bg-black"><button class="md:p-4 light:bg-white">Save</button></div>"#;
    let ir = lower_for_inuit("div sm:flex-row dark:bg-black\n  button md:p-4 light:bg-white\n    \"Save\"\n").unwrap();
    assert_eq!(lower_for_inuit(html).unwrap(), ir);
    assert_eq!(lower_html(html).unwrap(), ir);
    assert_eq!(lower_svelte(html).unwrap(), ir);
    assert_eq!(snapshots(&html.replace("class=", "className="), &json!({})), ir);
    assert_eq!(ir.matches("Save").count(), 1);
}

#[test]
fn class_tokens_are_not_attributes_or_ids() {
    let classes = "w-20 hidden disabled required #other h-8";
    let html = format!(r#"<button class="{classes}">Go</button>"#);
    let native: Value = serde_json::from_str(&inuit_crepus::lower(&html, &json!({})).unwrap()).unwrap();
    let style = &native["root"][0]["style"];
    assert_eq!(style["hidden"], true);
    assert_eq!(style["classes"], json!(classes.split_whitespace().collect::<Vec<_>>()));
    let body = r#"<button className="h-1" {...p.button}>Go</button>"#;
    let props = json!({"button":{"className":classes}});
    for ir in [
        snapshots(body, &props),
        lower_html(&html).unwrap(),
        lower_svelte(&html).unwrap(),
        lower_for_inuit(&html).unwrap(),
        lower_for_inuit(&format!("button class=\"{classes}\"\n  \"Go\"\n")).unwrap(),
    ] {
        let tree: Value = serde_json::from_str(&ir).unwrap();
        assert_eq!(&tree["root"][0]["style"], style);
    }
}

#[test]
fn ordinary_field_attributes_match_crepus_in_all_readers() {
    let html = r#"<form><label for="count">Count</label><input id="count" name="count" type="number" min="1" max="9" step="2" value="3" placeholder="How many?" required aria-label="Count" aria-invalid="false"><hr><button disabled>Send</button></form>"#;
    let markup = html
        .replace("false\">", "false\"/>")
        .replace("<hr>", "<hr/>");
    let expected = lower_for_inuit(&markup).unwrap();
    assert_eq!(lower_html(html).unwrap(), expected);
    assert_eq!(lower_svelte(html).unwrap(), expected);
    assert_eq!(
        lower_svelte(&html.replace("min=\"1\"", "min={1}")).unwrap(),
        expected
    );
    let jsx = r#"<form><label htmlFor="count">Count</label><input id="count" name="count" type="number" min={1} max={9} step={2} value={p.count} placeholder="How many?" required aria-label="Count" aria-invalid={false}/><hr/><button disabled>Send</button></form>"#;
    assert_eq!(snapshots(jsx, &json!({"count":3})), expected);
    let changed = snapshots(jsx, &json!({"count":7}));
    assert_eq!(
        changed,
        lower_html(&html.replace("\"3\"", "\"7\"")).unwrap()
    );
    assert_ne!(changed, expected);
}

#[test]
fn inline_bounds_follow_spread_order_and_match_crepus() {
    let body = "<div style={{minWidth: 9, ...p.bounds, maxHeight: 37}}/>";
    let data = json!({"bounds":{"minWidth":0, "maxWidth":83.0, "minHeight":19, "maxHeight":99}});
    let expected =
        lower_for_inuit("div max-h-[37px] max-w-[83px] min-h-[19px] min-w-[0px]\n").unwrap();
    assert_eq!(snapshots(body, &data), expected);
}

#[test]
fn whole_style_values_do_not_depend_on_json_spelling() {
    let body = "<span style={p.style}>Title</span>";
    let expected = snapshots(
        body,
        &json!({"style":{
            "width":128, "height":44, "padding":0, "borderRadius":12, "fontSize":18, "fontWeight":550
        }}),
    );
    let props = json!({"style":{
        "width":128.0, "height":44.0, "padding":-0.0, "borderRadius":12.0, "fontSize":18.0, "fontWeight":550.0
    }});
    assert_eq!(snapshots(body, &props), expected);
    let source = format!("export default function Screen(p) {{ return {body}; }}");
    for style in [
        json!({"fontWeight":1001.0}),
        json!({"fontWeight":500.5}),
        json!({"width":-1.0}),
        json!({"width":12.5}),
        json!({"width":1e21}),
        json!({"minWidth":-1}),
        json!({"maxWidth":"50%"}),
        json!({"minHeight":1.5}),
        json!({"maxHeight":"auto"}),
    ] {
        assert!(lower_react(&source, &json!({"style":style})).is_err());
    }
}

#[test]
fn numeric_children_and_fields_use_the_same_display_text() {
    let body = r#"<div><span>{p.n}</span><input value={p.n} min={p.low} max={p.high} step={p.step}/></div>"#;
    for (n, expected) in [
        (json!(3.0), "3"),
        (json!(-0.0), "0"),
        (json!(1e-7), "1e-7"),
        (json!(-1.23456789e-6), "-0.00000123456789"),
        (json!(1000000000000000.25), "1000000000000000.2"),
        (json!(1.0000000000000001e18), "1000000000000000100"),
        (json!(1e20), "100000000000000000000"),
        (json!(1e21), "1e+21"),
        (json!(9007199254740993_u64), "9007199254740993"),
        (json!("03.00"), "03.00"),
    ] {
        let props = json!({"n":n, "low":-0.0, "high":120.0, "step":1e-6});
        let template = format!(
            r#"<div><span>{expected}</span><input value="{expected}" min="0" max="120" step="0.000001"/></div>"#
        );
        assert_eq!(snapshots(body, &props), lower_for_inuit(&template).unwrap());
    }
}

#[test]
fn numeric_literals_allow_exponents_but_not_expressions() {
    assert_eq!(
        snapshots(
            "<div><span>{-2.5e+1}</span><input step={1E-6}/></div>",
            &json!({})
        ),
        lower_for_inuit(r#"<div><span>-25</span><input step="0.000001"/></div>"#).unwrap()
    );
    for expr in ["1e", "1e999", "01", "3+2", "3 - 2", "1.toString()"] {
        let source = format!("export default function N() {{ return <span>{{{expr}}}</span>; }}");
        assert!(lower_react(&source, &json!({})).is_err(), "{expr}");
        assert!(lower_tsx(&source, &json!({})).is_err(), "{expr}");
    }
}

#[test]
fn semantic_containers_and_links_match_native_elements() {
    let markup = r#"<main><header><nav><a href="/news">News</a></nav></header><article><p>Read<br/>the <a href="/archive" aria-label="Past issues"><strong>archive</strong></a>.</p></article><aside>Notes</aside><footer>End</footer></main>"#;
    let expected = lower_for_inuit(markup).unwrap();
    assert_eq!(
        lower_html(&markup.replace("<br/>", "<br>")).unwrap(),
        expected
    );
    assert_eq!(lower_svelte(markup).unwrap(), expected);
    assert_eq!(snapshots(markup, &json!({})), expected);
}

#[test]
fn named_link_actions_follow_each_row_and_override_href() {
    let body = r#"<div>{p.rows.map(row => <p key={row.id}><a href="/fallback" onClick={row.action}><strong>Open</strong></a></p>)}</div>"#;
    let data = json!({"rows":[{"id":"a","action":"pick_a"},{"id":"b","action":"pick_b"}]});
    let ir: Value = serde_json::from_str(&snapshots(body, &data)).unwrap();
    for (index, action) in ["pick_a", "pick_b"].into_iter().enumerate() {
        assert_eq!(ir["root"][0]["children"][index]["parts"][0]["onClick"], action);
    }
    let link = r#"<a onClick="open">Open</a>"#;
    assert_eq!(snapshots(link, &json!({})), lower_for_inuit(link).unwrap());
}

#[test]
fn svelte_keeps_paths_while_html_booleans_use_presence() {
    for source in [
        r#"<input value={row.count} name={row.key} placeholder={row.hint} min={low} max={high} step={step} disabled={busy} required={needed} aria-label={label} aria-invalid={bad} />"#,
        r#"<label for={target}>Count</label>"#,
        r#"<p><a href={row.url} aria-label={row.title}>More</a></p>"#,
    ] {
        assert_eq!(
            lower_svelte(source).unwrap(),
            lower_for_inuit(source).unwrap()
        );
    }
    let ir = lower_html(r#"<input disabled="false" required="required">"#).unwrap();
    let tree: Value = serde_json::from_str(&ir).unwrap();
    assert_eq!(tree["root"][0]["disabled"], true);
    assert_eq!(tree["root"][0]["style"]["required"], true);
    assert_eq!(
        lower_svelte("<input disabled={false} />").unwrap(),
        snapshots("<input disabled={false} />", &json!({}))
    );
    assert_eq!(
        lower_html("<textarea>Notes</textarea>").unwrap(),
        lower_html("<textarea value='Notes'></textarea>").unwrap()
    );
}

#[test]
fn unsupported_behavior_is_not_silently_discarded() {
    for body in [
        "<input type='checkbox'/>",
        "<form action='/post'/>",
        "<div href='/x'/>",
        "<a href='/x' target='_blank'>X</a>",
        "<a href='{url}'>X</a>",
        "<textarea value='one'>two</textarea>",
        "<textarea><b>bold</b></textarea>",
        "<p><span aria-label='ignored'>A</span></p>",
        "<p><hr/></p>",
        "<input aria-hidden='true'/>",
        "<input required required/>",
        "<p><br id='x'/></p>",
    ] {
        assert!(lower_html(body).is_err(), "{body}");
        assert!(lower_svelte(body).is_err(), "{body}");
        let jsx = format!("export default function Screen() {{ return {body}; }}");
        assert!(lower_react(&jsx, &json!({})).is_err(), "{body}");
        assert!(lower_tsx(&jsx, &json!({})).is_err(), "{body}");
    }
    for body in [
        "<input bind:value={a} value={b} />",
        "<input type={kind} />",
        "<a href={run()}>X</a>",
    ] {
        assert!(lower_svelte(body).is_err(), "{body}");
    }
}
