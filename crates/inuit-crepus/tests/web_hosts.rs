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
