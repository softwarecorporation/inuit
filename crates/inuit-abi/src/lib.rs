//! A narrow C interface over the core of Inuit.
//!
//! A guest that is not written in Rust, such as Inauguration's, calls one
//! function, [`inuit_render`]. It reads a screen from View IR, lays it out,
//! draws it with the processor and fills the pixel buffer the caller owns. The
//! caller gives every buffer: the two documents, the font, the working memory
//! and the pixels. Nothing is allocated.
//!
//! The function follows the rules of the core: it returns a code instead of
//! failing, and it says which node it refused and how much working memory it
//! needed. It does not unwind.
//!
//! All pointers are raw, so this is the one crate of the core with `unsafe`.
//! Each unsafe block checks a pointer before it is followed.

#![no_std]
// The pointers of a C interface are raw, so this is the one crate of the core
// with `unsafe`. Every block checks its pointer first.
#![allow(unsafe_code)]
#![warn(clippy::indexing_slicing, clippy::unwrap_used)]

use inuit_core::scratch::{Full, Scratch};
use inuit_core::tree::{ReadError, ROOT};
use inuit_core::read_view_ir;
use inuit_layout::layout;
use inuit_scene::{build, DrawRecord, ImageSource};
use inuit_text::RgbaPage;
use inuit_soft::{paint, Target};
use inuit_text::{Face, FontError, ScratchMasks, SingleFace};

/// The call succeeded.
pub const OK: u32 = 0;
/// A pointer was null or a length was impossible.
pub const INVALID: u32 = 1;
/// The View IR or its context is not valid JSON, or is written for another
/// version.
pub const BAD_DOCUMENT: u32 = 2;
/// A node is of a kind Inuit does not draw, or binds with an expression that
/// is not a plain name.
pub const UNSUPPORTED: u32 = 3;
/// The working memory was too small. `needed` says how many bytes it needed.
pub const NO_ROOM: u32 = 4;
/// The font could not be read.
pub const BAD_FONT: u32 = 5;


/// What the caller gives to [`inuit_render`].
///
/// The structure has the layout of a C structure. Every length is in bytes and
/// every size is in points, except `scale`, which is device pixels per point.
#[repr(C)]
pub struct RenderRequest {
    /// The View IR, as JSON.
    pub view_ir: *const u8,
    pub view_ir_len: u32,
    /// The JSON object that binds the View IR. It may be null for none.
    pub context: *const u8,
    pub context_len: u32,
    /// The size of the screen, in points.
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    /// A TrueType or OpenType font file, and the face of it to draw with.
    pub font: *const u8,
    pub font_len: u32,
    pub font_index: u32,
    /// Working memory. The screen, its layout and the glyph masks live here
    /// for as long as the pixels are wanted.
    pub scratch: *mut u8,
    pub scratch_len: u32,
    /// The pixels, and the bytes from the start of one row to the start of the
    /// next. A pixel is blue, green, red and an unused byte.
    pub pixels: *mut u8,
    pub stride: u32,
}

/// What [`inuit_render`] reports back.
#[repr(C)]
pub struct RenderReport {
    /// The code of the result, as [`OK`] or one of the errors.
    pub code: u32,
    /// The position in the screen of the node that was refused, when one was.
    pub node: u32,
    /// How many bytes of working memory the call needed, when the code is
    /// [`NO_ROOM`].
    pub needed: u32,
    /// How many drawing records the screen has.
    pub records: u32,
    /// How many warnings the screen and its layout have.
    pub warnings: u32,
}

/// Reads a screen, lays it out and draws it with the processor.
///
/// # Safety
///
/// `request` must point to a [`RenderRequest`] whose buffers are valid for
/// their lengths, and `report` must point to writable memory. The buffers must
/// not overlap. The caller keeps them alive until the call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_render(request: *const RenderRequest, report: *mut RenderReport) -> u32 {
    // SAFETY: the caller promises that both pointers are valid, as the
    // function's contract says.
    let (Some(request), Some(report)) = (unsafe { request.as_ref() }, unsafe { report.as_mut() }) else {
        return INVALID;
    };
    *report = RenderReport { code: OK, node: 0, needed: 0, records: 0, warnings: 0 };
    let code = match render(request, report) {
        Ok(()) => OK,
        Err(code) => code,
    };
    report.code = code;
    code
}

/// The work of [`inuit_render`], on a borrowed request.
fn render(request: &RenderRequest, report: &mut RenderReport) -> Result<(), u32> {
    let view_ir = bytes(request.view_ir, request.view_ir_len)?;
    let context = if request.context.is_null() {
        None
    } else {
        Some(bytes(request.context, request.context_len)?)
    };
    let font = bytes(request.font, request.font_len)?;
    if !(request.scale > 0.0 && request.scale <= inuit_core::tree::MAX_SCALE && request.width > 0.0 && request.height > 0.0) {
        return Err(INVALID);
    }
    let width = request.width * request.scale;
    let height = request.height * request.scale;
    let stride = request.stride as usize;
    if stride < width as usize * 4 || request.pixels.is_null() || request.scratch.is_null() {
        return Err(INVALID);
    }
    // SAFETY: the caller promises that the pixel buffer holds `stride` bytes
    // for every row and that the working memory holds its length.
    let (pixels, working) = unsafe {
        (
            core::slice::from_raw_parts_mut(request.pixels, stride * height as usize),
            core::slice::from_raw_parts_mut(request.scratch, request.scratch_len as usize),
        )
    };
    let scratch = &mut Scratch::new(working);
    let screen = match read_view_ir(view_ir, context, request.scale, scratch) {
        Ok(screen) => screen,
        Err(error) => return Err(refused(error, report)),
    };
    let face = match Face::new(font, request.font_index, 400) {
        Ok(face) => face,
        Err(FontError::BadFont) => return Err(BAD_FONT),
    };
    let laid = match layout(&screen, width, height, &mut SingleFace(&face), scratch) {
        Ok(laid) => laid,
        Err(full) => return Err(no_room(full, report)),
    };
    // Room for the drawing records: a screen needs one for each box and one for
    // each glyph, and 32 for every node is more than any screen uses.
    let records = match scratch.alloc_slice::<DrawRecord>(screen.nodes.len() * 32 + 64) {
        Ok(records) => records,
        Err(full) => return Err(no_room(full, report)),
    };
    let mut masks = match ScratchMasks::new(&face, scratch) {
        Ok(masks) => masks,
        Err(full) => return Err(no_room(full, report)),
    };
    let pages = pages(screen.images, scratch)?;
    let mut pictures = Held(screen.images);
    let count = match build(&screen, &laid, &mut masks, &mut pictures, scratch, records) {
        Ok(count) => count,
        Err(full) => return Err(no_room(full, report)),
    };
    paint(
        &records[..count],
        masks.pages(),
        pages,
        &mut Target { pixels, stride, width: width as u32, height: height as u32 },
    );
    report.records = count as u32;
    report.warnings = (screen.warnings.len() + laid.warnings.len()) as u32;
    Ok(())
}

/// One page for each picture the context holds. No file can be read inside a
/// guest.
fn pages<'a>(images: &'a [inuit_core::tree::Image<'a>], scratch: &mut Scratch<'a>) -> Result<&'a mut [RgbaPage<'a>], u32> {
    let pages = scratch.alloc_slice::<RgbaPage<'_>>(images.len()).map_err(|full| no_room(full, &mut RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 }))?;
    for (page, held) in pages.iter_mut().zip(images) {
        *page = RgbaPage { width: held.width, height: held.height, pixels: held.pixels };
    }
    Ok(pages)
}

/// Names the pictures the context holds by their position.
struct Held<'a>(&'a [inuit_core::tree::Image<'a>]);

impl ImageSource for Held<'_> {
    fn image(&mut self, name: &str) -> Option<(u32, u32, u32)> {
        let (position, found) = self.0.iter().enumerate().find(|(_, held)| held.name == name)?;
        Some((position as u32, found.width, found.height))
    }
}

/// The bytes at a pointer, after checking that they can be read.
fn bytes(pointer: *const u8, len: u32) -> Result<&'static [u8], u32> {
    if pointer.is_null() {
        return Err(INVALID);
    }
    // SAFETY: the caller promises that `len` bytes at the pointer can be read
    // for the length of the call. The lifetime is shortened by the caller of
    // this function, which never keeps the slice.
    Ok(unsafe { core::slice::from_raw_parts(pointer, len as usize) })
}

/// Names the node that a refused screen stops at.
fn refused(error: ReadError, report: &mut RenderReport) -> u32 {
    report.node = match error {
        ReadError::NoKind { at }
        | ReadError::UnknownKind { at, .. }
        | ReadError::BadField { at, .. }
        | ReadError::UnsupportedExpression { at, .. } => at,
        _ => ROOT,
    };
    match error {
        ReadError::UnknownKind { .. } | ReadError::UnsupportedExpression { .. } => UNSUPPORTED,
        ReadError::Scratch(full) | ReadError::Json(inuit_core::json::JsonError::Full(full)) => no_room(full, report),
        ReadError::NoRoot => ROOT_CODE,
        _ => BAD_DOCUMENT,
    }
}

/// A code that says no root node was read.
const ROOT_CODE: u32 = BAD_DOCUMENT;

/// Reports how much working memory a call needed.
fn no_room(full: Full, report: &mut RenderReport) -> u32 {
    report.needed = full.needed.min(u32::MAX as usize) as u32;
    NO_ROOM
}
