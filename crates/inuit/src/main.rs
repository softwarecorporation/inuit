//! `inuit`: draws a screen in a window, or headlessly.
//!
//! ```text
//! inuit ir <file> [--context <json>] [--for-inuit]
//! inuit render <file> [--context <json>] [--width <pt>] [--height <pt>] [--scale <n>]
//!             [--font <file>] [--font-bold <file>] [--mono <file>] [--fallback <file>]...
//!             [--snap <png>] [--tree <json>] [--script <json>]
//!             [--after <png>] [--after-tree <json>]
//! inuit window <file> [--context <json>] [--width <pt>] [--height <pt>]
//!             [--font <file>] [--font-bold <file>] [--mono <file>] [--fallback <file>]...
//! ```
//!
//! A screen is drawn with the font of `--font`, a TrueType or OpenType file,
//! and with the system font when none is named. A variable font gives every
//! weight itself; a font that is not variable draws its bold weights from
//! `--font-bold` when one is named. Text of the monospace family is drawn
//! with the font of `--mono`, when one is named, and with the other font
//! otherwise. For missing glyphs, Inuit tries only the files named by
//! `--fallback`, in the order given.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => {}
        Err(message) => {
            eprintln!("inuit: {message}");
            std::process::exit(1);
        }
    }
}

struct Options {
    value: String,
    rest: Vec<String>,
}

/// Takes the value after a flag, or the next loose argument, off the front of
/// the list.
fn take(args: &[String], flag: &str) -> Result<Option<Options>, String> {
    match args.iter().position(|arg| arg == flag) {
        Some(at) => {
            let value = args.get(at + 1).ok_or_else(|| format!("{flag} needs a value"))?.clone();
            let mut rest = args[..at].to_vec();
            rest.extend_from_slice(&args[at + 2..]);
            Ok(Some(Options { value, rest }))
        }
        None => Ok(None),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("ir") => ir(&args[1..]),
        Some("render") => render(&args[1..]),
        Some("window") => window(&args[1..]),
        _ => Err(
            "usage: inuit ir <file> [--context <json>] [--for-inuit]\n\
             inuit render <file> [--context <json>] [--width <pt>] [--height <pt>] [--scale <n>]\n\
             \x20            [--font <file>] [--font-bold <file>] [--mono <file>] [--fallback <file>]...\n\
             \x20            [--snap <png>] [--tree <json>] [--script <json>]\n\
             inuit window <file> [--context <json>] [--width <pt>] [--height <pt>]\n\
             \x20            [--font <file>] [--font-bold <file>] [--mono <file>] [--fallback <file>]..."
                .into(),
        ),
    }
}

struct Context {
    bytes: Vec<u8>,
    value: serde_json::Value,
}

fn context(args: &[String]) -> Result<(Context, Vec<String>), String> {
    match take(args, "--context")? {
        Some(options) => {
            let text = std::fs::read_to_string(&options.value).map_err(|error| format!("{}: {error}", options.value))?;
            let value = serde_json::from_str(&text).map_err(|error| format!("{}: {error}", options.value))?;
            Ok((Context { bytes: text.into_bytes(), value }, options.rest))
        }
        None => Ok((Context { bytes: b"{}".to_vec(), value: serde_json::json!({}) }, args.to_vec())),
    }
}

/// Prints View IR. Non-Crepus frontends always produce Inuit IR.
///
/// For templates with `--for-inuit`, it is the View IR that Inuit's own lowering writes and
/// its reader reads, which keeps parts of a screen that Crepuscularity's View IR
/// leaves out. Without it, it is Crepuscularity's own.
fn ir(args: &[String]) -> Result<(), String> {
    let (context, rest) = context(args)?;
    let for_inuit = rest.iter().any(|arg| arg == "--for-inuit");
    let rest: Vec<String> = rest.into_iter().filter(|arg| arg != "--for-inuit").collect();
    let Some(file) = rest.first() else {
        return Err("usage: inuit ir <file> [--context <json>] [--for-inuit]".into());
    };
    let ir = lower_file(file, &context.value, for_inuit)?;
    println!("{ir}");
    Ok(())
}

type Frontend = fn(&str, &serde_json::Value) -> Result<String, inuit_crepus::LowerError>;

fn frontend(file: &str) -> Option<Frontend> {
    match std::path::Path::new(file).extension()?.to_str()? {
        "jsx" => Some(inuit_crepus::lower_react),
        "tsx" => Some(inuit_crepus::lower_tsx),
        "html" => Some(|source, _| inuit_crepus::lower_html(source)),
        "svelte" => Some(|source, _| inuit_crepus::lower_svelte(source)),
        _ => None,
    }
}

fn lower_file(file: &str, context: &serde_json::Value, for_inuit: bool) -> Result<String, String> {
    if let Some(lower) = frontend(file) {
        let source = std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
        lower(&source, context)
    } else if for_inuit {
        inuit_crepus::lower_for_frame_at(file.as_ref(), context)
    } else {
        let source = std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
        inuit_crepus::lower(&source, context)
    }
    .map_err(|error| format!("{file}: {error}"))
}

/// Lower screen sources and read other files as View IR.
fn read_ir(file: &str, context: &serde_json::Value) -> Result<Vec<u8>, String> {
    if file.ends_with(".inui") || file.ends_with(".crepus") || frontend(file).is_some() {
        lower_file(file, context, true).map(String::into_bytes)
    } else {
        std::fs::read(file).map_err(|error| format!("{file}: {error}"))
    }
}

fn flag(args: &[String], name: &str) -> Result<(Option<String>, Vec<String>), String> {
    Ok(match take(args, name)? {
        Some(options) => (Some(options.value), options.rest),
        None => (None, args.to_vec()),
    })
}

fn number(args: &[String], name: &str, fallback: f32) -> Result<(f32, Vec<String>), String> {
    let (value, rest) = flag(args, name)?;
    match value {
        Some(text) => {
            let number: f32 = text.parse().map_err(|_| format!("{name} needs a number, not {text}"))?;
            Ok((number, rest))
        }
        None => Ok((fallback, rest)),
    }
}

fn read_screen(args: &[String], context: &serde_json::Value, usage: &str) -> Result<(String, Vec<u8>, inuit::Host), String> {
    let (font, args) = flag(args, "--font")?;
    let (bold, args) = flag(&args, "--font-bold")?;
    let (mono, mut args) = flag(&args, "--mono")?;
    let mut fallbacks = Vec::new();
    while let Some(options) = take(&args, "--fallback")? {
        fallbacks.push(options.value);
        args = options.rest;
    }
    let file = args.into_iter().next().ok_or_else(|| usage.to_string())?;
    let ir = read_ir(&file, context)?;
    let (font, index) = load_font(font)?;
    let mut host = inuit::Host::new(font, index)?;
    if let Some(path) = &bold {
        let font = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        host.set_bold_font(font, 0).map_err(|error| format!("{path}: {error}"))?;
    }
    if let Some(path) = &mono {
        let font = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        host.set_mono_font(font, 0).map_err(|error| format!("{path}: {error}"))?;
    }
    for path in fallbacks {
        let font = std::fs::read(&path).map_err(|error| format!("{path}: {error}"))?;
        host.add_fallback(font, 0).map_err(|error| format!("{path}: {error}"))?;
    }
    host.set_folder(std::path::Path::new(&file).parent().unwrap_or(std::path::Path::new(".")));
    Ok((file, ir, host))
}

/// Draws a screen headlessly: to a picture, an element tree, or both, and
/// replays a script of taps and of typing. The screen as it stands after the
/// script is drawn to `--after` and to `--after-tree`.
fn render(args: &[String]) -> Result<(), String> {
    let (context, args) = context(args)?;
    let (snap, args) = flag(&args, "--snap")?;
    let (tree, args) = flag(&args, "--tree")?;
    let (after, args) = flag(&args, "--after")?;
    let (after_tree, args) = flag(&args, "--after-tree")?;
    let (script, args) = flag(&args, "--script")?;
    let (width, args) = number(&args, "--width", 390.0)?;
    let (height, args) = number(&args, "--height", 844.0)?;
    let (scale, args) = number(&args, "--scale", 2.0)?;
    let (file, ir, mut host) = read_screen(&args, &context.value, "usage: inuit render <file> [--context <json>] [--font <file>] [--font-bold <file>] [--mono <file>] [--fallback <file>]... [--snap <png>] [--tree <json>] [--script <json>] [--after <png>] [--after-tree <json>]")?;
    let mut bound;
    let mut frame = host.frame(&ir, &context.bytes, width, height, scale).map_err(|error| format!("{file}: {error}"))?;
    eprintln!(
        "inuit: {} nodes, {} drawing records, {} warnings",
        frame.screen.nodes.len(),
        frame.records.len(),
        frame.warnings().len()
    );
    if let Some(path) = snap {
        save(&frame, &path)?;
    }
    if let Some(path) = tree {
        save_tree(&frame, &path)?;
    }
    let mut context = context.value;
    let mut fields = inuit::Fields::new();
    let mut pointer = inuit::PressScript::default();
    let mut redrawn = false;
    if let Some(path) = script {
        let text = std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
        let steps: Vec<serde_json::Value> = serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))?;
        for step in steps {
            // The text of the field that has the focus is written into the
            // context before a step can move the focus to another field, so
            // that the edit of the first is kept.
            fields.bind(&mut context);
            let mut changed = false;
            // A step that presses the pointer button on a control, or releases
            // it, draws that control in its pressed style and gives the lines
            // of what happened.
            if pointer.replay(&frame, &step, &mut context, |line| println!("{line}")).map_err(|message| format!("{path}: {message}"))? {
                changed = true;
            } else {
                // A key that gives no text prints its line, whether the step
                // names a field or not.
                let presses = step["press"].as_str();
                let names_field = step.get("key").is_some();
                let backward = match (step["focus"].as_str(), presses) {
                    (Some("next"), _) | (None, Some("tab")) => Some(false),
                    (Some("back"), _) | (None, Some("shift+tab")) => Some(true),
                    _ => None,
                };
                if let Some(backward) = backward {
                    if let Some(line) = fields.focus_step(&frame, &mut context, backward)? {
                        println!("{line}");
                        changed = true;
                    } else if let Some(line) = presses.and_then(inuit::command_line) {
                        println!("{line}");
                    }
                } else if !names_field && activate(&frame, &fields, presses) {
                    // Enter, and Space on a button, press the control that has the
                    // focus of the keyboard, as a tap on it.
                    changed = true;
                } else {
                    let multiline = if names_field {
                        step["key"].as_str().and_then(|key| frame.screen.find(key))
                            .and_then(|i| frame.screen.node(i)).is_some_and(|node| node.multiline)
                    } else { fields.multiline() };
                    if !(multiline && matches!(presses, Some("enter" | "up" | "down")))
                        && let Some(line) = presses.and_then(inuit::command_line) {
                        println!("{line}");
                        let select_all = matches!(line["key"].as_str(), Some("cmd+a" | "cmd+select-all"))
                            && fields.keyboard_focus().is_some() && fields.keyboard_focus() == fields.focused_path();
                        if !names_field && !select_all && !(multiline && matches!(presses, Some("left" | "right"))) {
                            continue;
                        }
                    }
                    // A step types into a field, presses a key or pastes text
                    // only when it says so. A step that names a node or a
                    // point and says none of that is a tap on it. For example,
                    // a script can use `{"type":"tap","key":"items[1]"}`:
                    // a step of that shape is a tap when its key names a node
                    // that is not an input, and with the key of an input it
                    // types the word `tap` into the field, as it always did.
                    let typing = step.get("type").or_else(|| step.get("press")).or_else(|| step.get("paste")).is_some()
                        && (step["type"] != "tap" || names_input(&frame, &step));
                    if typing {
                        let change = inuit::replay(&frame, &mut fields, &step).map_err(|message| format!("{path}: {message}"))?;
                        changed = true;
                        if let Some(change) = change {
                            fields.prepare_script_edit(&frame, &mut context);
                            println!("{}", inuit::change_line(&change, &inuit::new_id()?));
                        }
                    } else {
                        tap(&frame, &step, scale).map_err(|message| format!("{path}: {message}"))?;
                    }
                }
            }
            if changed {
                // The next step is taken on the screen as it stands after this
                // one, with the edit, the focus or the press in its context.
                let mut correcting = false;
                loop {
                    drop(frame);
                    bound = serde_json::to_vec(&fields.drawing_context(&context)).map_err(|e| e.to_string())?;
                    frame = host.frame(&ir, &bound, width, height, scale).map_err(|e| e.to_string())?;
                    if !fields.sync_script_editor(&frame, &mut context, correcting) { break; }
                    correcting = true;
                }
                redrawn = true;
            }
        }
    }
    if redrawn {
        if let Some(path) = after {
            save(&frame, &path)?;
        }
        if let Some(path) = after_tree {
            save_tree(&frame, &path)?;
        }
    }
    Ok(())
}

/// Draws a frame to a PNG file.
fn save(frame: &inuit::Frame<'_>, path: &str) -> Result<(), String> {
    let pixels = inuit::software(frame);
    inuit::write_png(path, frame.layout.width as u32, frame.layout.height as u32, &pixels)
}

/// Writes the element tree of a frame to a JSON file.
fn save_tree(frame: &inuit::Frame<'_>, path: &str) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&inuit::tree_json(frame)).map_err(|error| error.to_string())?;
    std::fs::write(path, json + "\n").map_err(|error| format!("{path}: {error}"))
}

/// Shows a screen until the window closes. A click prints the line a tap
/// prints headlessly.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn window(args: &[String]) -> Result<(), String> {
    let (context, args) = context(args)?;
    let (width, args) = number(&args, "--width", 390.0)?;
    let (height, args) = number(&args, "--height", 844.0)?;
    let (file, ir, host) = read_screen(&args, &context.value, "usage: inuit window <file> [--context <json>] [--width <pt>] [--height <pt>] [--font <file>] [--font-bold <file>] [--mono <file>] [--fallback <file>]...")?;
    let path = std::path::Path::new(&file);
    let title = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| file.to_string());
    inuit::show_in_window(host, ir, context.bytes, (width, height), title)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn window(_args: &[String]) -> Result<(), String> {
    Err("window requires macOS, Linux or Windows. Draw headlessly with `inuit render`".into())
}

/// The font a screen is drawn with: one a file names, or else the default font
/// of the machine.
fn load_font(path: Option<String>) -> Result<(Vec<u8>, u32), String> {
    match path {
        Some(path) => std::fs::read(&path).map(|bytes| (bytes, 0)).map_err(|error| format!("{path}: {error}")),
        None => inuit::system_font(),
    }
}

/// Whether the key of a step names an input of the screen, which a step that
/// says `"type":"tap"` types into rather than taps.
fn names_input(frame: &inuit::Frame<'_>, step: &serde_json::Value) -> bool {
    step.get("key")
        .and_then(serde_json::Value::as_str)
        .and_then(|key| frame.screen.find(key))
        .and_then(|index| frame.screen.node(index))
        .is_some_and(|node| node.kind == inuit_core::tree::Kind::Input)
}

/// Sends one tap of a script to the screen and prints what it reports.
///
/// A tap names a node by its key, or gives a point in points.
fn tap(frame: &inuit::Frame<'_>, step: &serde_json::Value, scale: f32) -> Result<(), String> {
    let (x, y) = if let Some(key) = step.get("key").and_then(serde_json::Value::as_str) {
        frame.key_center(key)?.into()
    } else {
        let point = |name: &str| step.get(name).and_then(serde_json::Value::as_f64).ok_or_else(|| format!("a tap needs a key or x and y: {step}"));
        (point("x")? as f32 * scale, point("y")? as f32 * scale)
    };
    let key = step.get("key").cloned().unwrap_or(serde_json::Value::Null);
    println!("{}", inuit::tap_line(frame, x, y, key));
    Ok(())
}

/// Presses the button that has the focus of the keyboard when a step presses
/// Enter or Space. Prints the line of its event and says whether one was
/// pressed.
fn activate(frame: &inuit::Frame<'_>, fields: &inuit::Fields, presses: Option<&str>) -> bool {
    if !matches!(presses, Some("enter" | "space")) {
        return false;
    }
    let Some(line) = inuit::focused_press(frame, fields) else {
        return false;
    };
    println!("{line}");
    true
}
