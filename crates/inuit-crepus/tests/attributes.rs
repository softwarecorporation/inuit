use inuit_crepus::{lower, lower_for_inuit};
use serde_json::{Value, json};

fn root(source: &str) -> Value {
    let mut ir: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
    ir["root"][0].take()
}

#[test]
fn container_disabled_state_stays_on_the_box() {
    for source in [
        "div disabled={row.locked} label=\"Box\" disabled:bg-[#123456]\n  button label=\"Open\"",
        r#"<div disabled={row.locked} label="Box" class="disabled:bg-[#123456]"><button label="Open"/></div>"#,
    ] {
        let node = root(source);
        assert_eq!(node["disabled"], "row.locked");
        assert_eq!(node["disabledStyle"]["backgroundColor"], "#123456");
        assert!(node.get("label").is_none());
        assert_eq!(node["children"][0]["label"], "Open");
        assert!(node["children"][0].get("disabled").is_none());
    }
    assert_eq!(root("vstack disabled")["disabled"], true);
    assert_eq!(root("<section disabled={false}/>")["disabled"], false);
    let plain = root("div disabled:bg-red-500");
    assert!(plain.get("disabled").is_none() && plain.get("disabledStyle").is_none());
}

#[test]
fn image_href_uses_the_existing_source_fields() {
    for tag in ["img", "image"] {
        for name in ["path:v1:M 0 0 L 12 0 L 0 12 Z", "assets/my icon.png", "{row.icon}"] {
            let expected = root(&format!("{tag} object-cover src=\"{name}\""));
            for source in [
                format!("<{tag} href=\"{name}\" class=\"object-cover\" />"),
                format!("{tag} object-cover href=\"{name}\""),
                format!("{tag} href=\"{name}\" object-cover"),
            ] {
                assert_eq!(root(&source), expected, "{source}");
            }
        }
        for path in ["photo", "row.icon", "row.replacement"] {
            for source in [
                format!("<{tag} href={{{path}}} />"),
                format!("{tag} href={{{path}}}"),
                format!("<{tag} :href={{{path}}} />"),
                format!("{tag} :href={{{path}}}"),
            ] {
                let image = root(&source);
                assert_eq!(image["srcBind"], path, "{source}");
                assert!(image.get("src").is_none());
            }
        }
    }
    assert_eq!(root(r#"image href="photo.png""#)["src"], "photo.png");
    for source in [
        r#"<img href="other" src="first" />"#,
        r#"img src={first} href="other""#,
        r#"image :src="{first}" href={photo}"#,
        r#"image src={first} :href={photo}"#,
        r#"<image :href={first} src={photo} />"#,
        r#"image href={photo} src="first""#,
    ] {
        assert!(lower_for_inuit(source).is_err(), "{source}");
    }
}

#[test]
fn attributes_keep_native_names_and_locations() {
    for (source, keys) in [
        (r#"<img src="photo.png" alt="A tree"/>"#, &["/alt"][..]),
        (
            r#"<label for="age" aria-label="Age">Age</label>"#,
            &["/style/htmlFor", "/style/ariaLabel"],
        ),
        (
            r#"<input name="age" type="number" required min="0" max="42" step="2" value="12"/>"#,
            &[
                "/style/formName",
                "/style/inputType",
                "/style/required",
                "/style/formMin",
                "/style/formMax",
                "/style/formStep",
                "/style/formValue",
            ],
        ),
    ] {
        let native: Value = serde_json::from_str(&lower(source, &json!({})).unwrap()).unwrap();
        let actual = root(source);
        for key in keys {
            let expected = native["root"][0].pointer(key).unwrap();
            assert_eq!(actual.pointer(key), Some(expected), "{key}: {actual}");
        }
    }
}

#[test]
fn every_binding_survives_and_absence_adds_nothing() {
    for (tag, name, pointer) in [
        ("img", "alt", "/alt"),
        ("div", "ariaLabel", "/style/ariaLabel"),
        ("button", "role", "/role"),
        ("input", "required", "/style/required"),
        ("input", "invalid", "/invalid"),
        ("input", "name", "/style/formName"),
        ("input", "type", "/style/inputType"),
        ("input", "formMin", "/style/formMin"),
        ("input", "formMax", "/style/formMax"),
        ("input", "formStep", "/style/formStep"),
        ("input", "formValue", "/style/formValue"),
        ("label", "for", "/style/htmlFor"),
    ] {
        let plain = root(&format!("{tag}\n"));
        assert_eq!(plain.pointer(pointer), None, "{plain}");
        for source in [
            format!("{tag} {name}=\"{{row.field}}\"\n"),
            format!("<{tag} {name}={{row.field}} />"),
        ] {
            let actual = root(&source);
            assert_eq!(
                actual.pointer(pointer),
                Some(&json!("{row.field}")),
                "{source}: {actual}"
            );
        }
    }
    let field = root("input required invalid={false} role=\"spinbutton\"\n");
    assert_eq!(field["style"]["required"], true);
    assert_eq!(field["invalid"], false);
    assert_eq!(field["role"], "spinbutton");
}

#[test]
fn every_control_and_component_keeps_its_role_and_label() {
    for tag in ["checkbox", "switch", "slider", "select", "divider"] {
        let node = root(&format!(
            r#"<{tag} role="group" aria-label={{row.title}} name="x" type="text"/>"#
        ));
        assert_eq!(node["role"], "group", "{node}");
        assert_eq!(node["style"]["ariaLabel"], "{row.title}");
        assert!(node.pointer("/style/formName").is_none());
        assert!(node.pointer("/style/inputType").is_none());
    }
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/template-components/jsx/accessible.inui");
    let ir: Value =
        serde_json::from_str(&inuit_crepus::lower_for_inuit_at(&file).unwrap()).unwrap();
    assert_eq!(ir["root"][0]["role"], "switch");
    assert_eq!(ir["root"][0]["style"]["ariaLabel"], "Network");
}
