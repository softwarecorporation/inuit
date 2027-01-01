//! Set CREPUS_ROOT to a clean Crepuscularity v0.16.5 source tree to include
//! its fixtures. Both renderers receive the same empty context.
use crepuscularity_core::{
    context::{TemplateContext, TemplateValue},
    eval::{eval_condition, eval_expr},
};
use inuit::{Host, kind_name};
use inuit_core::{Kind, Screen, lower::Viewport, read_view_ir, scratch::Scratch, tree::Axis};
use inuit_crepus::lower_for_inuit_at;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

// Native IR keeps both branches and the loop body. Compare only the siblings
// Crepus selects, independently of Inuit's live condition and loop readers.
fn visible<'a>(nodes: &'a [Value], out: &mut Vec<&'a Value>) -> Result<(), String> {
    let empty = TemplateContext::new();
    for node in nodes {
        if node["style"]["hidden"] == true {
            continue;
        }
        match node["kind"].as_str().unwrap() {
            "if" => {
                let condition = node["condition"].as_str().unwrap();
                let yes = eval_condition(condition, &empty).map_err(|e| e.to_string())?;
                let branch = if yes {
                    &node["thenChildren"]
                } else {
                    &node["elseChildren"]
                };
                if !branch.is_null() {
                    visible(branch.as_array().unwrap(), out)?;
                }
            }
            "forEach" => {
                let bind = node["bind"].as_str().unwrap();
                match eval_expr(bind, &empty).map_err(|e| e.to_string())? {
                    TemplateValue::Null => (),
                    TemplateValue::List(rows) if rows.is_empty() => (),
                    _ => return Err(format!("expected an empty collection for {bind}")),
                }
            }
            _ => out.push(node),
        }
    }
    Ok(())
}

// Return the selected native nodes so the View IR reader can resolve inherited
// styles without re-evaluating native control flow with Inuit's evaluator.
fn structure(
    screen: &Screen<'_>,
    parent: u32,
    expected: &[Value],
    controls: &mut Vec<u32>,
) -> Result<Vec<Value>, String> {
    let parent = screen.node(parent).unwrap();
    let mut children = parent.children();
    let mut siblings = Vec::new();
    visible(expected, &mut siblings)?;
    let mut selected = Vec::new();
    for (i, element) in siblings.into_iter().enumerate() {
        let kind = element["kind"].as_str().unwrap();
        let Some(index) = children.next() else {
            return Err(format!("{}/#{i}: missing {kind}", parent.path));
        };
        let node = screen.node(index).unwrap();
        let check = |field: &str, want: &str, got: &str| {
            if want != got {
                return Err(format!("{}: {field} {want:?} vs {got:?}", node.path));
            }
            Ok(())
        };
        if let Some(id) = element["style"]["id"].as_str() {
            check("id", id, node.key)?;
        }
        // A single text link is an inline run in Inuit, not a container.
        if kind == "link" && node.kind == Kind::Text {
            let [text] = element["children"].as_array().unwrap().as_slice() else {
                return Err(format!("{}: complex link", node.path));
            };
            check("text", text["content"].as_str().unwrap(), node.text)?;
            let href = node
                .inline
                .first()
                .and_then(|run| run.link)
                .map_or("", |link| link.event);
            check("href", element["href"].as_str().unwrap(), href)?;
            selected.push(serde_json::json!({"kind":"text", "style":element["style"],
                "parts":[{"kind":"literal", "value":text["content"], "style":text["style"]}]}));
            continue;
        }
        // The reader expands these controls into stacks. Keep the native IR
        // intact and compare the full subtrees after both have expanded.
        if matches!(kind, "progress" | "picker" | "tabs") {
            controls.push(index);
            selected.push(element.clone());
            continue;
        }
        check("kind", kind, kind_name(node.kind))?;
        match node.kind {
            Kind::Stack | Kind::Scroll | Kind::Divider => {
                let axis = match node.axis {
                    Axis::Column => "column",
                    Axis::Row => "row",
                };
                check("axis", element["axis"].as_str().unwrap(), axis)?;
                let gap = element["spacing"].as_f64().unwrap_or_default();
                if gap != f64::from(node.spacing) {
                    return Err(format!("{}: spacing {gap} vs {}", node.path, node.spacing));
                }
            }
            Kind::Text => check("text", element["content"].as_str().unwrap(), node.text)?,
            Kind::Image => check("src", element["src"].as_str().unwrap(), node.src)?,
            Kind::Input => check(
                "bind",
                element["bind"].as_str().unwrap_or_default(),
                node.bind,
            )?,
            Kind::Button => {
                // Inuit lays out the native button label as a text child.
                let label = serde_json::json!({"kind":"text", "content":element["label"]});
                structure(screen, index, &[label], controls)?;
                selected.push(element.clone());
                continue;
            }
            Kind::List | Kind::ListItem => (),
            _ => return Err(format!("{}: unsupported {kind}", node.path)),
        }
        let descendants = structure(
            screen,
            index,
            element["children"].as_array().map_or(&[], Vec::as_slice),
            controls,
        )?;
        let mut value = element.clone();
        if node.kind == Kind::Text {
            // The native renderer already evaluated content. Do not ask the
            // style reader to interpret the original Crepus expression again.
            value.as_object_mut().unwrap().remove("bind");
        }
        if value.get("children").is_some() {
            value["children"] = Value::Array(descendants);
        }
        selected.push(value);
    }
    if let Some(extra) = children.next() {
        return Err(format!("{}: extra child", screen.node(extra).unwrap().path));
    }
    Ok(selected)
}

fn compare(screen: &Screen<'_>, parent: u32, expected: &[Value]) -> Result<(), String> {
    let mut controls = Vec::new();
    let root = structure(screen, parent, expected, &mut controls)?;
    // Use Crepus defaults on both sides. Bare IR defaults to no flex shrink.
    let ir = serde_json::to_vec(&serde_json::json!({
        "version":7, "producer":"inuit-crepus", "root":root
    }))
    .unwrap();
    let mut arena = vec![0; 8 * 1024 * 1024];
    let native = read_view_ir(
        &ir,
        Some(b"{}"),
        Viewport {
            width: 320.,
            scale: 1.,
        },
        &mut Scratch::new(&mut arena),
    )
    .map_err(|e| format!("native appearance: {e}"))?;
    if native.nodes.len() != screen.nodes.len() {
        return Err(format!(
            "resolved nodes {} vs {}",
            native.nodes.len(),
            screen.nodes.len()
        ));
    }
    while let Some(index) = controls.pop() {
        let want = native.node(index).unwrap();
        let got = screen.node(index).unwrap();
        if want != got {
            return Err(format!("{}: different expanded control node", got.path));
        }
        controls.extend(want.children());
    }
    // Link keys and paths are local to each lowering. Structure checks href.
    let appearance = |run: &inuit_core::tree::Inline<'_>| {
        (
            run.end,
            run.family,
            run.font_weight,
            run.font_size,
            run.axes,
            run.letter_spacing,
            run.color,
        )
    };
    for (want, got) in native.nodes.iter().zip(screen.nodes) {
        let field = if want.kind != got.kind || want.child_count != got.child_count {
            "resolved structure"
        } else if matches!(want.kind, Kind::List | Kind::ListItem) && want.spacing != got.spacing {
            "spacing"
        } else if want.style.color != got.style.color {
            "color"
        } else if want.style.font_size != got.style.font_size
            || want.style.family != got.style.family
            || want.style.font_weight != got.style.font_weight
        {
            "font"
        } else if want.style.padding != got.style.padding {
            "padding"
        } else if want.style.text_align != got.style.text_align {
            return Err(format!(
                "{}: text alignment {:?} vs {:?}",
                got.path, want.style.text_align, got.style.text_align
            ));
        } else if want.style != got.style {
            "style"
        } else if want.align != got.align || want.justify != got.justify {
            return Err(format!(
                "{}: (align, justify) {:?} vs {:?}",
                got.path,
                (want.align, want.justify),
                (got.align, got.justify)
            ));
        } else if want
            .inline
            .iter()
            .map(appearance)
            .ne(got.inline.iter().map(appearance))
        {
            "inline runs"
        } else if want.placeholder_color != got.placeholder_color || want.muted != got.muted {
            "placeholder"
        } else {
            continue;
        };
        return Err(format!("{}: different {field}", got.path));
    }
    Ok(())
}

fn render(host: &mut Host, path: &Path) -> Result<(), String> {
    // Native includes resolve relative to the process directory. Isolate
    // that directory from the other tests and use the unmodified View IR.
    let mut base = path.parent().unwrap();
    if path.ends_with("quicknote/views/ui.crepus") {
        // This example includes views/ui.crepus from the application root.
        base = base.parent().unwrap();
    }
    let native = Command::new(env!("CARGO_BIN_EXE_inuit"))
        .current_dir(base)
        .arg("ir")
        .arg(path)
        .output()
        .unwrap();
    let ir = lower_for_inuit_at(path).map_err(|e| e.to_string());
    let frame = ir.as_ref().map_err(Clone::clone).and_then(|ir| {
        host.frame(ir.as_bytes(), b"{}", 320., 180., 1.)
            .map_err(|e| e.to_string())
    });
    let inuit_error = frame.as_ref().err().map(|error| {
        // Omit absolute paths and the OS-specific error following them.
        if error.starts_with("template: include is a circle:") {
            "include cycle".to_owned()
        } else {
            error.split(" beside ").next().unwrap().to_owned()
        }
    });
    if !native.status.success() {
        assert_eq!(native.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&native.stderr);
        let reason = stderr
            .split_once(": template: ")
            .unwrap_or_else(|| panic!("{stderr}"))
            .1
            .trim();
        return Err(format!(
            "native: {reason}; Inuit: {}",
            inuit_error.as_deref().unwrap_or("frame")
        ));
    }
    if let Some(error) = inuit_error {
        return Err(error);
    }
    let mut doc: Value = serde_json::from_slice(&native.stdout).unwrap();
    let frame = frame?;
    let result = compare(&frame.screen, 0, doc["root"].as_array().unwrap());
    if path.ends_with("examples/advanced/mobile-app/views/main.crepus") {
        assert_eq!(result.unwrap_err(), "screen/#0/#0/#0/#1/#0/#0/#1: different expanded control node");
        // Native folds Add into the button. Replay only that label as the
        // authored child and require equality of every resolved node again.
        let header = "/root/0/children/0/children/0/tabs/0/children/0/children/0/children/0/children";
        let add = doc.pointer_mut(header).unwrap()[1].as_object_mut().unwrap();
        assert_eq!(add["kind"], "button");
        assert_eq!(add["onClick"], "tasks.add");
        assert_eq!(add.remove("label").unwrap(), "Add");
        assert!(add.insert("children".into(), serde_json::json!([{"kind":"text","content":"Add"}])).is_none());
        compare(&frame.screen, 0, doc["root"].as_array().unwrap())?;
        let title = &mut doc.pointer_mut(header).unwrap()[0]["children"][0]["content"];
        assert_eq!(title, "Tasks");
        *title = "Wrong title".into();
        let error = compare(&frame.screen, 0, doc["root"].as_array().unwrap()).unwrap_err();
        assert_eq!(error, "screen/#0/#0/#0/#1/#0/#0/#0/#0: different expanded control node");
        return Err("matches except for tasks.add: native label vs authored Add child".into());
    }
    result
}

fn templates(dir: &Path, paths: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() && entry.file_name() != ".git" {
            templates(&path, paths);
        } else if path.extension().is_some_and(|ext| ext == "crepus") {
            paths.push(path);
        }
    }
}

fn corpus(name: &str, dir: &Path) {
    let mut host = Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    let dir = dir.canonicalize().unwrap();
    let mut paths = Vec::new();
    templates(&dir, &mut paths);
    paths.sort();
    let mut results = Vec::new();
    for path in paths {
        let file = path
            .strip_prefix(&dir)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let result = render(&mut host, &path)
            .err()
            .unwrap_or_else(|| "match".into());
        let line = format!("{name}/{file} | {result}");
        println!("{line}");
        results.push(line);
    }
    let expected: Vec<_> = include_str!("crepus_corpus.txt")
        .lines()
        .filter(|line| line.starts_with(name))
        .collect();
    assert_eq!(results.len(), expected.len(), "{name} template count");
    for (got, want) in results.iter().zip(expected) {
        assert_eq!(got, want);
    }
}

#[test]
fn hidden_subtrees_do_not_shift_visible_siblings() {
    let nodes = serde_json::json!([
        {"kind":"stack", "style":{"hidden":true}, "children":[{"kind":"text", "content":"hidden"}]},
        {"kind":"text", "content":"visible"}
    ]);
    let mut selected = Vec::new();
    visible(nodes.as_array().unwrap(), &mut selected).unwrap();
    assert_eq!(selected, [&nodes[1]]);
}

#[test]
fn appearance_distinguishes_identical_text() {
    let mut host = Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    let ir = br##"{"version":7,"producer":"inuit-crepus","root":[{"kind":"text","content":"same","style":{"foregroundColor":"#ff0000"}}]}"##;
    let frame = host.frame(ir, b"{}", 320., 180., 1.).unwrap();
    let mut native: Value = serde_json::from_slice(ir).unwrap();
    compare(&frame.screen, 0, native["root"].as_array().unwrap()).unwrap();
    native["root"][0]["style"]["foregroundColor"] = serde_json::json!("#0000ff");
    let error = compare(&frame.screen, 0, native["root"].as_array().unwrap()).unwrap_err();
    assert!(error.contains("color"), "{error}");
}

#[test]
fn list_spacing_uses_resolved_defaults_and_rejects_spacing_only_changes() {
    let ir = br#"{"version":7,"producer":"inuit-crepus","root":[{"kind":"list","children":[{"kind":"listItem"}]}]}"#;
    let mut arena = vec![0; 128 * 1024];
    let screen = read_view_ir(
        ir,
        Some(b"{}"),
        Viewport {
            width: 320.,
            scale: 1.,
        },
        &mut Scratch::new(&mut arena),
    )
    .unwrap();
    let mut native: Value = serde_json::from_slice(ir).unwrap();
    let root = native["root"].as_array_mut().unwrap();
    let gap = screen.nodes[1].spacing;
    assert!(gap > 0.);
    root[0]["spacing"] = gap.into();
    compare(&screen, 0, root).unwrap();
    for (list, item) in [(0., 0.), (gap, 8.)] {
        root[0]["spacing"] = list.into();
        root[0]["children"][0]["spacing"] = item.into();
        let error = compare(&screen, 0, root).unwrap_err();
        assert!(error.contains("spacing"), "{error}");
    }
}

#[test]
fn missing_cpu_expands_like_literal_zero() {
    let mut host = Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    let bound = inuit_crepus::lower_for_inuit("progress #cpu value={cpu}").unwrap();
    let literal = inuit_crepus::lower_for_inuit("progress #cpu value=0").unwrap();
    let native: Value = serde_json::from_str(&literal).unwrap();
    let frame = host.frame(bound.as_bytes(), b"{}", 320., 180., 1.).unwrap();
    compare(&frame.screen, 0, native["root"].as_array().unwrap()).unwrap();
}

#[test]
fn expanded_controls_reject_changed_values() {
    let mut host = Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    let ir = br#"{"version":7,"producer":"inuit-crepus","root":[
        {"kind":"progress","value":62,"max":100},
        {"kind":"picker","bind":"mode","options":[{"value":"a","label":"A"}]},
        {"kind":"tabs","bind":"page","tabs":[{"value":"one","label":"One",
            "children":[{"kind":"text","content":"First panel"}]}]}
    ]}"#;
    let frame = host.frame(ir, b"{}", 320., 180., 1.).unwrap();
    let native: Value = serde_json::from_slice(ir).unwrap();
    let root = native["root"].as_array().unwrap();
    compare(&frame.screen, 0, root).unwrap();
    for (path, value) in [
        ("/0/value", 63.into()),
        ("/1/options/0/value", "b".into()),
        ("/2/tabs/0/children/0/content", "Wrong panel".into()),
    ] {
        let mut changed = native["root"].clone();
        *changed.pointer_mut(path).unwrap() = value;
        let err = compare(&frame.screen, 0, changed.as_array().unwrap()).unwrap_err();
        assert!(err.contains("different expanded control node"), "{err}");
    }
}

#[test]
fn examples() {
    corpus(
        "inuit",
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples"),
    );
}

#[test]
#[ignore = "requires CREPUS_ROOT pointing to Crepuscularity v0.16.5"]
fn pinned_crepuscularity() {
    corpus(
        "crepus",
        Path::new(&std::env::var_os("CREPUS_ROOT").unwrap()),
    );
}
