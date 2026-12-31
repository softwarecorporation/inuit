//! Set CREPUS_ROOT to a clean Crepuscularity v0.16.5 source tree to include
//! its fixtures. Both renderers receive the same empty context.
use crepuscularity_core::{
    context::{TemplateContext, TemplateValue},
    eval::{eval_condition, eval_expr},
};
use inuit::{Host, kind_name};
use inuit_core::{Kind, Screen, tree::Axis};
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

fn compare(screen: &Screen<'_>, parent: u32, expected: &[Value]) -> Result<(), String> {
    let parent = screen.node(parent).unwrap();
    let mut children = parent.children();
    let mut siblings = Vec::new();
    visible(expected, &mut siblings)?;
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
                compare(screen, index, &[label])?;
                continue;
            }
            Kind::List | Kind::ListItem => (),
            _ => return Err(format!("{}: unsupported {kind}", node.path)),
        }
        compare(
            screen,
            index,
            element["children"].as_array().map_or(&[], Vec::as_slice),
        )?;
    }
    if let Some(extra) = children.next() {
        return Err(format!("{}: extra child", screen.node(extra).unwrap().path));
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
    let doc: Value = serde_json::from_slice(&native.stdout).unwrap();
    compare(&frame?.screen, 0, doc["root"].as_array().unwrap())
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
