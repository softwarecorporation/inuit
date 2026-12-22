use inuit_crepus::{lower, lower_for_inuit};
use serde_json::{Value, json};

fn texts(node: &Value) -> Vec<&str> {
    if let Some(text) = node["content"].as_str() {
        return vec![text];
    }
    node["children"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(texts)
        .collect()
}

#[test]
fn raw_literals_are_text_and_never_markup() {
    for source in [
        include_str!("../../../examples/template-content/indent.crepus"),
        include_str!("../../../examples/template-content/jsx.crepus"),
    ] {
        let native: Value = serde_json::from_str(&lower(source, &json!({})).unwrap()).unwrap();
        let actual: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        assert_eq!(texts(&actual["root"][0]), texts(&native["root"][0]));
        assert_eq!(texts(&actual["root"][0]), ["plain <b>", "a < b"]);
    }
}

#[test]
fn names_the_missing_host_surface_or_native_refusal() {
    for source in [
        include_str!("../../../examples/template-content/embed.crepus"),
        include_str!("../../../examples/template-content/island.crepus"),
    ] {
        let native: Value = serde_json::from_str(&lower(source, &json!({})).unwrap()).unwrap();
        assert_eq!(
            native["root"][0],
            json!({"kind":"webView", "src":"card.html"})
        );
        let error = lower_for_inuit(source).unwrap_err().to_string();
        assert!(
            error.contains("webview") && error.contains("card.html"),
            "{error}"
        );
    }
    for source in [
        include_str!("../../../examples/template-content/html-indent.crepus"),
        include_str!("../../../examples/template-content/html-jsx.crepus"),
        "<span>{=body}</span>",
    ] {
        assert!(
            lower(source, &json!({}))
                .unwrap_err()
                .to_string()
                .contains("raw HTML")
        );
        assert!(
            lower_for_inuit(source)
                .unwrap_err()
                .to_string()
                .contains("raw HTML")
        );
    }
    for source in ["embed card", "<island src=\"card\" />"] {
        assert!(
            lower(source, &json!({}))
                .unwrap_err()
                .to_string()
                .contains("embedded islands")
        );
        assert!(
            lower_for_inuit(source)
                .unwrap_err()
                .to_string()
                .contains("embedded island")
        );
    }
}
