use inuit_crepus::{lower, lower_snapshot};
use serde_json::{Value, json};

fn texts(ir: &str) -> Vec<String> {
    fn collect(node: &Value, out: &mut Vec<String>) {
        if let Some(text) = node["content"].as_str() {
            out.push(text.to_owned());
        }
        for child in node["children"].as_array().into_iter().flatten() {
            collect(child, out);
        }
    }
    let tree: Value = serde_json::from_str(ir).unwrap();
    let mut out = Vec::new();
    for node in tree["root"].as_array().unwrap() {
        collect(node, &mut out);
    }
    out
}

#[test]
fn nested_loops_keep_declarations_in_their_own_arm_and_iteration() {
    let mut data: Value = serde_json::from_str(include_str!(
        "../../../examples/template-expressions/data.json"
    ))
    .unwrap();
    for all in [false, true] {
        data["showAll"] = json!(all);
        let markup = include_str!("../../../examples/template-expressions/jsx.crepus");
        let indent = include_str!("../../../examples/template-expressions/indent.crepus");
        assert_eq!(lower(markup, &data).unwrap(), lower(indent, &data).unwrap());
        let frame = lower_snapshot(markup, &data).unwrap();
        assert_eq!(frame, lower_snapshot(indent, &data).unwrap());
        let mut expected = vec!["EAST", "photos", "EAST", "WEST", "Outer"];
        if all {
            expected.insert(3, "WEST");
        }
        assert_eq!(texts(&frame), expected);
    }
}

#[test]
fn defaults_match_and_errors_follow_native() {
    let source = r#"$: default name = " Guest "
$: let title = name.trim.upper
match {title}
  "GUEST" =>
    span
      "{title}"
  _ =>
    span
      "{title.lower}"
"#;
    for (data, expected) in [(json!({}), "GUEST"), (json!({"name":" Ada "}), "ada")] {
        let actual = texts(&lower_snapshot(source, &data).unwrap());
        assert_eq!(actual, texts(&lower(source, &data).unwrap()));
        assert_eq!(actual, [expected]);
    }
    let unmatched = source.split("  _ =>").next().unwrap();
    let data = json!({"name":"Ada"});
    assert!(texts(&lower_snapshot(unmatched, &data).unwrap()).is_empty());
    let bad = "$: let title = name.upper()\n";
    assert_eq!(
        lower_snapshot(bad, &data).unwrap_err(),
        lower(bad, &data).unwrap_err()
    );
    for source in ["input bind={name}", "div @click=\"save\"", "button"] {
        assert!(lower_snapshot(source, &data).is_err());
    }
}
