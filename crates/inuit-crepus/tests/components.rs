use crepuscularity_core::{ast::Node, parser::parse_template};
use inuit_crepus::{LowerError, lower_for_inuit, lower_for_inuit_at};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn fixture(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/template-components")
        .join(file)
}

#[test]
fn crepus_keeps_component_tags_as_elements_and_includes_as_directives() {
    let expected = [
        ("title", "\"Wi-Fi\""),
        ("setting", "wifi"),
        ("locked", "busy"),
        ("target", "wifi.key"),
    ];
    for syntax in ["jsx", "indent"] {
        let parse = |file| {
            let source = std::fs::read_to_string(fixture(&format!("{syntax}/{file}"))).unwrap();
            parse_template(&source).unwrap()
        };
        let tag = parse("tag.inui");
        let [Node::Element(row)] = tag.as_slice() else {
            panic!("{tag:?}")
        };
        assert_eq!(row.tag, "SwitchRow");
        assert!(row.children.is_empty());
        assert_eq!(
            row.bindings
                .iter()
                .map(|b| (b.prop.as_str(), b.value.as_str()))
                .collect::<Vec<_>>(),
            expected
        );

        let directive = parse("include.inui");
        let [Node::Include(include)] = directive.as_slice() else {
            panic!("{directive:?}")
        };
        assert_eq!(include.path, "SwitchRow.crepus");
        assert!(include.slot.is_empty());
        assert_eq!(
            include
                .props
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn tags_and_includes_expand_to_the_inline_button_in_both_syntaxes() {
    let inline = lower_for_inuit(
        r#"button flex-row gap-2 disabled={busy} @click="toggle:{wifi.key}"
  span
    "Wi-Fi"
  span
    "{wifi.state}"
"#,
    )
    .unwrap();
    for syntax in ["jsx", "indent"] {
        for form in ["tag", "include"] {
            let path = fixture(&format!("{syntax}/{form}.inui"));
            assert_eq!(
                lower_for_inuit_at(&path).unwrap(),
                inline,
                "{}",
                path.display()
            );
        }
    }
    let ir: Value = serde_json::from_str(&inline).unwrap();
    let button = &ir["root"][0];
    assert_eq!(button["children"][0]["content"], "Wi-Fi");
    assert_eq!(button["children"][1]["bind"], "wifi.state");
    assert_eq!(button["disabled"], "busy");
    assert_eq!(button["onClick"], "toggle:{wifi.key}");
}

#[test]
fn conditional_row_actions_use_the_callers_paths_in_both_syntaxes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/links/rows.inui");
    let ir: Value = serde_json::from_str(&lower_for_inuit_at(&path).unwrap()).unwrap();
    let body = &ir["root"][0]["itemBody"];
    assert_eq!(body[0], body[1]);
    assert_eq!(body[0]["condition"], "row.ready");
    assert_eq!(body[2], body[0]["thenChildren"][0]);
    assert_eq!(body[0]["elseChildren"][0]["onClick"], "retry:{row.id}");
    assert_eq!(
        body[0]["thenChildren"][0]["parts"][0]["onClick"],
        "/read/{row.id}/{row.slug}"
    );
}

#[test]
fn a_field_name_or_a_handler_prefix_is_not_a_prop() {
    for (syntax, name) in [("jsx", "state"), ("indent", "toggle")] {
        let error = lower_for_inuit_at(&fixture(&format!("{syntax}/unknown.crepus"))).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("SwitchRow.crepus"), "{message}");
        assert!(
            message.contains(&format!("unknown prop `{name}`")),
            "{message}"
        );
    }
}

#[test]
fn named_sections_keep_defaults_overrides_and_caller_bindings() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/props/named.inui");
    let actual = lower_for_inuit_at(&file).unwrap();
    let expected = lower_for_inuit(r#"div gap-3
  span
    "Saved"
  span
    "{detail}"
div gap-2
  span
    "{caption}""#).unwrap();
    assert_eq!(actual, expected);

    let dir = std::env::temp_dir().join(format!("inuit-crlf-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let library = include_str!("props/library.crepus").lines().collect::<Vec<_>>().join("\r\n");
    std::fs::write(dir.join("library.crepus"), library).unwrap();
    std::fs::copy(&file, dir.join("named.inui")).unwrap();
    let windows = lower_for_inuit_at(&dir.join("named.inui"));
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(windows.unwrap(), expected);
}

#[test]
fn progress_accepts_literal_props_and_keeps_live_sizes() {
    let dir = std::env::temp_dir().join(format!("inuit-progress-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("Meter.crepus"), "progress value={value} max={limit} label={title}").unwrap();
    let file = dir.join("screen.inui");
    std::fs::write(&file, r#"include Meter.crepus value="3" limit="10" title="Transfer""#).unwrap();
    let actual = lower_for_inuit_at(&file);
    std::fs::write(dir.join("progress.crepus"), "span\n  \"{caption}\"").unwrap();
    std::fs::write(&file, r#"progress caption="Override""#).unwrap();
    let custom = lower_for_inuit_at(&file);
    std::fs::write(dir.join("picker.crepus"), "span\n  \"{caption}\"").unwrap();
    std::fs::write(&file, r#"picker caption="Override""#).unwrap();
    let picker = lower_for_inuit_at(&file);
    std::fs::write(dir.join("tabs.crepus"), "span\n  \"{caption}\"").unwrap();
    std::fs::write(&file, r#"tabs caption="Override""#).unwrap();
    let tabs = lower_for_inuit_at(&file);
    std::fs::write(dir.join("tabs.crepus"), "tabs bind=page\n  tab label=\"A\"").unwrap();
    std::fs::write(&file, "tabs").unwrap();
    let wrapped = lower_for_inuit_at(&file);
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(tabs.unwrap(), lower_for_inuit("span\n  \"Override\"").unwrap());
    assert_eq!(wrapped.unwrap(), lower_for_inuit("tabs bind=page\n  tab label=\"A\"").unwrap());
    assert_eq!(picker.unwrap(), lower_for_inuit("span\n  \"Override\"").unwrap());
    assert_eq!(custom.unwrap(), lower_for_inuit("span\n  \"Override\"").unwrap());
    assert_eq!(actual.unwrap(), lower_for_inuit(r#"progress value=3 max=10 label="Transfer""#).unwrap());

    let ir = lower_for_inuit("progress w-[{width}px] h-[{height}px]").unwrap();
    let tree: Value = serde_json::from_str(&ir).unwrap();
    let style = &tree["root"][0]["style"];
    assert_eq!(style["widthBind"], "width");
    assert_eq!(style["heightBind"], "height");
}

#[test]
fn progress_rejects_unsupported_live_expressions_before_drawing() {
    for source in ["progress value={amount * 2}", "progress max={limit - 1}", "progress label={a + b}"] {
        let error = lower_for_inuit(source).unwrap_err();
        assert!(error.to_string().contains("progress"), "{error}");
    }
}

#[test]
fn list_named_components_receive_forwarded_paths_and_literals() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/list-components/screen.inui");
    let actual = lower_for_inuit_at(&file).unwrap();
    let expected = lower_for_inuit(
        "span\n  \"{title}\"\nspan\n  \"{title}\"\nspan\n  \"Saved\"\nspan\n  \"Saved\"",
    )
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn list_named_components_keep_the_role_of_the_button_they_render() {
    let dir = std::env::temp_dir().join(format!("inuit-list-role-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let button = "button aria-invalid=true @click=\"save\"\n  span\n    \"Save\"";
    for tag in ["ul", "li"] {
        std::fs::write(dir.join(format!("{tag}.crepus")), button).unwrap();
    }
    let file = dir.join("screen.inui");
    std::fs::write(&file, format!("{button}\nul\nli")).unwrap();
    let result = lower_for_inuit_at(&file);
    std::fs::remove_dir_all(dir).unwrap();
    let tree: Value = serde_json::from_str(&result.unwrap()).unwrap();
    let buttons = tree["root"].as_array().unwrap();
    assert_eq!(buttons.len(), 3);
    for node in buttons {
        assert_eq!(node["kind"], "button");
        assert_eq!(node["invalid"], true);
        assert_eq!(node.get("role").unwrap_or(&node["kind"]), "button");
    }
}

#[test]
fn ignored_field_metadata_does_not_consume_a_component_prop() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/props");
    for file in ["tag.inui", "include.inui"] {
        let error = lower_for_inuit_at(&dir.join(file)).unwrap_err();
        assert!(error.to_string().contains("Badge.crepus: unknown prop `caption`"), "{error}");
    }
}

#[test]
fn forwarded_slots_keep_the_callers_loop_and_props() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/slots");
    let nested = lower_for_inuit_at(&dir.join("rows.inui")).unwrap();
    let tree: Value = serde_json::from_str(&nested).unwrap();
    let inner = tree["root"][0]["itemBody"][0]["itemName"].as_str().unwrap();
    assert_ne!(inner, "row");
    let inline = r#"for row in {rows}
  for INNER in {options}
    span
      "{INNER.label}"
    span
      "{row.title}"
    button @click="pick:{row.id}"
      span
        "{row.name}"
"#;
    assert_eq!(
        nested,
        lower_for_inuit(&inline.replace("INNER", inner)).unwrap()
    );
}

#[test]
fn nested_tags_and_includes_forward_literal_and_path_props_with_the_slot() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/slots");
    let inline = r#"for row in {rows}
  for INNER in {options}
    button @click="pick:{row.id}:{INNER.id}"
      span
        "Choose"
      span
        "{row.name}"
"#;
    for syntax in ["jsx", "indent"] {
        let path = dir.join(format!("nested-{syntax}.inui"));
        let nested: Value = serde_json::from_str(&lower_for_inuit_at(&path).unwrap()).unwrap();
        let body = nested["root"][0]["itemBody"].as_array().unwrap();
        assert_eq!(body.len(), 2);
        for choice in body {
            let inner = choice["itemName"].as_str().unwrap();
            assert_ne!(inner, "row");
            let control = lower_for_inuit(&inline.replace("INNER", inner)).unwrap();
            let expected: Value = serde_json::from_str(&control).unwrap();
            assert_eq!(choice, &expected["root"][0]["itemBody"][0], "{syntax}");
        }
    }
}

#[test]
fn colon_props_forward_the_callers_row_and_keep_accessibility_on_the_root() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/slots");
    let expected = lower_for_inuit_at(&dir.join("nested-indent.inui")).unwrap();
    let expected: Value = serde_json::from_str(&expected).unwrap();
    for syntax in ["indent", "jsx"] {
        let ir = lower_for_inuit_at(&dir.join(format!("bound-{syntax}.inui"))).unwrap();
        let tree: Value = serde_json::from_str(&ir).unwrap();
        let body = &tree["root"][0]["itemBody"];
        assert_eq!(body[0], expected["root"][0]["itemBody"][0]);
        assert_eq!(body[1]["bind"], "row.title");
        assert_eq!(body[1]["role"], "heading");
        assert_eq!(body[1]["style"]["ariaLabel"], "{row.name}");
    }
}

#[test]
fn slot_children_resolve_beside_the_caller_and_fallback_uses_the_callee() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/slots");
    let inline = r#"div
  span
    "{other.title}"
  span
    "{item.title}"
  span
    "{other.title}"
"#;
    assert_eq!(
        lower_for_inuit_at(&dir.join("card.inui")).unwrap(),
        lower_for_inuit(inline).unwrap()
    );
    let fallback = r#"for row in {options}
  span
    "{row.label}"
  span
    "{row.fallback}"
"#;
    for path in ["empty.inui", "forward-empty.inui"] {
        assert_eq!(
            lower_for_inuit_at(&dir.join(path)).unwrap(),
            lower_for_inuit(fallback).unwrap(),
            "{path}"
        );
    }
}

#[test]
fn components_without_a_slot_refuse_children() {
    for syntax in ["jsx", "indent"] {
        let error = lower_for_inuit_at(&fixture(&format!("{syntax}/slot.crepus"))).unwrap_err();
        assert!(
            matches!(&error, LowerError::Unsupported(what) if what.contains("slot")),
            "{error}"
        );
    }
}

#[test]
fn a_tag_and_an_include_share_the_cycle_check() {
    let message = lower_for_inuit_at(&fixture("First.crepus"))
        .unwrap_err()
        .to_string();
    for part in ["circle", "First.crepus", "Second.crepus"] {
        assert!(message.contains(part), "{message}");
    }
}
