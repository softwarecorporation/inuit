//! The hosted interface in include/inuit_host.h. No state survives a call.

use inuit::{Input, Key};
use serde_json::Value;
use std::cell::RefCell;
use std::panic::catch_unwind;
use std::rc::Rc;
use std::str::from_utf8;

const INVALID: u32 = 1;
const NO_ROOM: u32 = 4;

#[repr(C)]
#[derive(Default)]
struct Bytes {
    data: *const u8,
    len: usize,
}

#[repr(C)]
#[derive(Default)]
struct Font {
    bytes: Bytes,
    index: u32,
}

#[repr(C)]
#[derive(Default)]
struct Buffer {
    data: *mut u8,
    capacity: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct Request {
    version: u32,
    kind: u32,
    screen: Bytes,
    context: Bytes,
    folder: Bytes,
    fonts: [Font; 4],
    width: f32,
    height: f32,
    scale: f32,
    png: Buffer,
    tree: Buffer,
    message: Buffer,
}

#[repr(C)]
#[derive(Default)]
pub struct Report {
    code: u32,
    png_len: usize,
    tree_len: usize,
    message_len: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct ReplayRequest {
    frame: Request,
    steps: Bytes,
    events: Buffer,
}

#[repr(C)]
#[derive(Default)]
pub struct ReplayReport {
    frame: Report,
    events_len: usize,
}

impl Bytes {
    unsafe fn read(&self) -> Result<&[u8], String> {
        if self.len == 0 {
            return Ok(&[]);
        }
        if self.data.is_null() || self.len > isize::MAX as usize {
            return Err("invalid input buffer".into());
        }
        // The caller keeps this range readable and unchanged through the call.
        Ok(unsafe { std::slice::from_raw_parts(self.data, self.len) })
    }
}

impl Buffer {
    unsafe fn write(&self, bytes: &[u8]) {
        let count = bytes.len().min(self.capacity);
        if count != 0 && !self.data.is_null() {
            // The caller lends a distinct writable allocation of capacity bytes.
            unsafe { self.data.copy_from_nonoverlapping(bytes.as_ptr(), count) };
        }
    }
}

fn step(value: Value, scale: f32) -> Result<Input, String> {
    let Value::Object(mut fields) = value else {
        return Err("expected an input object".into());
    };
    if fields.len() == 2 {
        let point = |name: &str| fields.get(name)?.as_f64().map(|n| n as f32 * scale);
        if let (Some(x), Some(y)) = (point("x"), point("y"))
            && x.is_finite()
            && y.is_finite()
        {
            return Ok(Input::Tap(x, y));
        }
    } else if fields.len() == 1 {
        if let Some(Value::String(text)) = fields.remove("type") {
            return Ok(Input::Text(text));
        }
        if let Some(Value::String(name)) = fields.remove("press") {
            return Ok(Input::Key(match name.as_str() {
                "tab" => Key::Tab,
                "shift+tab" => Key::BackTab,
                "enter" => Key::Enter,
                "escape" => Key::Escape,
                "up" => Key::Up,
                "down" => Key::Down,
                "backspace" => Key::Backspace,
                "delete" => Key::Delete,
                "cmd+a" => Key::SelectAll,
                "space" => return Ok(Input::Text(" ".into())),
                _ => return Err(format!("unsupported key `{name}`")),
            }));
        }
    }
    Err("expected finite x and y, press or type".into())
}

struct Output {
    png: Vec<u8>,
    tree: Vec<u8>,
    events: Vec<u8>,
}

unsafe fn draw(r: &Request, steps: Option<&Bytes>, events: &Buffer) -> Result<Output, String> {
    if r.version != 1 {
        return Err("unsupported host version".into());
    }
    for buffer in [&r.png, &r.tree, &r.message, events] {
        if buffer.capacity != 0 && buffer.data.is_null() {
            return Err("missing output buffer".into());
        }
    }
    if !inuit::valid_size(r.width, r.height, r.scale) {
        return Err("invalid screen dimensions or scale".into());
    }

    // Each input is borrowed only for this call, including all faces in the atlas.
    let (screen, context, folder, sans, bold, mono, fallback) = unsafe {
        (
            r.screen.read()?,
            r.context.read()?,
            r.folder.read()?,
            r.fonts[0].bytes.read()?,
            r.fonts[1].bytes.read()?,
            r.fonts[2].bytes.read()?,
            r.fonts[3].bytes.read()?,
        )
    };
    let folder = from_utf8(folder).map_err(|e| e.to_string())?;
    if !serde_json::from_slice::<serde_json::Value>(context)
        .map_err(|e| e.to_string())?
        .is_object()
    {
        return Err("context must be a JSON object".into());
    }
    let lowered;
    let ir = match r.kind {
        0 => {
            let source = from_utf8(screen).map_err(|e| e.to_string())?;
            lowered = inuit_crepus::lower_for_inuit(source).map_err(|e| e.to_string())?;
            lowered.as_bytes()
        }
        1 => screen,
        _ => return Err("unknown screen kind".into()),
    };
    if let Some(steps) = steps {
        let steps: Vec<Value> =
            serde_json::from_slice(unsafe { steps.read()? }).map_err(|e| e.to_string())?;
        // ScreenFrames owns its host. Only replay needs copies of the caller's fonts.
        let (font, index) = if sans.is_empty() {
            inuit::system_font()?
        } else {
            (sans.to_vec(), r.fonts[0].index)
        };
        let mut host = inuit::Host::new(font, index)?;
        if !bold.is_empty() {
            host.set_bold_font(bold.to_vec(), r.fonts[1].index)?;
        }
        if !mono.is_empty() {
            host.set_mono_font(mono.to_vec(), r.fonts[2].index)?;
        }
        if !fallback.is_empty() {
            host.add_fallback(fallback.to_vec(), r.fonts[3].index)?;
        }
        host.set_folder(folder);
        let screen = inuit::ScreenFrames::from_ir(host, ir.to_vec(), context)?;
        return replay(r, screen, steps);
    }
    let system;
    let mut host = if sans.is_empty() {
        system = inuit::system_font()?;
        inuit::BorrowedHost::from_font(&system.0, system.1)?
    } else {
        inuit::BorrowedHost::from_font(sans, r.fonts[0].index)?
    };
    if !bold.is_empty() {
        host.borrow_bold_font(bold, r.fonts[1].index)?;
    }
    if !mono.is_empty() {
        host.borrow_mono_font(mono, r.fonts[2].index)?;
    }
    if !fallback.is_empty() {
        host.borrow_fallback(fallback, r.fonts[3].index)?;
    }
    host.set_folder(folder);
    let frame = host
        .frame(ir, context, r.width, r.height, r.scale)
        .map_err(|e| e.to_string())?;
    encode(&frame, Vec::new())
}

fn replay(
    r: &Request,
    screen: inuit::ScreenFrames,
    mut steps: Vec<Value>,
) -> Result<Output, String> {
    let lines = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&lines);
    let mut screen = screen.on_event(move |line| {
        let mut bytes = sink.borrow_mut();
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    });
    // Each step sees the previous layout. Only the last needs a PNG and tree.
    let last = steps.pop();
    for value in steps {
        screen.show(
            &[step(value, r.scale)?],
            r.width,
            r.height,
            r.scale,
            &mut |_| {},
        )?;
    }
    let input = last.map(|v| step(v, r.scale)).transpose()?;
    let mut result = Err("missing frame".to_owned());
    screen.show(input.as_slice(), r.width, r.height, r.scale, &mut |frame| {
        result = encode(frame, lines.take());
    })?;
    result
}

fn encode(frame: &inuit::Frame<'_>, events: Vec<u8>) -> Result<Output, String> {
    let png = inuit::png_bytes(
        frame.layout.width as u32,
        frame.layout.height as u32,
        &inuit::software(frame),
    );
    let mut tree =
        serde_json::to_vec_pretty(&inuit::tree_json(frame)).map_err(|e| e.to_string())?;
    tree.push(b'\n');
    Ok(Output { png, tree, events })
}

/// Draws one screen, returning the same code as the report.
///
/// # Safety
/// Non-null pointers must be aligned and valid for their declared sizes. The
/// request and inputs must remain initialized and immutable. The report and
/// outputs must be writable, mutually disjoint and separate from all inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_host_render(request: *const Request, report: *mut Report) -> u32 {
    if report.is_null() {
        return INVALID;
    }
    let out = unsafe { run(request.as_ref(), None, &Buffer::default()) };
    let code = out.frame.code;
    unsafe { report.write(out.frame) };
    code
}

/// Replays a list of inputs and returns the final frame and all event lines.
///
/// # Safety
/// The same requirements as [`inuit_host_render`] apply to the whole request
/// and report, including the steps input and the events output.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_host_replay(
    request: *const ReplayRequest,
    report: *mut ReplayReport,
) -> u32 {
    if report.is_null() {
        return INVALID;
    }
    let out = match unsafe { request.as_ref() } {
        Some(r) => unsafe { run(Some(&r.frame), Some(&r.steps), &r.events) },
        None => unsafe { run(None, None, &Buffer::default()) },
    };
    let code = out.frame.code;
    unsafe { report.write(out) };
    code
}

unsafe fn run(request: Option<&Request>, steps: Option<&Bytes>, events: &Buffer) -> ReplayReport {
    let mut report = ReplayReport::default();
    let out = &mut report.frame;
    let Some(r) = request else {
        out.code = INVALID;
        return report;
    };
    // Input slices and writes obey the caller's contract above.
    let result = catch_unwind(|| unsafe { draw(r, steps, events) })
        .unwrap_or_else(|_| Err("renderer panicked".into()));
    let message = match result {
        Ok(Output {
            png,
            tree,
            events: lines,
        }) => {
            out.png_len = png.len();
            out.tree_len = tree.len();
            report.events_len = lines.len();
            if png.len() <= r.png.capacity
                && tree.len() <= r.tree.capacity
                && lines.len() <= events.capacity
            {
                unsafe {
                    r.png.write(&png);
                    r.tree.write(&tree);
                    events.write(&lines);
                }
                return report;
            }
            out.code = NO_ROOM;
            if lines.len() > events.capacity {
                "not enough room for the events".to_owned()
            } else {
                "not enough room for the PNG or tree".to_owned()
            }
        }
        Err(reason) => {
            out.code = INVALID;
            reason
        }
    };
    out.message_len = message.len();
    // A short message buffer receives only the bytes that fit.
    unsafe { r.message.write(message.as_bytes()) };
    report
}

#[cfg(test)]
mod tests;
