//! Measures how long each stage of drawing a screen takes.
//!
//! ```text
//! cargo run --release -p inuit --example bench -- [--write <folder>] [--revision <name>]
//! ```
//!
//! It prints one JSON object for each measurement: the median and the shortest
//! time of a stage, in microseconds. With `--write`, it adds the measurements to
//! `history.json` in that folder and draws the charts of the README there.
//! The run is named after the revision of the repository, or after `name`.
//!
//! A guest with no operating system starts from empty working memory on every
//! frame, so the stages of a guest are measured inside one frame from that
//! start. A host keeps the glyph masks it has made from one frame to the next,
//! and the window on macOS draws the same records with Metal.

use std::time::Instant;

use inuit_abi::{inuit_render, RenderReport, RenderRequest};
use inuit_core::scratch::Scratch;
use inuit_scene::{build, DrawRecord, ImageSource};
use inuit_soft::{paint, Target};
use inuit_text::{Face, RgbaPage, ScratchMasks, SingleFace};

/// A screen to measure.
struct Case {
    name: &'static str,
    source: &'static str,
    context: &'static str,
    /// The size in points.
    size: (f32, f32),
    scale: f32,
    /// The folder its pictures are read beside.
    folder: &'static str,
}

const COMPANION: Case = Case {
    name: "companion",
    source: "examples/companion/CompanionScreen.inui",
    context: "examples/companion/context.json",
    size: (390.0, 844.0),
    scale: 2.0,
    folder: "examples/companion",
};
const KEYCAP: Case = Case {
    name: "keycap",
    source: "examples/keycap/keycap.inui",
    context: "examples/keycap/selected.json",
    size: (64.0, 24.0),
    scale: 1.0,
    folder: "examples/keycap",
};

const PANEL: Case = Case {
    name: "panel",
    source: "examples/panel/Panel.inui",
    context: "examples/panel/data.json",
    size: (360.0, 192.0),
    scale: 2.0,
    folder: "examples/panel",
};

/// The stages in the order a chart lists them.
const STAGES: [&str; 10] = ["lower", "read", "layout", "records", "paint", "metal", "gpu", "render", "frame", "changed"];

/// One measurement: the median and the shortest time of a stage, in
/// microseconds.
#[derive(Clone, Debug)]
struct Measure {
    screen: &'static str,
    stage: &'static str,
    median: f64,
    shortest: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = args.iter().position(|arg| arg == "--write").and_then(|at| args.get(at + 1)).cloned();
    let named = args.iter().position(|arg| arg == "--revision").and_then(|at| args.get(at + 1)).cloned();
    let (font, index) = inuit::system_font().expect("a font of the machine");
    let mut measures = Vec::new();
    for case in [&COMPANION, &KEYCAP, &PANEL] {
        measure(case, &font, index, &mut measures);
    }
    for measure in &measures {
        println!(
            r#"{{"screen":"{}","stage":"{}","median_us":{:.1},"min_us":{:.1}}}"#,
            measure.screen, measure.stage, measure.median, measure.shortest
        );
    }
    let Some(folder) = folder else { return };
    let entries = history(&folder, &measures, named.as_deref());
    for case in [&COMPANION, &KEYCAP, &PANEL] {
        let rows: Vec<Measure> = measures.iter().filter(|measure| measure.screen == case.name).cloned().collect();
        let (width, height) = ((case.size.0 * case.scale) as u32, (case.size.1 * case.scale) as u32);
        let title = format!("Time of each stage of drawing the {} screen", case.name);
        let note = format!("{width} by {height} pixels. Shortest of at least 20 frames.");
        write(&format!("{folder}/{}.svg", case.name), &chart(&rows, &title, &note));
    }
    write(&format!("{folder}/improvement.svg"), &improvement(&entries));
    write(&format!("{folder}/history.json"), &format!("{}\n", serde_json::to_string_pretty(&entries).expect("the history is written")));
}

/// Writes a file of the charts, after making sure its folder exists.
fn write(path: &String, text: &str) {
    if let Some(parent) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(parent).expect("the folder of the charts can be made");
    }
    std::fs::write(path, text).expect("a chart can be written");
}

/// Measures every stage of one screen.
fn measure(case: &Case, font: &[u8], index: u32, out: &mut Vec<Measure>) {
    let source = std::fs::read_to_string(case.source).expect("the screen is read");
    let context = std::fs::read_to_string(case.context).expect("the context is read");
    let (width, height) = ((case.size.0 * case.scale) as usize, (case.size.1 * case.scale) as usize);
    let mut push = |stage: &'static str, times: &mut Vec<f64>| {
        times.sort_by(|one, other| one.total_cmp(other));
        out.push(Measure { screen: case.name, stage, median: times[times.len() / 2], shortest: times[0] });
    };

    // The stage a host has and a guest has not: turning the `.inui` file into
    // View IR with Crepuscularity's parser.
    let (ir, mut times) = time(|times| {
        let started = Instant::now();
        let ir = inuit_crepus::lower_for_inuit(&source).expect("the screen is lowered");
        times.push(started.elapsed().as_secs_f64() * 1e6);
        ir
    });
    push("lower", &mut times);

    // The stages of a guest: one frame from empty working memory, with each
    // stage timed where it starts and ends.
    let face = Face::new(font, index, 400).expect("the font is read");
    let mut arena = vec![0u8; 4 * 1024 * 1024];
    let mut pixels = vec![0u8; width * height * 4];
    let mut guest: [Vec<f64>; 4] = Default::default();
    let started = Instant::now();
    while guest[0].len() < 20 || (guest[0].len() < 200 && started.elapsed().as_secs_f64() < 0.2) {
        let begin = Instant::now();
        let scratch = &mut Scratch::new(&mut arena);
        let screen = inuit_core::read_view_ir(ir.as_bytes(), Some(context.as_bytes()), case.scale, scratch).expect("the screen is read");
        guest[0].push(begin.elapsed().as_secs_f64() * 1e6);
        let begin = Instant::now();
        let laid = inuit_layout::layout(&screen, case.size.0 * case.scale, case.size.1 * case.scale, &mut SingleFace(&face), scratch).expect("the screen is laid out");
        guest[1].push(begin.elapsed().as_secs_f64() * 1e6);
        let begin = Instant::now();
        let records = scratch.filled(screen.nodes.len() * 32 + 64, DrawRecord::fill([0.0; 4], [0.0; 4], 0)).expect("room for the records");
        let mut masks = ScratchMasks::new(&face, scratch).expect("room for the masks");
        let pictures = pages(screen.images, scratch);
        let mut held = Held(screen.images);
        let count = build(&screen, &laid, &mut masks, &mut held, scratch, records).expect("the records are written");
        guest[2].push(begin.elapsed().as_secs_f64() * 1e6);
        let begin = Instant::now();
        paint(&records[..count], masks.pages(), pictures, &mut Target { pixels: &mut pixels, stride: width * 4, width: width as u32, height: height as u32 });
        guest[3].push(begin.elapsed().as_secs_f64() * 1e6);
    }
    for (stage, times) in ["read", "layout", "records", "paint"].into_iter().zip(&mut guest) {
        push(stage, times);
    }

    // A whole frame of a guest, through the C interface, which starts from
    // empty working memory on every call.
    let request = RenderRequest {
        view_ir: ir.as_ptr(),
        view_ir_len: ir.len() as u32,
        context: context.as_ptr(),
        context_len: context.len() as u32,
        width: case.size.0,
        height: case.size.1,
        scale: case.scale,
        font: font.as_ptr(),
        font_len: font.len() as u32,
        font_index: index,
        scratch: arena.as_mut_ptr(),
        scratch_len: arena.len() as u32,
        pixels: pixels.as_mut_ptr(),
        stride: (width * 4) as u32,
    };
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let (_, mut times) = time(|times| {
        let started = Instant::now();
        // SAFETY: every buffer is alive and as long as its length says.
        let code = unsafe { inuit_render(&request, &mut report) };
        times.push(started.elapsed().as_secs_f64() * 1e6);
        assert_eq!(code, inuit_abi::OK, "{} render needed {} scratch bytes", case.name, report.needed);
        assert!(report.records > 0, "{} produced no draw records", case.name);
    });
    push("render", &mut times);

    // A host keeps its glyph masks from one frame to the next.
    let mut host = inuit::Host::new(font.to_vec(), index).expect("the host is made");
    host.set_folder(case.folder);
    let (_, mut times) = time(|times| {
        let started = Instant::now();
        let frame = host.frame(ir.as_bytes(), context.as_bytes(), case.size.0, case.size.1, case.scale).expect("the frame is made");
        times.push(started.elapsed().as_secs_f64() * 1e6);
        frame.records.len()
    });
    push("frame", &mut times);
    if case.name != "keycap" {
        use inuit_window::Frames;
        let mut changed: serde_json::Value = serde_json::from_str(&context).unwrap();
        if case.name == "panel" {
            changed["query"] = "f".into();
        } else {
            changed["items"][1]["label"] = "Ridge map!".into();
        }
        let changed = serde_json::to_vec(&changed).unwrap();
        let mut live = inuit::Host::new(font.to_vec(), index).unwrap();
        live.set_folder(case.folder);
        let mut screen = inuit::ScreenFrames::new(live, &source, context.as_bytes()).unwrap();
        let handle = screen.handle();
        let mut draw = || {
            let mut count = 0;
            screen.frame(case.size.0, case.size.1, case.scale, &[], &mut |s| count = s.records.len()).unwrap();
            count
        };
        let original = draw();
        assert!(handle.set_data(&changed).unwrap());
        let edited = draw();
        assert_ne!(original, edited);
        let (_, times) = time(|times| {
            let restore = times.len() % 2 == 0;
            let data = if restore { context.as_bytes() } else { &changed };
            let started = Instant::now();
            assert!(handle.set_data(data).unwrap());
            let count = draw();
            times.push(started.elapsed().as_secs_f64() * 1e6);
            assert_eq!(count, if restore { original } else { edited });
        });
        out.push(Measure { screen: case.name, stage: "changed", median: times[times.len() / 2], shortest: times[0] });
    }
    #[cfg(target_os = "macos")]
    {
        metal(&mut host, ir.as_bytes(), context.as_bytes(), case, out);
    }
}

/// Times a Metal frame in two parts: the processor's part, which gives the
/// records and the pages to the graphics processor, and the wait for the
/// graphics processor to finish. A window does not wait, because it makes the
/// next frame meanwhile.
#[cfg(target_os = "macos")]
fn metal(host: &mut inuit::Host, ir: &[u8], context: &[u8], case: &Case, out: &mut Vec<Measure>) {
    use objc2_metal::MTLCommandBuffer;

    let renderer = inuit_gpu::Renderer::new().expect("Metal draws on this machine");
    let (width, height) = ((case.size.0 * case.scale) as u32, (case.size.1 * case.scale) as u32);
    let texture = renderer.texture(width, height).expect("Metal makes a texture");
    let frame = host.frame(ir, context, case.size.0, case.size.1, case.scale).expect("the frame is made");
    let source = inuit_gpu::Source { records: frame.records, masks: &frame.pages, pictures: &frame.images, marks: &frame.marks };
    let (_, mut times) = time(|times| {
        let started = Instant::now();
        let commands = renderer.commit(&source, &texture, width, height).expect("Metal takes the screen");
        times.push(started.elapsed().as_secs_f64() * 1e6);
        commands.waitUntilCompleted();
    });
    times.sort_by(|one, other| one.total_cmp(other));
    out.push(Measure { screen: case.name, stage: "metal", median: times[times.len() / 2], shortest: times[0] });
    let (_, mut times) = time(|times| {
        let commands = renderer.commit(&source, &texture, width, height).expect("Metal takes the screen");
        let started = Instant::now();
        commands.waitUntilCompleted();
        times.push(started.elapsed().as_secs_f64() * 1e6);
    });
    times.sort_by(|one, other| one.total_cmp(other));
    out.push(Measure { screen: case.name, stage: "gpu", median: times[times.len() / 2], shortest: times[0] });
}

/// The pictures a screen's context holds.
struct Held<'a>(&'a [inuit_core::tree::Image<'a>]);

impl ImageSource for Held<'_> {
    fn image(&mut self, name: &str) -> Option<(u32, u32, u32)> {
        let (position, found) = self.0.iter().enumerate().find(|(_, held)| core::ptr::eq(held.name, name))?;
        Some((position as u32, found.width, found.height))
    }
}

/// One page for each picture a screen's context holds.
fn pages<'a>(images: &'a [inuit_core::tree::Image<'a>], scratch: &mut Scratch<'a>) -> &'a mut [RgbaPage<'a>] {
    scratch.init_with(images.len(), |at| RgbaPage { width: images[at].width, height: images[at].height, pixels: images[at].pixels }).expect("room for the pages")
}

/// Runs a stage until at least 20 runs are made and a fifth of a second has
/// passed, or 200 runs. `body` puts the time of one run, in microseconds, into
/// the list it is given and gives its result. The times come back in order.
fn time<T>(mut body: impl FnMut(&mut Vec<f64>) -> T) -> (T, Vec<f64>) {
    let mut times = Vec::new();
    let started = Instant::now();
    loop {
        let value = body(&mut times);
        if times.len() >= 20 && (times.len() >= 200 || started.elapsed().as_secs_f64() >= 0.2) {
            times.sort_by(|one, other| one.total_cmp(other));
            return (value, times);
        }
    }
}

/// The history of a folder with the measurements of this run added. A
/// revision's own measurements replace the ones it had. The file holds a list
/// of objects with `revision`, `date`, `screen`, `stage`, `median_us` and
/// `min_us`.
fn history(folder: &str, measures: &[Measure], named: Option<&str>) -> Vec<serde_json::Value> {
    let mut entries: Vec<serde_json::Value> = std::fs::read_to_string(format!("{folder}/history.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let revision = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map_or("unknown".into(), |output| String::from_utf8_lossy(&output.stdout).trim().to_string());
    let revision = named.map_or(revision, String::from);
    let date = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    entries.retain(|entry| entry["revision"] != revision.as_str());
    for measure in measures {
        entries.push(serde_json::json!({ "revision": revision, "date": date.to_string(), "screen": measure.screen, "stage": measure.stage, "median_us": measure.median, "min_us": measure.shortest }));
    }
    entries
}

/// Draws the chart of the stages of one screen, as a picture in the SVG format.
fn chart(rows: &[Measure], title: &str, note: &str) -> String {
    let order: Vec<&Measure> = STAGES.iter().filter_map(|stage| rows.iter().find(|measure| measure.stage == *stage)).collect();
    let (left, right, top, row, width) = (150usize, 110usize, 58usize, 30usize, 720usize);
    let bars = width - left - right;
    let height = top + order.len() * row + 16;
    let most = order.iter().map(|measure| measure.shortest).fold(1.0, f64::max);
    let mut svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{height}' viewBox='0 0 {width} {height}' font-family='system-ui, sans-serif' font-size='13'><title>{}</title><rect width='{width}' height='{height}' fill='#fff'/>", escape(title));
    svg += &format!("<text x='16' y='24' font-size='16' font-weight='600'>{}</text><text x='16' y='43' fill='#666'>{}</text>", escape(title), escape(note));
    for (at, measure) in order.iter().enumerate() {
        let y = top + at * row;
        let long = (measure.shortest / most * bars as f64).max(2.0) as usize;
        svg += &format!(
            "<text x='{}' y='{}' text-anchor='end' fill='#333'>{}</text><rect x='{left}' y='{y}' width='{long}' height='18' fill='{}'/><text x='{}' y='{}' fill='#333'>{}</text>",
            left - 12,
            y + 14,
            escape(measure.stage),
            colour(measure.stage),
            left + long + 8,
            y + 14,
            escape(&micros(measure.shortest))
        );
    }
    svg + "</svg>"
}

/// Draws how four stages of the companion screen changed between the first
/// revision that was measured and the latest one. The history keeps every
/// revision in between.
fn improvement(entries: &[serde_json::Value]) -> String {
    let stages = ["paint", "metal", "render", "changed"];
    let screens = ["companion"];
    let of = |stage: &str, revision: &str| {
        entries.iter().find(|entry| entry["screen"] == screens[0] && entry["stage"] == stage && entry["revision"] == revision).and_then(|entry| entry["min_us"].as_f64())
    };
    // The revisions in the order they were measured.
    let mut revisions: Vec<String> = entries.iter().filter(|entry| entry["screen"] == screens[0]).filter_map(|entry| entry["revision"].as_str()).map(String::from).collect();
    revisions.dedup();
    let (Some(first), Some(latest)) = (revisions.first().cloned(), revisions.last().cloned()) else {
        return "<svg xmlns='http://www.w3.org/2000/svg' width='720' height='60' font-family='system-ui, sans-serif' font-size='13'><text x='16' y='24'>No measurements yet.</text></svg>".into();
    };
    let ends = [first.clone(), latest.clone()];
    let (left, top, group, bar, width, height) = (70usize, 64usize, 250usize, 70usize, 1070usize, 330usize);
    let baseline = height - 66;
    let mut svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{height}' viewBox='0 0 {width} {height}' font-family='system-ui, sans-serif' font-size='13'><title>How the companion screen improved</title><rect width='{width}' height='{height}' fill='#fff'/><text x='16' y='24' font-size='16' font-weight='600'>How drawing the companion screen changed from the first revision measured to the latest</text><text x='16' y='43' fill='#666'>Shortest of at least 20 frames of the companion screen, in microseconds. Each stage is drawn to its own tallest bar.</text>");
    for (at, stage) in stages.iter().enumerate() {
        let most = ends.iter().filter_map(|revision| of(stage, revision)).fold(1.0, f64::max);
        let scale = (baseline - top) as f64 / most;
        for (which, revision) in ends.iter().enumerate() {
            let Some(value) = of(stage, revision) else { continue };
            let tall = (value * scale).max(1.0) as usize;
            let x = left + at * group + which * bar;
            svg += &format!("<rect x='{x}' y='{}' width='{}' height='{tall}' fill='{}'><title>{} {}</title></rect>", baseline - tall, bar - 6, shade(which), escape(stage), escape(&micros(value)));
            svg += &format!("<text x='{}' y='{}' text-anchor='middle' fill='#333' font-size='11'>{}</text>", x + bar / 2 - 3, baseline - tall - 5, escape(&micros(value)));
        }
        svg += &format!("<text x='{}' y='{}' text-anchor='middle'>{}</text>", left + at * group + bar - 3, baseline + 18, escape(stage));
    }
    svg += &format!("<line x1='{left}' y1='{baseline}' x2='{}' y2='{baseline}' stroke='#999'/>", left + stages.len() * group);
    for (which, revision) in ends.iter().enumerate() {
        let date = entries.iter().find(|entry| entry["revision"] == revision.as_str()).map_or(String::new(), |entry| day(entry["date"].as_str().unwrap_or("")));
        let name = if which == 0 { "first" } else { "latest" };
        svg += &format!("<rect x='{}' y='{}' width='12' height='12' fill='{}'/><text x='{}' y='{}' font-size='12'>{revision} on {date}, the {name}</text>", left + which * 420, height - 32, shade(which), left + which * 420 + 18, height - 21);
    }
    svg + "</svg>"
}

/// The day of a count of seconds since 1970, in the form 2026-12-21.
fn day(seconds: &str) -> String {
    let Ok(seconds) = seconds.parse::<u64>() else { return seconds.into() };
    let leap = |year: u64| year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let mut rest = seconds / 86_400;
    let mut year = 1970;
    while rest >= if leap(year) { 366 } else { 365 } {
        rest -= if leap(year) { 366 } else { 365 };
        year += 1;
    }
    let lengths = [31, if leap(year) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 0;
    while rest >= lengths[month] {
        rest -= lengths[month];
        month += 1;
    }
    format!("{year:04}-{:02}-{:02}", month + 1, rest + 1)
}

/// A colour for a stage: orange for a graphics processor, grey for the
/// painter of the processor, blue for the stages before it.
fn colour(stage: &str) -> &'static str {
    match stage {
        "metal" | "gpu" => "#c2552f",
        "paint" => "#5b6b7a",
        _ => "#3b6ea5",
    }
}

/// One shade per revision.
fn shade(which: usize) -> &'static str {
    ["#3b6ea5", "#9bb8d4", "#dbe6f0", "#c2552f", "#21856b"].get(which).copied().unwrap_or("#eeeeee")
}

/// A time in microseconds, with a unit a reader can compare.
fn micros(value: f64) -> String {
    if value < 1.0 { format!("{:.0} ns", value * 1000.0) }
    else if value >= 1000.0 { format!("{:.2} ms", value / 1000.0) }
    else { format!("{value:.0} µs") }
}

/// Keeps text a reader wrote out of the markup of a chart.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
