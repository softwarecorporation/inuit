//! The hosted interface in include/inuit_host.h. No state survives a call.

use std::panic::catch_unwind;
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

unsafe fn draw(r: &Request) -> Result<(Vec<u8>, Vec<u8>), String> {
    if r.version != 1 {
        return Err("unsupported host version".into());
    }
    for buffer in [&r.png, &r.tree, &r.message] {
        if buffer.capacity != 0 && buffer.data.is_null() {
            return Err("missing output buffer".into());
        }
    }
    let w = r.width * r.scale;
    let h = r.height * r.scale;
    if !(r.scale > 0.0 && w >= 1.0 && h >= 1.0 && w * h <= 67_108_864.0) {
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
    let png = inuit::png_bytes(
        frame.layout.width as u32,
        frame.layout.height as u32,
        &inuit::software(&frame),
    );
    let mut tree =
        serde_json::to_vec_pretty(&inuit::tree_json(&frame)).map_err(|e| e.to_string())?;
    tree.push(b'\n');
    Ok((png, tree))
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
    // The caller supplies a writable report, possibly uninitialized.
    let out = unsafe {
        report.write(Report::default());
        &mut *report
    };
    // A null request has no message buffer.
    let Some(r) = (unsafe { request.as_ref() }) else {
        out.code = INVALID;
        return INVALID;
    };
    // Input slices and writes obey the caller's contract above.
    let result =
        catch_unwind(|| unsafe { draw(r) }).unwrap_or_else(|_| Err("renderer panicked".into()));
    let message = match result {
        Ok((png, tree)) => {
            out.png_len = png.len();
            out.tree_len = tree.len();
            if png.len() <= r.png.capacity && tree.len() <= r.tree.capacity {
                // Both buffers fit. Never publish a partial pair.
                unsafe {
                    r.png.write(&png);
                    r.tree.write(&tree);
                }
                return 0;
            }
            out.code = NO_ROOM;
            "not enough room for the PNG or tree".to_owned()
        }
        Err(reason) => {
            out.code = INVALID;
            reason
        }
    };
    out.message_len = message.len();
    // A short message buffer receives only the bytes that fit.
    unsafe { r.message.write(message.as_bytes()) };
    out.code
}

#[cfg(test)]
mod tests;
