use inuit_crepus::{
    OfflineSurface, lower, lower_for_inuit, lower_for_inuit_at, lower_snapshot, lower_snapshot_with_surfaces,
};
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
        let span = &actual["root"][0]["children"][1];
        let expected = &native["root"][0]["children"][1];
        assert_eq!(span["kind"], expected["kind"]);
        assert_eq!(span["axis"], expected["axis"]);
        assert_eq!(texts(&actual["root"][0]), ["plain <b>", "a < b"]);
    }
}

#[test]
fn unordered_lists_refuse_handlers() {
    let error = lower_for_inuit("ul @click=go\n  li").unwrap_err();
    assert!(error.to_string().contains("ul event click"));
}

#[test]
fn list_items_refuse_handlers() {
    let error = lower_for_inuit("ul\n  li @click=go").unwrap_err();
    assert!(error.to_string().contains("li event click"));
}

#[test]
fn unordered_lists_keep_native_rows_and_live_text() {
    for source in [
        "ul\n  li text-sm\n    \"{title}\"",
        "<ul><li class=\"text-sm\">{title}</li></ul>",
    ] {
        let actual: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        let list = &actual["root"][0];
        assert_eq!(list["kind"], "list");
        let row = &list["children"][0];
        assert_eq!(row["kind"], "listItem");
        assert_eq!(row["children"][0]["bind"], "title");
    }
}

#[test]
fn breakpoint_only_scroll_wrappers_are_refused() {
    for tag in ["div", "motion", "pre"] {
        for axis in ["x", "y"] {
            let source =
                format!("{tag} flex-row h-[40px] sm:overflow-{axis}-auto\n  span\n    \"Body\"");
            let Err(inuit_crepus::LowerError::Unsupported(reason)) = lower_for_inuit(&source)
            else {
                panic!("expected refusal for {source}");
            };
            assert!(reason.contains(tag) && reason.contains("overflow"));
            assert!(reason.contains("move scrolling to the base element"));
            assert!(
                reason.contains(&format!("`{tag} overflow-{axis}-auto`")),
                "{reason}"
            );
            assert!(
                reason.contains("changes behavior")
                    && reason.contains("clips both axes at every width")
            );
        }
    }
}

#[test]
fn scrolling_motion_keeps_the_content_axis_and_order() {
    for source in [
        "motion flex-row overflow-y-auto\n  span\n    \"First\"\n  span\n    \"Second\"\n  span\n    \"Third\"",
        "motion flex-row overflow-y-auto",
    ] {
        let native: Value = serde_json::from_str(&lower(source, &json!({})).unwrap()).unwrap();
        let actual: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        let (want, got) = (&native["root"][0], &actual["root"][0]);
        assert_eq!(want["kind"], "scroll");
        assert_eq!(got["kind"], want["kind"]);
        assert_eq!(got["axis"], want["axis"]);
        assert_eq!(got["children"].as_array().unwrap().len(), 1);
        let (inner, expected) = (&got["children"][0], &want["children"][0]);
        assert_eq!(inner["kind"], "stack");
        assert_ne!(want["axis"], expected["axis"]);
        assert_eq!(inner["axis"], expected["axis"]);
        assert_eq!(texts(inner), texts(expected));
    }
}

#[test]
fn a_top_level_slot_component_receives_its_props() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/props/slot.inui");
    let actual = lower_for_inuit_at(&path).unwrap();
    assert_eq!(actual, lower_for_inuit("span\n  \"{title}\"").unwrap());
}

#[test]
fn built_in_slots_refuse_attributes() {
    let error = lower_for_inuit("<slot caption={title} />").unwrap_err();
    assert!(error.to_string().contains("attributes on a slot"));
}

#[test]
fn static_containers_keep_the_native_children() {
    for source in [
        "motion flex-row gap-2\n  span\n    \"CPU\"",
        "pre\n  \"line one\"",
        "slot\n  div\n    \"Fallback\"",
    ] {
        let native: Value = serde_json::from_str(&lower(source, &json!({})).unwrap()).unwrap();
        let actual: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        let (want, got) = (&native["root"][0], &actual["root"][0]);
        assert_eq!(got["kind"], want["kind"]);
        assert_eq!(got["axis"], want["axis"]);
        assert_eq!(texts(got), texts(want));
    }
    assert!(lower_for_inuit("motion @click=go").is_err());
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

const CARD: OfflineSurface<'static> = OfflineSurface {
    src: "card.html",
    width: 2,
    height: 1,
    rgba: &[240, 30, 0, 255, 0, 40, 210, 128],
};

#[test]
fn offline_pixels_require_an_explicit_match_in_both_forms() {
    let data = json!({"card.html": "photo.png", "surface0": "file.svg"});
    for source in [
        include_str!("../../../examples/template-content/embed.crepus"),
        include_str!("../../../examples/template-content/island.crepus"),
    ] {
        assert!(lower_snapshot(source, &data).is_err());
        let err = lower_snapshot_with_surfaces(source, &data, &[]).unwrap_err();
        assert!(err.to_string().contains("card.html"));
        let (ir, context) = lower_snapshot_with_surfaces(source, &data, &[CARD]).unwrap();
        let ir: Value = serde_json::from_str(&ir).unwrap();
        let context: Value = serde_json::from_str(&context).unwrap();
        let image = &ir["root"][0];
        assert_eq!(ir["version"], 7);
        assert_eq!(image["kind"], "image");
        assert!(image.get("src").is_none());
        assert_eq!(context.as_object().unwrap().len(), 1);
        assert_eq!(
            context[image["srcBind"].as_str().unwrap()],
            json!({"width": 2, "height": 1, "rgba": CARD.rgba})
        );
    }
}

#[test]
fn only_selected_sources_need_pixels_and_repeated_sources_share_them() {
    let source = r#"if {open}
  embed missing.html adapter="webview"
for surface0 in {rows}
  embed card.html adapter="webview"
embed map.html adapter="webview"
"#;
    let mut data = json!({"open": false, "rows": [{}, {}]});
    let map = OfflineSurface {
        src: "map.html",
        width: 1,
        height: 1,
        rgba: &[4, 2, 1, 255],
    };
    let surfaces = [map, CARD];
    let (ir, context) = lower_snapshot_with_surfaces(source, &data, &surfaces).unwrap();
    let ir: Value = serde_json::from_str(&ir).unwrap();
    let context: Value = serde_json::from_str(&context).unwrap();
    let roots = ir["root"].as_array().unwrap();
    assert_eq!(roots.len(), 3);
    assert_eq!(roots[0]["srcBind"], roots[1]["srcBind"]);
    assert_eq!(context.as_object().unwrap().len(), 2);
    assert_eq!(
        context[roots[0]["srcBind"].as_str().unwrap()]["rgba"],
        json!(CARD.rgba)
    );
    assert_eq!(
        context[roots[2]["srcBind"].as_str().unwrap()]["rgba"],
        json!([4, 2, 1, 255])
    );
    data["open"] = json!(true);
    let err = lower_snapshot_with_surfaces(source, &data, &surfaces).unwrap_err();
    assert!(err.to_string().contains("missing.html"));
}

#[test]
fn a_snapshot_never_guesses_an_adapter_source_or_pixel_buffer() {
    for source in [
        "embed card.html",
        "embed card.html adapter=\"module\"",
        "embed ./card.html adapter=\"webview\"",
        "embed card.html adapter=\"webview\" title={name}",
        r#"<island src="card.html" adapter="unknown"/>"#,
        r#"<island src={name} adapter="webview"/>"#,
        r#"<island src="https://example.invalid/card.html" adapter="webview"/>"#,
        r#"<button><island src="card.html" adapter="webview"/></button>"#,
        r#"<spacer><island src="card.html" adapter="webview"/></spacer>"#,
        r#"<divider><island src="card.html" adapter="webview"/></divider>"#,
        r#"<span>{=body}</span>"#,
    ] {
        let data = json!({"name": "card.html"});
        assert!(
            lower_snapshot_with_surfaces(source, &data, &[CARD]).is_err(),
            "{source}"
        );
    }
    let source = include_str!("../../../examples/template-content/embed.crepus");
    for bad in [
        OfflineSurface {
            width: 0,
            rgba: &[],
            ..CARD
        },
        OfflineSurface {
            width: u32::MAX,
            height: u32::MAX,
            ..CARD
        },
        OfflineSurface {
            rgba: &[0; 7],
            ..CARD
        },
        OfflineSurface {
            rgba: &[0; 9],
            ..CARD
        },
    ] {
        assert!(lower_snapshot_with_surfaces(source, &json!({}), &[bad]).is_err());
    }
    assert!(lower_snapshot_with_surfaces(source, &json!({}), &[CARD, CARD]).is_err());
}
