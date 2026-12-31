use inuit_crepus::{LowerError, lower, lower_for_frame_at, lower_snapshot};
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
fn declaration_stacks_keep_the_native_expression_shape() {
    let data = json!({"name":"Ada"});
    for source in [
        "$: let title = name.upper\nstack flex-row\n  span\n    {title}\n",
        r#"<let name="title" value={name.upper}/><stack class="flex-row"><span>{title}</span></stack>"#,
    ] {
        let native: Value = serde_json::from_str(&lower(source, &data).unwrap()).unwrap();
        let frame: Value = serde_json::from_str(&lower_snapshot(source, &data).unwrap()).unwrap();
        let (mut want, mut got) = (&native["root"][0], &frame["root"][0]);
        assert_eq!(want["axis"], "row");
        while want["kind"] == "stack" {
            assert_eq!(got["kind"], "stack");
            assert_eq!(got["axis"], want["axis"]);
            assert_eq!(got["children"].as_array().unwrap().len(), 1);
            want = &want["children"][0];
            got = &got["children"][0];
        }
        assert_eq!(want["kind"], "text");
        assert_eq!(got["kind"], "text");
        assert_eq!(want["content"], "ADA");
        assert_eq!(got["content"], want["content"]);
    }
}

#[test]
fn nested_raw_text_stays_inline_in_snapshots_and_declaration_files() {
    let data = json!({"title":"Ada"});
    let path = std::env::temp_dir().join(format!("inuit-inline-{}.crepus", std::process::id()));
    std::fs::write(&path, "$: let name = title\np\n  span font-bold\n    {name}\n").unwrap();
    let file = lower_for_frame_at(&path, &data);
    std::fs::remove_file(path).unwrap();
    for result in [
        lower_snapshot("p\n  span font-bold\n    {title}\n", &data),
        lower_snapshot(r#"<p><span class="font-bold">{title}</span></p>"#, &data),
        file,
    ] {
        let ir: Value = serde_json::from_str(&result.unwrap()).unwrap();
        assert_eq!(ir["root"].as_array().unwrap().len(), 1);
        let paragraph = &ir["root"][0];
        assert_eq!(paragraph["kind"], "text");
        assert_eq!(paragraph["parts"], json!([
            {"kind":"literal","value":"Ada","style":{"fontWeight":700}}
        ]));
    }
}

#[test]
fn included_expressions_and_slots_follow_the_enclosing_text_or_block() {
    let dir = std::env::temp_dir().join(format!("inuit-inline-slot-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("main.crepus");
    std::fs::write(dir.join("label.crepus"), "span font-bold\n  {title}\nslot\n").unwrap();
    std::fs::write(&path, r#"$: let title = name.upper
p
  include label.crepus title="From "
    span
      {title}
div
  include label.crepus title="To "
    span
      {title}
"#).unwrap();
    let frame = lower_for_frame_at(&path, &json!({"name":"Ada"}));
    std::fs::remove_dir_all(dir).unwrap();
    let ir: Value = serde_json::from_str(&frame.unwrap()).unwrap();
    let root = &ir["root"];
    assert_eq!(root[0]["parts"], json!([
        {"kind":"literal","value":"From ","style":{"fontWeight":700}},
        {"kind":"literal","value":"ADA","style":{}}
    ]));
    for (index, label) in ["To ", "ADA"].iter().enumerate() {
        let block = &root[1]["children"][index];
        assert_eq!(block["kind"], "stack");
        assert_eq!(block["children"][0]["content"], *label);
    }
}

#[test]
fn declaration_frames_refuse_included_controls_and_included_declarations() {
    let dir = std::env::temp_dir().join(format!("inuit-includes-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("main.crepus");
    let data = json!({"name":"a", "rows":[]});
    std::fs::write(dir.join("editor.crepus"), "input #editor bind=name\n").unwrap();
    std::fs::write(dir.join("label.crepus"), "$: let title = \"inside\"\nspan \"{title}\"\n").unwrap();
    std::fs::write(&path, "$: let shown = name.upper\nspan \"{shown}\"\ninclude editor.crepus\n").unwrap();
    let editor = lower_for_frame_at(&path, &data);
    std::fs::write(dir.join("panel.crepus"), "if {hidden}\n  include editor.crepus\n").unwrap();
    std::fs::write(&path, "$: let shown = name.upper\ninclude panel.crepus\n").unwrap();
    let nested = lower_for_frame_at(&path, &data);
    for (indent, jsx, reason) in [
        ("input", "<input/>", "input"),
        (
            "$: let title = name",
            "<let name=\"title\" value={name}/>",
            "declaration",
        ),
        ("div @click=\"save\"", "<div @click=\"save\"/>", "div"),
        ("div bind:title={name}", "<div bind:title={name}/>", "div"),
        (
            "div class:bold={active}",
            "<div class:bold={active}/>",
            "div",
        ),
        (
            "div animate:opacity={200 linear}",
            "<div animate:opacity=\"200 linear\"/>",
            "div",
        ),
        ("slot\n  input", "<slot><input/></slot>", "input"),
        (
            "for row in {rows}\n  input",
            "<for let=\"row\" in={rows}><input/></for>",
            "input",
        ),
        (
            "match {name}\n  \"other\" =>\n    input\n  _ =>\n    span \"ok\"",
            r#"<match on={name}><case pattern="other"><input/></case><case><span>ok</span></case></match>"#,
            "input",
        ),
    ] {
        let fallback = indent.starts_with("slot");
        let props = match indent.split_whitespace().next() {
            Some("for") => " rows={rows}",
            Some("match") => " name={name}",
            _ => "",
        };
        let children = if fallback {
            "\n  span \"provided\""
        } else {
            ""
        };
        let slot = if fallback {
            "<span>provided</span>"
        } else {
            ""
        };
        for (body, root) in [
            (
                indent,
                format!("$: let shown = name.upper\ninclude panel.crepus{props}{children}\n"),
            ),
            (
                jsx,
                format!(
                    r#"<let name="shown" value={{name.upper}}/><include src="panel.crepus"{props}>{slot}</include>"#
                ),
            ),
        ] {
            std::fs::write(dir.join("panel.crepus"), body).unwrap();
            std::fs::write(&path, root).unwrap();
            let error = lower_for_frame_at(&path, &data).unwrap_err();
            assert!(
                matches!(&error, LowerError::Unsupported(message)
                if message.contains("panel.crepus") && message.contains(reason)),
                "{body}: {error}"
            );
        }
    }
    // The live path must still reject declarations too.
    std::fs::write(&path, "include label.crepus\n").unwrap();
    let label = lower_for_frame_at(&path, &data);
    std::fs::remove_dir_all(dir).unwrap();
    assert!(matches!(editor, Err(LowerError::Unsupported(reason)) if reason.contains("include")));
    assert!(matches!(nested, Err(LowerError::Unsupported(reason)) if reason.contains("input")));
    assert!(matches!(label, Err(LowerError::Unsupported(reason)) if reason.contains("included")));
}

#[test]
fn nested_include_errors_name_the_failing_file() {
    let dir = std::env::temp_dir().join(format!("inuit-nested-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let root = dir.join("main.crepus");
    std::fs::write(&root, "$: let title = name\ninclude a.crepus\n").unwrap();
    std::fs::write(dir.join("a.crepus"), "include b.crepus\n").unwrap();
    std::fs::write(dir.join("b.crepus"), "include c.crepus\n").unwrap();
    let error = || {
        lower_for_frame_at(&root, &json!({}))
            .unwrap_err()
            .to_string()
    };
    assert!(error().contains("c.crepus"));
    let malformed = "<div></span>";
    std::fs::write(dir.join("c.crepus"), malformed).unwrap();
    let parser = crepuscularity_core::parser::parse_template(malformed).unwrap_err();
    let message = error();
    assert!(
        message.contains(&format!("c.crepus: {parser}")),
        "{message}"
    );
    std::fs::write(dir.join("c.crepus"), "include a.crepus\n").unwrap();
    let message = error();
    for part in ["circle", "a.crepus", "b.crepus", "c.crepus"] {
        assert!(message.contains(part), "{message}");
    }

    std::fs::write(&root, "$: let title = name\ninclude a.crepus rows=\"not-list\"\n").unwrap();
    std::fs::write(dir.join("a.crepus"), "include b.crepus rows={rows}\n").unwrap();
    std::fs::write(dir.join("b.crepus"), "for row in {rows}\n  span \"{row}\"\n").unwrap();
    let failure = lower_for_frame_at(&root, &json!({})).unwrap_err();
    let dir = dir.canonicalize().unwrap();
    let expected = format!(
        "{}: {}: expected a list for rows",
        dir.join("a.crepus").display(),
        dir.join("b.crepus").display()
    );
    assert!(matches!(&failure, LowerError::Context(message) if message == &expected), "{failure}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn display_includes_keep_caller_slots_separate_from_component_props() {
    let dir = std::env::temp_dir().join(format!("inuit-slots-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    let path = dir.join("main.crepus");
    let panel = dir.join("parts/panel.crepus");
    std::fs::write(&panel, "div\n  include title.crepus text={title}\n  slot\n").unwrap();
    std::fs::write(dir.join("parts/title.crepus"), "span\n  \"{text}\"\n").unwrap();
    std::fs::write(&path, "$: let title = name.upper\ninclude parts/panel.crepus title=\"Panel\"\n  span\n    \"{title}\"\n").unwrap();
    for (name, expected) in [("one", "ONE"), ("two", "TWO")] {
        let ir = lower_for_frame_at(&path, &json!({"name":name})).unwrap();
        assert_eq!(texts(&ir), ["Panel", expected]);
    }
    std::fs::write(&path, "$: let title = name.upper\ninclude parts/panel.crepus\n").unwrap();
    let missing = lower_for_frame_at(&path, &json!({})).unwrap_err();
    assert!(missing.to_string().contains("slot"));
    std::fs::write(&panel, "include panel.crepus\n").unwrap();
    let cycle = lower_for_frame_at(&path, &json!({})).unwrap_err();
    assert!(cycle.to_string().contains("circle"));
    std::fs::write(&panel, "include 0.crepus\n").unwrap();
    for i in 0..62 {
        std::fs::write(dir.join(format!("parts/{i}.crepus")), format!("include {}.crepus\n", i + 1)).unwrap();
    }
    std::fs::write(dir.join("parts/62.crepus"), "span \"end\"\n").unwrap();
    let depth = lower_for_frame_at(&path, &json!({})).unwrap_err();
    assert!(depth.to_string().contains("deeper than 64"));
    // Both orders exceed the limit, even if the shorter route cached the suffix first.
    for (first, second) in [("panel", "1"), ("1", "panel")] {
        std::fs::write(&path, format!("$: let title = name.upper\ninclude parts/{first}.crepus\ninclude parts/{second}.crepus\n")).unwrap();
        let depth = lower_for_frame_at(&path, &json!({})).unwrap_err();
        assert!(depth.to_string().contains("deeper than 64"));
    }
    std::fs::write(
        &path,
        "$: let title = name.upper\ninclude parts/panel.crepus\n",
    )
    .unwrap();
    std::fs::write(dir.join("parts/61.crepus"), "span \"end\"\n").unwrap();
    assert_eq!(texts(&lower_for_frame_at(&path, &json!({"name":"ok"})).unwrap()), ["end"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn declaration_mode_does_not_depend_on_the_first_unsupported_expression() {
    let path = std::env::temp_dir().join(format!("inuit-order-{}.crepus", std::process::id()));
    let data = json!({"state":"ready"});
    let subject = "match {state.upper}\n  \"READY\" =>\n    span \"ready\"\n";
    for tail in ["$: let title = \"tail\"\nspan \"{title}\"\n", "div\n  $: let title = \"tail\"\n  span \"{title}\"\n"] {
        let source = format!("{subject}{tail}");
        std::fs::write(&path, &source).unwrap();
        let frame = lower_for_frame_at(&path, &data);
        std::fs::remove_file(&path).unwrap();
        let expected = texts(&lower(&source, &data).unwrap());
        assert_eq!(expected, ["ready", "tail"]);
        assert_eq!(texts(&frame.unwrap()), expected);
    }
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
