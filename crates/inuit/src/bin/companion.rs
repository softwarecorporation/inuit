//! `inuit-companion`: Rover's companion screen drawn by Inuit.
//!
//! It does what the iOS companion does with the same template and the same
//! fixture. It reads the blocks Rover sends, draws the screen, and prints the
//! JSON line a tap sends.
//!
//! ```text
//! inuit-companion [--data <jsonl>] [--snap <png>] [--tree <json>]
//!                 [--script <json>] [--after <png>] [--after-tree <json>] [--id <uuid>]
//! ```

use serde_json::{json, Value};

struct Args {
    data: String,
    snap: Option<String>,
    tree: Option<String>,
    script: Option<String>,
    after: Option<String>,
    after_tree: Option<String>,
    id: Option<String>,
    width: f32,
    height: f32,
    scale: f32,
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<String>>();
    match run(&args) {
        Ok(()) => {}
        Err(message) => {
            eprintln!("inuit-companion: {message}");
            std::process::exit(1);
        }
    }
}

fn value(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|arg| arg == flag).and_then(|at| args.get(at + 1)).map(|value| value.trim_matches('"').to_string())
}

/// A new identifier for a message: four random words in the shape of a UUID.
fn new_id() -> Result<String, String> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes)).map_err(|error| error.to_string())?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let text: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &text[..8], &text[8..12], &text[12..16], &text[16..20], &text[20..]))
}

/// What Rover sent, turned into what the screen reads.
///
/// This is what the iOS companion's model does: the first headline is the
/// title, the text blocks are the subtitle, and the first widget's controls are
/// the items. Each item's tag is the kind of its action.
fn context(blocks: &[Value]) -> Value {
    let title = blocks.iter().find(|block| block["kind"] == "headline").and_then(|block| block["text"].as_str()).unwrap_or("Rover");
    let subtitle: Vec<&str> = blocks.iter().filter(|block| block["kind"] == "text").filter_map(|block| block["text"].as_str()).collect();
    let widget = blocks.iter().find(|block| block["kind"] == "widget");
    let items: Vec<Value> = widget
        .and_then(|block| block["controls"].as_array())
        .map(|controls| controls.iter().enumerate().map(|(id, control)| json!({ "id": id, "label": control["label"], "tag": control["on"] })).collect())
        .unwrap_or_default();
    json!({
        "title": title,
        "subtitle": subtitle.join(" "),
        "linkStatus": "Local stub. No Rover is connected.",
        "itemsTitle": widget.and_then(|block| block["title"].as_str()).unwrap_or(""),
        "items": items,
        "log": [{ "caption": "Nothing sent yet", "json": "Tap an item. The JSON sent to Rover appears here." }],
    })
}

fn run(args: &[String]) -> Result<(), String> {
    let args = Args {
        data: value(args, "--data").unwrap_or_else(|| "examples/companion/rover-screen.jsonl".into()),
        snap: value(args, "--snap"),
        tree: value(args, "--tree"),
        script: value(args, "--script"),
        after: value(args, "--after"),
        after_tree: value(args, "--after-tree"),
        id: value(args, "--id"),
        width: value(args, "--width").and_then(|v| v.parse().ok()).unwrap_or(390.0),
        height: value(args, "--height").and_then(|v| v.parse().ok()).unwrap_or(844.0),
        scale: value(args, "--scale").and_then(|v| v.parse().ok()).unwrap_or(2.0),
    };
    let blocks: Vec<Value> = std::fs::read_to_string(&args.data).map_err(|error| format!("{}: {error}", args.data))?
        .lines().filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).map_err(|error| format!("{}: {error}", args.data)))
        .collect::<Result<_, _>>()?;
    let controls: Vec<Value> = blocks.iter().find(|block| block["kind"] == "widget").and_then(|block| block["controls"].as_array()).cloned().unwrap_or_default();
    let screen = include_str!("../../../../examples/companion/CompanionScreen.inui");
    let ir = inuit_crepus::lower_for_inuit(screen).map_err(|error| error.to_string())?;
    let (font, index) = inuit::system_font()?;
    let mut host = inuit::Host::new(font, index)?;
    host.set_folder("examples/companion");

    let mut context = context(&blocks);
    let before = context.to_string();
    let frame = host.frame(ir.as_bytes(), before.as_bytes(), args.width, args.height, args.scale).map_err(|error| error.to_string())?;
    save(&frame, args.snap.as_deref(), args.tree.as_deref())?;
    eprintln!("inuit-companion: {} nodes, {} records, {} warnings", frame.screen.nodes.len(), frame.records.len(), frame.warnings().len());

    let Some(script) = args.script else { return Ok(()) };
    let steps: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&script).map_err(|error| format!("{script}: {error}"))?).map_err(|error| format!("{script}: {error}"))?;
    for step in steps {
        let Some(key) = step.get("key").and_then(Value::as_str) else { continue };
        let index = frame.screen.find(key).ok_or_else(|| format!("no node has the key `{key}`"))?;
        let rect = frame.layout.nodes[index as usize].rect;
        let button = frame.layout.hit_pressable(&frame.screen, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0).ok_or("the tap hit no button")?;
        let event = frame.screen.node(button).map(|node| node.event).unwrap_or("");
        let Some(id) = event.strip_prefix("choose:").and_then(|id| id.parse::<usize>().ok()) else { continue };
        let action = controls.get(id).cloned().ok_or("no action has that id")?;
        let message = json!({ "action": action, "id": args.id.clone().unwrap_or(new_id()?), "type": "action" });
        let line = serde_json::to_string(&message).map_err(|error| error.to_string())?;
        println!("{line}");
        context["log"] = json!([{ "caption": "Sent", "json": line }]);
    }
    let sent = context.to_string();
    let after = host.frame(ir.as_bytes(), sent.as_bytes(), args.width, args.height, args.scale).map_err(|error| error.to_string())?;
    save(&after, args.after.as_deref(), args.after_tree.as_deref())
}

fn save(frame: &inuit::Frame<'_>, snap: Option<&str>, tree: Option<&str>) -> Result<(), String> {
    if let Some(path) = snap {
        let pixels = inuit::software(&frame);
        inuit::write_png(path, frame.layout.width as u32, frame.layout.height as u32, &pixels)?;
    }
    if let Some(path) = tree {
        let json = serde_json::to_string_pretty(&inuit::tree_json(frame)).map_err(|error| error.to_string())?;
        std::fs::write(path, json + "\n").map_err(|error| format!("{path}: {error}"))?;
    }
    Ok(())
}
