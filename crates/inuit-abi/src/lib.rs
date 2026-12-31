//! A narrow C interface over the core of Inuit.
//!
//! A guest that is not written in Rust, such as Inauguration's, calls
//! [`inuit_render`]. It reads a screen from View IR, lays it out, draws it with
//! the processor and fills the pixel buffer the caller owns. The caller gives
//! every buffer: the two documents, the font, the working memory and the
//! pixels. Nothing is allocated.
//!
//! [`inuit_render_cached`] also takes a [`RenderCache`]. It can leave a
//! matching frame in place before reading the screen, reuse unchanged subtrees
//! and redraw only the area that changed over a zero background.
//!
//! Two more functions let a guest draw with a device of its own.
//! [`inuit_export_scene`] reads and lays a screen out as [`inuit_render`] does
//! and then describes the scene it built: the drawing records, and each page
//! of glyph masks and of pictures. Every offset counts from the start of the
//! working memory, so no pointer crosses the interface. [`inuit_paint`] draws
//! any list of records with the processor, with pages the caller describes the
//! same way, so a guest can paint what its device cannot draw.
//!
//! The functions follow the rules of the core: each returns a code instead of
//! failing, and says which node it refused and how much working memory it
//! needed. Nothing unwinds.
//!
//! The guest keeps the state of the fields it draws, and edits their text with
//! [`inuit_edit`], which changes the text of one field as the keyboard would.
//! The caret and the selection reach the screen through the context, as
//! [`inuit_core::tree::Caret`] says, so [`inuit_render`] takes nothing more.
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

use inuit_core::edit::{delete_grapheme, grapheme_boundary, insert, move_grapheme, select_all, Field, Move};
use inuit_core::scratch::{Full, Scratch};
use inuit_core::tree::{ReadError, Selection, ROOT};
use inuit_core::read_view_ir;
use inuit_layout::layout;
use inuit_scene::{build, record_buffer, DrawRecord, ImageSource};
use inuit_soft::{paint_with_scratch, scratch_bytes, PageSource, Target};
use inuit_text::{Face, FontError, MaskPage, RgbaPage, ScratchMasks, SingleFace, TextLayout, TextMeasurer};

mod cache;
pub use cache::{inuit_render_cached, RenderCache};
mod controls;
pub use controls::*;
mod keys;
pub use keys::*;

/// The call succeeded.
pub const OK: u32 = 0;
/// A pointer was null or a length was impossible.
pub const INVALID: u32 = 1;
/// The View IR or its context is not valid JSON, or is written for another
/// version.
pub const BAD_DOCUMENT: u32 = 2;
/// A node is of a kind Inuit does not draw, or binds with an expression that
/// is not a plain path. A page of a format Inuit does not know.
pub const UNSUPPORTED: u32 = 3;
/// The working memory was too small. `needed` says how many bytes it needed.
pub const NO_ROOM: u32 = 4;
/// The font could not be read.
pub const BAD_FONT: u32 = 5;

/// The version of the layout of [`SceneExport`] and [`PageExport`].
pub const SCENE_VERSION: u32 = 1;
/// Same descriptor, with an effect table at the end of the record span.
pub const EFFECT_SCENE_VERSION: u32 = 2;
/// The table includes rounded clip chains, indexed by the high bits of word zero.
pub const CLIP_SCENE_VERSION: u32 = 3;
/// Isolated groups in the draw stream.
pub const GROUP_SCENE_VERSION: u32 = 4;
/// Groups carrying an absolute inverse map.
pub const TRANSFORM_SCENE_VERSION: u32 = 5;
/// Perspective meshes with triangle slots in the shared table.
pub const MESH_SCENE_VERSION: u32 = 6;
/// The format of a page of glyph masks: one byte of coverage for each pixel.
pub const MASK: u32 = 1;
/// The format of a page of a picture: red, green, blue and alpha for each pixel.
pub const PICTURE: u32 = 2;

/// What the caller gives to [`inuit_render`] and to [`inuit_export_scene`].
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
    /// Working memory. The screen, its layout, the glyph masks and the scene
    /// live here for as long as they are wanted.
    pub scratch: *mut u8,
    pub scratch_len: u32,
    /// The pixels, and the bytes from the start of one row to the start of the
    /// next. A pixel is blue, green, red and an unused byte.
    pub pixels: *mut u8,
    pub stride: u32,
}

/// What [`inuit_render`] reports back.
#[repr(C)]
#[derive(Default)]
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

/// What [`inuit_edit`] is asked to do.
pub mod edit {
    /// Put text in place of the selection, or at the caret when nothing is
    /// selected.
    pub const INSERT: u32 = 1;
    /// Remove the selection, or when nothing is selected the grapheme before
    /// the caret.
    pub const DELETE_BACKWARD: u32 = 2;
    /// Remove the selection, or when nothing is selected the grapheme at the
    /// caret.
    pub const DELETE_FORWARD: u32 = 3;
    /// Move the caret one grapheme back in logical order.
    pub const MOVE_BACKWARD: u32 = 4;
    /// Move the caret one grapheme forward in logical order.
    pub const MOVE_FORWARD: u32 = 5;
    /// Move the caret to the start of the text.
    pub const MOVE_TO_START: u32 = 6;
    /// Move the caret to the end of the text.
    pub const MOVE_TO_END: u32 = 7;
    /// Select all the text.
    pub const SELECT_ALL: u32 = 8;
}

/// What the caller gives to [`inuit_edit`].
///
/// The structure has the layout of a C structure. Every length is in bytes, and
/// every position is a UTF-8 byte offset rounded down to a grapheme boundary.
#[repr(C)]
pub struct EditRequest {
    /// The text of the field, as UTF-8, and how many bytes it is.
    pub text: *const u8,
    pub text_len: u32,
    /// The caret and the anchor of the selection.
    pub caret: u32,
    pub anchor: u32,
    /// One of the operations of [`edit`].
    pub op: u32,
    /// For [`edit::INSERT`], the text to put in, as UTF-8, and how many bytes
    /// it is. It is not read for any other operation.
    pub inserted: *const u8,
    pub inserted_len: u32,
    /// For a move: 1 keeps the anchor where it is, as Shift does, so that the
    /// selection grows; 0 moves the anchor with the caret.
    pub extend: u32,
    /// Room for the new text, and how many bytes of room there are. The new text
    /// is written to the start of it when it all fits; the call also uses this
    /// room as its working memory.
    pub out: *mut u8,
    pub out_len: u32,
}

/// What [`inuit_edit`] reports back.
#[repr(C)]
pub struct EditReport {
    /// The code of the result, as [`OK`] or one of the errors.
    pub code: u32,
    /// How many bytes the new text takes. When the code is [`NO_ROOM`], this is
    /// the room the call needs: the caller gives so much and calls again.
    pub needed: u32,
    /// The caret and the anchor after the edit, as byte offsets in the new text.
    pub caret: u32,
    pub anchor: u32,
}

/// Changes the text of one field as the keyboard would, and writes the new
/// text to the caller's buffer.
///
/// Nothing is allocated: the caller's `out` is the working memory as well as
/// where the new text goes. A call that has too little room reports [`NO_ROOM`]
/// and how much it needs, and writes nothing.
///
/// # Safety
///
/// `request` must point to an [`EditRequest`] whose buffers are valid for
/// their lengths, and `report` must point to writable memory. `out` must not
/// overlap `text` or `inserted`. The caller keeps them alive until the call
/// returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_edit(request: *const EditRequest, report: *mut EditReport) -> u32 {
    #[cfg(all(target_pointer_width = "64", target_endian = "little"))]
    if let Some(edit) = inuit_inaug::edit() {
        // SAFETY: the binding accepts the same C buffers, including null
        // requests and reports. Its pointer offsets and packed report require this ABI.
        return unsafe { (edit.entry)(request.cast(), report.cast()) };
    }
    // SAFETY: the caller promises that both pointers are valid, as the
    // function's contract says.
    let (Some(request), Some(report)) = (unsafe { request.as_ref() }, unsafe { report.as_mut() }) else {
        return INVALID;
    };
    *report = EditReport { code: OK, needed: 0, caret: 0, anchor: 0 };
    let code = match run_edit(request, report) {
        Ok(()) => OK,
        Err(code) => code,
    };
    report.code = code;
    code
}

/// The work of [`inuit_edit`], on a borrowed request.
fn run_edit(request: &EditRequest, report: &mut EditReport) -> Result<(), u32> {
    // The text and the inserted text together must fit in what `needed` can
    // name. Two spans whose lengths together are above it are refused before
    // either is read.
    if request.op == edit::INSERT
        && u64::from(request.text_len) + u64::from(request.inserted_len) > u64::from(u32::MAX)
    {
        return Err(INVALID);
    }
    let text = core::str::from_utf8(bytes(request.text, request.text_len)?).map_err(|_| INVALID)?;
    let field = Field { text, selection: Selection { caret: request.caret as usize, anchor: request.anchor as usize } };
    // A move changes no text, and so writes the text out as it is. An edit
    // takes at most the text and the inserted text together.
    let (inserted, room) = if request.op == edit::INSERT {
        let inserted = core::str::from_utf8(bytes(request.inserted, request.inserted_len)?).map_err(|_| INVALID)?;
        (inserted, text.len() + inserted.len())
    } else {
        ("", text.len())
    };
    if (request.out_len as usize) < room || request.out.is_null() {
        report.needed = room as u32;
        return Err(NO_ROOM);
    }
    // A move changes no text, so the text is written out as it is and the
    // caret is moved.
    let to = match request.op {
        edit::MOVE_BACKWARD => Some(Move::Backward),
        edit::MOVE_FORWARD => Some(Move::Forward),
        edit::MOVE_TO_START => Some(Move::Start),
        edit::MOVE_TO_END => Some(Move::End),
        _ => None,
    };
    if request.extend > 1 {
        return Err(INVALID);
    }
    let after = if let Some(to) = to {
        move_grapheme(&field, to, request.extend == 1)
    } else if request.op == edit::SELECT_ALL {
        select_all(&field)
    } else {
        // SAFETY: the caller promises that `out` holds `out_len` bytes, and it
        // has at least `room` bytes, which is all the edit writes.
        let out = unsafe { core::slice::from_raw_parts_mut(request.out, request.out_len as usize) };
        let scratch = &mut Scratch::new(out);
        let edited = match request.op {
            edit::INSERT => {
                let selection = Selection {
                    caret: grapheme_boundary(text, field.selection.caret),
                    anchor: grapheme_boundary(text, field.selection.anchor),
                };
                insert(&Field { text, selection }, inserted, scratch).map(|after| {
                    // A commit can join the following text, e.g. a ZWJ between emoji.
                    if grapheme_boundary(after.text, after.selection.caret) == after.selection.caret {
                        after
                    } else {
                        move_grapheme(&after, Move::Forward, false)
                    }
                })
            }
            edit::DELETE_BACKWARD => delete_grapheme(&field, true, scratch),
            edit::DELETE_FORWARD => delete_grapheme(&field, false, scratch),
            _ => return Err(INVALID),
        };
        let after = match edited {
            Ok(after) => after,
            Err(full) => {
                // The room was enough for any edit, so this cannot happen; the
                // code says how much was wanted all the same.
                report.needed = full.needed.min(u32::MAX as usize) as u32;
                return Err(NO_ROOM);
            }
        };
        // The new text is at the start of `out`, where the edit wrote it.
        report.needed = after.text.len() as u32;
        report.caret = after.selection.caret as u32;
        report.anchor = after.selection.anchor as u32;
        return Ok(());
    };
    // SAFETY: as above: the caller's `out` has room for the text, which is
    // unchanged.
    let out = unsafe { core::slice::from_raw_parts_mut(request.out, request.out_len as usize) };
    out[..after.text.len()].copy_from_slice(after.text.as_bytes());
    report.needed = after.text.len() as u32;
    report.caret = after.selection.caret as u32;
    report.anchor = after.selection.anchor as u32;
    Ok(())
}

/// The scene of a screen, as [`inuit_export_scene`] describes it.
///
/// The structure has the layout of a C structure, of 68 bytes. Every offset is
/// in bytes from the start of the working memory the call was given, and
/// nothing outside that memory is named. Lengths are in device pixels: the
/// origin of the screen is its top left corner, and y grows downwards.
///
/// A record is 64 bytes, and its fields are numbers a device can read in the
/// order `op`, `color`, `rect`, `clip`, `detail`, `extra` and `border`. The
/// records are drawn in that order, each over what is already there, and
/// nothing of a record is drawn outside its clip. A colour is `0xRRGGBBAA`
/// with alpha that is not multiplied in. A rectangle has rounded corners whose
/// radii are in `detail`; a blit copies a page of masks and colours it with
/// `color`; a picture is copied out of a page of pictures.
///
/// The scene is valid until the working memory is used again. The caller must
/// not write to that memory in between.
#[repr(C)]
pub struct SceneExport {
    /// The size of this structure in bytes.
    pub size: u32,
    /// [`SCENE_VERSION`], [`EFFECT_SCENE_VERSION`], [`CLIP_SCENE_VERSION`],
    /// [`GROUP_SCENE_VERSION`], [`TRANSFORM_SCENE_VERSION`] or [`MESH_SCENE_VERSION`].
    pub version: u32,
    /// The code of the result, as [`OK`] or one of the errors.
    pub code: u32,
    /// The position in the screen of the node that was refused, when one was.
    pub node: u32,
    /// How many bytes of working memory the call needed, when the code is
    /// [`NO_ROOM`].
    pub needed: u32,
    /// The size of the screen, in device pixels.
    pub width: u32,
    pub height: u32,
    /// Device pixels per point.
    pub scale: f32,
    /// How many records there are, and where the first one is.
    pub records: u32,
    pub record_offset: u32,
    /// The size of one record: 64 bytes.
    pub record_size: u32,
    /// How many pages of glyph masks there are, and how many of pictures.
    pub masks: u32,
    pub pictures: u32,
    /// Where the first page description is. The masks come first, then the
    /// pictures.
    pub page_offset: u32,
    /// The size of one page description: 32 bytes.
    pub page_size: u32,
    /// How many bytes of the working memory the scene used, from its start to
    /// its farthest byte.
    pub used: u32,
    /// How many warnings the screen and its layout have.
    pub warnings: u32,
}

/// One page of a scene, as [`inuit_export_scene`] describes it and
/// [`inuit_paint`] reads it.
#[derive(Default, Clone, Copy)]
#[repr(C)]
pub struct PageExport {
    /// [`MASK`] for a page of glyph masks, or [`PICTURE`] for a page of a picture.
    pub format: u32,
    /// The size of the page, in pixels.
    pub width: u32,
    pub height: u32,
    /// The bytes from the start of one row to the start of the next.
    pub stride: u32,
    /// Where the first row starts, in bytes from the start of the memory the
    /// offsets count from.
    pub offset: u32,
    /// How many bytes the rows of the page take, from `offset`.
    pub length: u32,
    /// Not used. It is zero.
    pub reserved: u32,
    /// Not used. It is zero.
    pub reserved_again: u32,
}

/// What the caller gives to [`inuit_paint`]: a list of records and the pages
/// they copy, in the shape [`SceneExport`] describes.
#[repr(C)]
pub struct PaintRequest {
    /// Where the records are: 64 bytes each, and `records_len` bytes in all.
    pub records: *const u8,
    pub records_len: u32,
    /// The page descriptions: 32 bytes each, the masks first and then the
    /// pictures. It may be null when there are no pages.
    pub pages: *const PageExport,
    /// How many of the descriptions are of glyph masks, and how many are of
    /// pictures.
    pub masks: u32,
    pub pictures: u32,
    /// The bytes the offsets of the page descriptions count from.
    pub base: *const u8,
    pub base_len: u32,
    /// The pixels, and the bytes from the start of one row to the start of the
    /// next. A pixel is blue, green, red and an unused byte.
    pub pixels: *mut u8,
    pub stride: u32,
    /// The size of the picture, in pixels.
    pub width: u32,
    pub height: u32,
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
    *report = RenderReport { code: INVALID, node: 0, needed: 0, records: 0, warnings: 0 };
    // The size is read before any count is made from it.
    let Some((width, _)) = size_of(request) else { return INVALID };
    let stride = request.stride as usize;
    if request.pixels.is_null() || stride < width * 4 {
        return INVALID;
    }
    let code = match prepare(request, report, |scratch, scene, report| {
        let work = paint_storage(scratch, scene.records).map_err(|e| no_room(e, report))?;
        paint_scene(request, scene, stride, work).map_err(|e| no_room(e, report))?;
        Ok(scene.records.len())
    }) {
        Ok(count) => {
            report.records = count as u32;
            OK
        }
        Err(code) => code,
    };
    report.code = code;
    code
}

/// Reads a screen, lays it out, and describes the scene it builds.
///
/// The working memory gets the scene and the descriptions of its pages. It
/// does not get pixels, and `pixels` and `stride` of the request are not read.
///
/// # Safety
///
/// `request` must point to a [`RenderRequest`] whose buffers are valid for
/// their lengths, and `export` must point to writable memory. The caller
/// keeps the working memory as it is until it has finished with the scene.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_export_scene(request: *const RenderRequest, export: *mut SceneExport) -> u32 {
    // SAFETY: the caller promises that both pointers are valid, as the
    // function's contract says.
    let (Some(request), Some(export)) = (unsafe { request.as_ref() }, unsafe { export.as_mut() }) else {
        return INVALID;
    };
    *export = SceneExport { size: core::mem::size_of::<SceneExport>() as u32, version: SCENE_VERSION, code: OK, node: 0, needed: 0, width: 0, height: 0, scale: 0.0, records: 0, record_offset: 0, record_size: 64, masks: 0, pictures: 0, page_offset: 0, page_size: core::mem::size_of::<PageExport>() as u32, used: 0, warnings: 0 };
    let mut report = RenderReport { code: OK, node: 0, needed: 0, records: 0, warnings: 0 };
    let code = match prepare(request, &mut report, |scratch, scene, _| export_scene(request, scene, scratch, export)) {
        Ok(()) => OK,
        Err(code) => code,
    };
    export.code = code;
    if export.node == 0 {
        export.node = report.node;
    }
    export.warnings = report.warnings;
    // The reading of the screen reports the room it needed first. The export
    // itself can run out of room after that, and then its own number stands.
    if report.needed != 0 {
        export.needed = report.needed;
    }
    code
}

/// Draws a list of records with the processor, without reading a screen.
///
/// Missing or malformed pages return `INVALID` before drawing.
/// Unknown operations, effects, clip shapes and
/// group kinds return `UNSUPPORTED` before drawing. `painted` receives the
/// record count on success, the unsupported number or the bytes needed on
/// `NO_ROOM`. For a blur use [`inuit_paint_with_scratch`].
///
/// # Safety
///
/// `request` must point to a [`PaintRequest`] whose buffers are valid for their
/// lengths: `records_len` bytes at `records`, `masks + pictures` descriptions
/// at `pages`, and `base_len` bytes at `base`. Every page description must
/// name bytes inside `base`. `pixels` must hold `stride` bytes for each of
/// `height` rows.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_paint(request: *const PaintRequest, painted: *mut u32) -> u32 {
    // SAFETY: same contract, no working memory supplied.
    unsafe { inuit_paint_with_scratch(request, painted, core::ptr::null_mut(), 0) }
}

/// Like [`inuit_paint`], with temporary storage for filtered layers.
///
/// # Safety
///
/// The contract of [`inuit_paint`] applies. `scratch` must be writable for
/// `scratch_len` bytes and disjoint from all other buffers, or null for zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_paint_with_scratch(request: *const PaintRequest, painted: *mut u32, scratch: *mut u8, scratch_len: u32) -> u32 {
    // SAFETY: the caller promises that the pointer is valid, as the function's
    // contract says.
    let Some(request) = (unsafe { request.as_ref() }) else {
        return INVALID;
    };
    // SAFETY: the caller promises that the pointer is valid or null.
    if let Some(painted) = unsafe { painted.as_mut() } {
        *painted = 0;
    }
    let code = match described(request) {
        Err(code) => code,
        Ok((records, pages)) => {
            if let Err(error) = inuit_scene::validate_effects(records) {
                return match error {
                    inuit_scene::EffectError::Unknown(kind) => {
                        // SAFETY: the caller promises that the pointer is valid or null.
                        if let Some(out) = unsafe { painted.as_mut() } { *out = kind; }
                        UNSUPPORTED
                    }
                    inuit_scene::EffectError::Invalid => INVALID,
                };
            }
            let stride = request.stride as usize;
            let needed = scratch_bytes(records);
            if request.pixels.is_null() || stride < request.width as usize * 4 || (scratch.is_null() && scratch_len != 0) {
                INVALID
            } else if (scratch_len as usize) < needed {
                // SAFETY: the optional result is writable for one word.
                if let Some(out) = unsafe { painted.as_mut() } { *out = needed as u32; }
                NO_ROOM
            } else {
                // SAFETY: the length was checked before borrowing either buffer.
                let work = if scratch_len == 0 { &mut [] } else { unsafe { core::slice::from_raw_parts_mut(scratch, scratch_len as usize) } };
                // SAFETY: the caller promises that the pixel buffer holds
                // `stride` bytes for every row of the picture.
                let pixels = unsafe { core::slice::from_raw_parts_mut(request.pixels, stride * request.height as usize) };
                let mut target = Target { pixels, stride, width: request.width, height: request.height };
                if let Err(full) = paint_with_scratch(records, &pages, &mut target, work) {
                    // SAFETY: the optional result is writable for one word.
                    if let Some(out) = unsafe { painted.as_mut() } { *out = full.needed as u32; }
                    return NO_ROOM;
                }
                // SAFETY: the caller promises that the pointer is valid or null.
                if let Some(painted) = unsafe { painted.as_mut() } {
                    *painted = records.len() as u32;
                }
                OK
            }
        }
    };
    code
}

/// The scene of one screen, as a backend draws it.
#[derive(Clone, Copy)]
struct Scene<'a> {
    records: &'a [DrawRecord],
    masks: &'a [MaskPage<'a>],
    pictures: &'a [RgbaPage<'a>],
    /// The size of the screen, in device pixels.
    width: u32,
    height: u32,
    scale: f32,
}

/// Share the render layout with queries that need no scene or glyph masks.
fn with_layout<T>(request: &RenderRequest, report: &mut RenderReport,
    with: impl for<'a> FnOnce(&mut Scratch<'a>, &inuit_core::Screen<'a>, &inuit_layout::Layout<'a>, &Face<'_>, &mut RenderReport) -> Result<T, u32>,
) -> Result<T, u32> {
    with_field_layout(request, report, None, |scratch, tree, layout, face, report, _| with(scratch, tree, layout, face, report))
}

fn with_field_layout<T>(request: &RenderRequest, report: &mut RenderReport, focused: Option<u32>,
    with: impl for<'a> FnOnce(&mut Scratch<'a>, &inuit_core::Screen<'a>, &inuit_layout::Layout<'a>, &Face<'_>, &mut RenderReport, Option<&'a str>) -> Result<T, u32>,
) -> Result<T, u32> {
    let view_ir = bytes(request.view_ir, request.view_ir_len)?;
    let context = if request.context.is_null() {
        None
    } else {
        Some(bytes(request.context, request.context_len)?)
    };
    let font = bytes(request.font, request.font_len)?;
    let scratch = &mut working_memory(request)?;
    let view = inuit_core::lower::Viewport { width: request.width, scale: request.scale };
    let (screen, source) = match focused {
        Some(index) => inuit_core::lower::read_for_edit(view_ir, context, view, scratch, index),
        None => read_view_ir(view_ir, context, view, scratch).map(|tree| (tree, None)),
    }.map_err(|error| refused(error, report))?;
    place(request, report, scratch, &screen, font, |arena, tree, layout, face, report| with(arena, tree, layout, face, report, source))
}

// Keep the font face off the stack while the reader descends the document.
#[inline(never)]
fn place<'a, T>(request: &RenderRequest, report: &mut RenderReport, scratch: &mut Scratch<'a>,
    screen: &inuit_core::Screen<'a>, font: &[u8],
    with: impl FnOnce(&mut Scratch<'a>, &inuit_core::Screen<'a>, &inuit_layout::Layout<'a>, &Face<'_>, &mut RenderReport) -> Result<T, u32>,
) -> Result<T, u32> {
    let (width, height) = (request.width * request.scale, request.height * request.scale);
    let face = match Face::new(font, request.font_index, 400) {
        Ok(face) => face,
        Err(FontError::BadFont) => return Err(BAD_FONT),
    };
    let view = inuit_core::Screen { images: &[], ..*screen };
    let mut measure = WithPictures(&mut SingleFace(&face), Held(screen.images, 0));
    let laid = layout(&view, width, height, &mut measure, scratch)
        .map_err(|full| no_room(full, report))?;
    report.warnings = (screen.warnings.len() + laid.warnings.len()) as u32;
    with(scratch, screen, &laid, &face, report)
}

fn prepare<T>(request: &RenderRequest, report: &mut RenderReport, with: impl FnOnce(&mut Scratch<'_>, Scene<'_>, &mut RenderReport) -> Result<T, u32>) -> Result<T, u32> {
    with_layout(request, report, |scratch, screen, laid, face, report| {
        let (width, height) = (request.width * request.scale, request.height * request.scale);
        let records = record_buffer(screen, laid, scratch).map_err(|full| no_room(full, report))?;
        let pictures = pages(screen.images, scratch, report)?;
        let mut held = Held(screen.images, 0);
        let mut local = ScratchMasks::new(face, scratch).map_err(|full| no_room(full, report))?;
        let count = build(screen, laid, &mut local, &mut held, scratch, records)
            .map_err(|full| no_room(full, report))?;
        let masks = local.pages();
        let scene = Scene { records: &records[..count], masks, pictures, width: width as u32, height: height as u32, scale: request.scale };
        with(scratch, scene, report)
    })
}

/// The size of the screen of a request in pixels, when it names one: finite,
/// with a product a frame can hold, as the hosted path asks. A screen with no
/// end names none, and is refused before anything is counted from its size or
/// its document is read.
fn size_of(request: &RenderRequest) -> Option<(usize, usize)> {
    let (w, h) = (request.width * request.scale, request.height * request.scale);
    let sized = request.scale > 0.0 && request.scale <= inuit_core::tree::MAX_SCALE
        && request.width > 0.0 && request.height > 0.0 && w.is_finite() && h.is_finite() && w * h <= 67_108_864.0;
    sized.then_some((w as usize, h as usize))
}

fn working_memory(request: &RenderRequest) -> Result<Scratch<'_>, u32> {
    if request.scratch.is_null() || size_of(request).is_none() {
        return Err(INVALID);
    }
    // SAFETY: the caller lends the working memory exclusively for this call.
    Ok(Scratch::new(unsafe { core::slice::from_raw_parts_mut(request.scratch, request.scratch_len as usize) }))
}

// Painting is the last user of the arena. Spare bytes can widen opacity tiles.
fn paint_storage<'a>(scratch: &mut Scratch<'a>, records: &[DrawRecord]) -> Result<&'a mut [u8], Full> {
    let mut bytes = scratch_bytes(records);
    if records.iter().any(|r| r.operation() == inuit_scene::op::BEGIN && r.extra == 0) {
        bytes = bytes.max(scratch.remaining());
    }
    scratch.alloc(bytes, 1)
}

/// Draws a scene into the pixels of a request, whose stride is `stride`.
fn paint_scene(request: &RenderRequest, scene: Scene<'_>, stride: usize, work: &mut [u8]) -> Result<(), Full> {
    // SAFETY: the caller promises that the pixel buffer holds `stride` bytes
    // for every row of the screen.
    let pixels = unsafe { core::slice::from_raw_parts_mut(request.pixels, stride * scene.height as usize) };
    paint_with_scratch(scene.records, &(scene.masks, scene.pictures), &mut Target { pixels, stride, width: scene.width, height: scene.height }, work)
}

/// Writes where the scene is in the working memory.
fn export_scene(request: &RenderRequest, scene: Scene<'_>, scratch: &mut Scratch<'_>, export: &mut SceneExport) -> Result<(), u32> {
    match inuit_scene::validate_effects(scene.records) {
        Err(inuit_scene::EffectError::Unknown(kind)) => {
            export.node = kind;
            return Err(UNSUPPORTED);
        }
        Err(inuit_scene::EffectError::Invalid) => return Err(INVALID),
        Ok(()) => {}
    }
    let (draws, table) = inuit_scene::split_effects(scene.records);
    if draws.iter().any(|r| r.operation() == inuit_scene::op::MESH) {
        export.version = MESH_SCENE_VERSION;
    } else if draws.iter().any(|r| r.operation() == inuit_scene::op::BEGIN && r.color == 2) {
        export.version = TRANSFORM_SCENE_VERSION;
    } else if draws.iter().any(|r| r.operation() == inuit_scene::op::BEGIN) {
        export.version = GROUP_SCENE_VERSION;
    } else if table.iter().any(|r| r.op == inuit_scene::op::CLIP_DATA) {
        export.version = CLIP_SCENE_VERSION;
    } else if !table.is_empty() {
        export.version = EFFECT_SCENE_VERSION;
    }
    let (base, base_len) = (request.scratch as usize, request.scratch_len as usize);
    let needed = |full: Full, export: &mut SceneExport| {
        export.needed = full.needed.min(u32::MAX as usize) as u32;
        NO_ROOM
    };
    (export.width, export.height, export.scale) = (scene.width, scene.height, scene.scale);
    export.records = scene.records.len() as u32;
    export.record_offset = within(scene.records.as_ptr() as usize, scene.records.len() * 64, base, base_len)?;
    (export.masks, export.pictures) = (scene.masks.len() as u32, scene.pictures.len() as u32);
    let count = scene.masks.len() + scene.pictures.len();
    if count > 0 {
        let descriptions = match scratch.filled(count, PageExport::default()) {
            Ok(descriptions) => descriptions,
            Err(full) => return Err(needed(full, export)),
        };
        export.page_offset = within(descriptions.as_ptr() as usize, count * core::mem::size_of::<PageExport>(), base, base_len)?;
        for (at, description) in descriptions.iter_mut().enumerate() {
            let (format, width, height, stride, pixels) = match scene.masks.get(at) {
                Some(mask) => (MASK, mask.width, mask.height, mask.width as usize, mask.pixels),
                None => {
                    let picture = &scene.pictures[at - scene.masks.len()];
                    (PICTURE, picture.width, picture.height, picture.width as usize * 4, picture.pixels)
                }
            };
            // A page that lies outside the working memory is copied into it, so
            // that every offset of the scene counts from one place.
            let offset = match (pixels.as_ptr() as usize).checked_sub(base) {
                Some(offset) if offset.checked_add(pixels.len()).is_some_and(|end| end <= base_len) => offset,
                _ => {
                    let copy = match scratch.alloc(pixels.len(), 1) {
                        Ok(copy) => copy,
                        Err(full) => return Err(needed(full, export)),
                    };
                    copy.copy_from_slice(pixels);
                    within(copy.as_ptr() as usize, copy.len(), base, base_len)? as usize
                }
            };
            *description = PageExport { format, width, height, stride: stride as u32, offset: offset as u32, length: pixels.len() as u32, reserved: 0, reserved_again: 0 };
        }
    }
    export.used = scratch.used().min(u32::MAX as usize) as u32;
    Ok(())
}

/// The offset of `len` bytes at `address` inside memory that starts at `base`
/// and holds `base_len` bytes, or [`INVALID`] when they are not inside it.
fn within(address: usize, len: usize, base: usize, base_len: usize) -> Result<u32, u32> {
    let offset = address.checked_sub(base).ok_or(INVALID)?;
    if offset.checked_add(len).is_none_or(|end| end > base_len) || offset > u32::MAX as usize {
        return Err(INVALID);
    }
    Ok(offset as u32)
}

/// The records and the pages a paint request names, after each of them was
/// checked to lie inside the memory the caller gave.
fn described<'a>(request: &'a PaintRequest) -> Result<(&'a [DrawRecord], Described<'a>), u32> {
    let records_len = request.records_len as usize;
    if records_len % core::mem::size_of::<DrawRecord>() != 0 || request.records as usize % core::mem::align_of::<DrawRecord>() != 0 {
        return Err(INVALID);
    }
    let records = if records_len == 0 {
        &[]
    } else if request.records.is_null() {
        return Err(INVALID);
    } else {
        // SAFETY: the caller promises that `records_len` bytes at the pointer
        // can be read, and they hold whole records.
        unsafe { core::slice::from_raw_parts(request.records as *const DrawRecord, records_len / core::mem::size_of::<DrawRecord>()) }
    };
    for record in records {
        match record.operation() {
            inuit_scene::op::BLIT if record.extra >= request.masks => return Err(INVALID),
            inuit_scene::op::IMAGE if record.extra >= request.pictures => return Err(INVALID),
            _ => {}
        }
    }
    let count = (request.masks as usize).checked_add(request.pictures as usize).ok_or(INVALID)?;
    let pages = if count == 0 {
        &[]
    } else if request.pages.is_null() || request.base.is_null() {
        return Err(INVALID);
    } else {
        // SAFETY: the caller promises that `count` descriptions are at the
        // pointer, and `base_len` bytes at the base.
        let pages = unsafe { core::slice::from_raw_parts(request.pages, count) };
        let base = unsafe { core::slice::from_raw_parts(request.base, request.base_len as usize) };
        for (index, page) in pages.iter().enumerate() {
            let (format, bytes) = if index < request.masks as usize { (MASK, 1) } else { (PICTURE, 4) };
            if page.format != format || page.stride < page.width.checked_mul(bytes).ok_or(INVALID)? {
                return Err(INVALID);
            }
            let end = (page.offset as usize).checked_add(page.length as usize).ok_or(INVALID)?;
            let rows = page.stride as u64 * page.height as u64;
            if end > base.len() || rows > page.length as u64 {
                return Err(INVALID);
            }
        }
        pages
    };
    // SAFETY: the base was checked above to hold `base_len` bytes whenever a page can name it.
    let base = if request.base.is_null() { &[] } else { unsafe { core::slice::from_raw_parts(request.base, request.base_len as usize) } };
    let (masks, pictures) = pages.split_at(request.masks as usize);
    Ok((records, Described { masks, pictures, base }))
}

/// The pages a paint request names.
struct Described<'a> {
    masks: &'a [PageExport],
    pictures: &'a [PageExport],
    base: &'a [u8],
}

impl Described<'_> {
    /// The bytes one page description names.
    fn bytes(&self, page: &PageExport) -> Option<&[u8]> {
        let end = (page.offset as usize).checked_add(page.length as usize)?;
        self.base.get(page.offset as usize..end)
    }
}

impl PageSource for Described<'_> {
    fn mask(&self, page: u32) -> Option<MaskPage<'_>> {
        let described = self.masks.get(page as usize)?;
        Some(MaskPage { width: described.width, height: described.height, pixels: self.bytes(described)? })
    }

    fn picture(&self, page: u32) -> Option<RgbaPage<'_>> {
        let described = self.pictures.get(page as usize)?;
        Some(RgbaPage { width: described.width, height: described.height, pixels: self.bytes(described)? })
    }

    fn mask_stride(&self, page: u32) -> Option<usize> {
        Some(self.masks.get(page as usize)?.stride as usize)
    }

    fn picture_stride(&self, page: u32) -> Option<usize> {
        Some(self.pictures.get(page as usize)?.stride as usize)
    }
}

/// One page for each picture the context holds. No file can be read inside a
/// guest.
fn pages<'a>(images: &'a [inuit_core::tree::Image<'a>], scratch: &mut Scratch<'a>, report: &mut RenderReport) -> Result<&'a mut [RgbaPage<'a>], u32> {
    // Every page is a whole value as it is handed out: no page holds a
    // reference to nothing while it waits to be written.
    scratch.init_with(images.len(), |at| RgbaPage { width: images[at].width, height: images[at].height, pixels: images[at].pixels }).map_err(|full| no_room(full, report))
}

/// Pictures in lowering order and the next position expected in this pass.
struct Held<'a>(&'a [inuit_core::tree::Image<'a>], usize);

// Use the same source as drawing, bypassing public layout's lookup by value.
struct WithPictures<'a, T>(&'a mut T, Held<'a>);

impl<T: TextMeasurer> TextMeasurer for WithPictures<'_, T> {
    fn image_size(&mut self, name: &str) -> Option<(f32, f32)> {
        let (_, width, height) = self.1.image(name)?;
        Some((width as f32, height as f32))
    }

    fn plain_face(&self) -> Option<&Face<'_>> { self.0.plain_face() }

    fn input_pen(&self, node: u32, byte: usize) -> Option<f32> { self.0.input_pen(node, byte) }

    fn measure_inline<'a>(&mut self, node: &inuit_core::Node<'_>, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        self.0.measure_inline(node, room, scratch)
    }

    fn measure_styled<'a>(&mut self, text: &str, style: &inuit_core::tree::Style, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        self.0.measure_styled(text, style, room, scratch)
    }

    fn measure<'a>(&mut self, text: &str, px: f32, weight: u16, family: inuit_core::tree::Family, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        self.0.measure(text, px, weight, family, room, scratch)
    }
}

impl ImageSource for Held<'_> {
    fn image(&mut self, name: &str) -> Option<(u32, u32, u32)> {
        inuit_core::tree::inline_picture(self.0, &mut self.1, name)
    }
}

/// The bytes at a pointer, after checking that they can be read. A null pointer
/// with no length is an empty text.
fn bytes(pointer: *const u8, len: u32) -> Result<&'static [u8], u32> {
    if pointer.is_null() && len == 0 {
        return Ok(&[]);
    }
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

const _: () = assert!(core::mem::size_of::<SceneExport>() == 68);
const _: () = assert!(core::mem::size_of::<PageExport>() == 32);

#[cfg(test)]
mod crepus;

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{format, vec};

    #[test]
    fn checked_includes_draw_the_same_inert_inline_and_block_slots() {
        use std::{fs, vec::Vec};

        let dir = std::env::temp_dir().join(format!("inuit-abi-slots-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let root = dir.join("main.crepus");
        fs::write(dir.join("label.crepus"), "span\n  {title}\nslot\n").unwrap();
        fs::write(
            &root,
            r#"$: let title = name.upper
p
  include label.crepus title="From "
    span
      {title}
div
  include label.crepus title="To"
    span
      {title}
"#,
        )
        .unwrap();
        let data = br#"{"name":"Ada"}"#;
        let ir = inuit_crepus::lower_for_frame_at(&root, &serde_json::from_slice(data).unwrap());
        fs::remove_dir_all(dir).unwrap();
        let ir = ir.unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let frame = host.frame(ir.as_bytes(), data, 160., 120., 1.).unwrap();
        // Child ranges need not occur in reading order in the flat arena.
        let mut labels: Vec<_> = frame
            .screen
            .nodes
            .iter()
            .zip(frame.layout.nodes)
            .filter(|(node, _)| !node.text.is_empty())
            .collect();
        labels.sort_by(|a, b| a.1.rect.y.total_cmp(&b.1.rect.y));
        assert_eq!(
            labels.iter().map(|(node, _)| node.text).collect::<Vec<_>>(),
            ["From ADA", "To", "ADA"]
        );

        let mut scratch = vec![0; 512 * 1024];
        let mut pixels = vec![0; 160 * 120 * 4];
        let mut request = RenderRequest {
            view_ir: ir.as_ptr(),
            view_ir_len: ir.len() as u32,
            context: data.as_ptr(),
            context_len: data.len() as u32,
            width: 160.,
            height: 120.,
            scale: 1.,
            font: font.as_ptr(),
            font_len: font.len() as u32,
            font_index: 0,
            scratch: scratch.as_mut_ptr(),
            scratch_len: 64,
            pixels: pixels.as_mut_ptr(),
            stride: 160 * 4,
        };
        let mut report = RenderReport::default();
        // SAFETY: the slices outlive each call and the first call lends only a prefix.
        assert_eq!(unsafe { inuit_render(&request, &mut report) }, NO_ROOM);
        assert!(report.needed > request.scratch_len);
        request.scratch_len = scratch.len() as u32;
        // SAFETY: the same buffers now expose the full scratch region.
        assert_eq!(unsafe { inuit_render(&request, &mut report) }, OK);
        assert_eq!(report.warnings, 0);
        assert!(pixels.chunks_exact(4).any(|p| p != &pixels[..4]));
        assert_eq!(pixels, inuit::software(&frame));

        // Inspect the guest tree before the ABI releases the caller's arena.
        with_layout(&request, &mut report, |_, screen, layout, _, _| {
            assert_eq!(screen.nodes, frame.screen.nodes);
            // The host also caches per-character editing cells for plain text.
            // Compare the geometry exposed by the element tree, not that cache.
            assert_eq!(layout.nodes.len(), frame.layout.nodes.len());
            for (guest, host) in layout.nodes.iter().zip(frame.layout.nodes) {
                assert_eq!(guest.rect, host.rect);
                assert_eq!(guest.clip, host.clip);
                assert_eq!(guest.text_origin, host.text_origin);
                assert_eq!(guest.text.map(|t| t.glyphs), host.text.map(|t| t.glyphs));
            }
            Ok(())
        })
        .unwrap();
        for (_, placed) in labels {
            let rect = placed.rect;
            let point = [rect.x + rect.w / 2., rect.y + rect.h / 2.];
            let tap = inuit::tap_line(&frame, point[0], point[1], serde_json::Value::Null);
            assert_eq!(tap["hit"], false);
            let mut action = ActionReport::default();
            // SAFETY: the request still owns the buffers and the point is live.
            assert_eq!(
                unsafe { inuit_action_at(&request, &mut action, &point) },
                OK
            );
            assert_eq!(action.handled, 0);
        }
    }

    #[test]
    fn invalid_mesh_does_not_publish_offsets() {
        let mesh = DrawRecord {
            op: inuit_scene::op::MESH, color: 0, rect: [0., 0., 1., 1.], clip: [0., 0., 1., 1.],
            detail: [1., 1., 16., 1.], extra: 1, border: 0.,
        };
        let face = DrawRecord {
            op: inuit_scene::op::TRIANGLE, color: 0xff, rect: [0., 0., 2., 1.], clip: [0., 2., 0., 1.],
            detail: [2., f32::from_bits(1), 0., 0.], extra: 1, border: 0.,
        };
        for (records, code, node) in [
            ([DrawRecord { extra: 731, ..mesh }, face], UNSUPPORTED, 731),
            ([mesh, DrawRecord { extra: 732, ..face }], UNSUPPORTED, 732),
            ([DrawRecord { color: 1, ..mesh }, face], INVALID, 0),
        ] {
            let scene = Scene { records: &records, masks: &[], pictures: &[], width: 1, height: 1, scale: 1. };
            // SAFETY: the request and descriptor contain only numbers and raw pointers.
            let (request, mut export): (RenderRequest, SceneExport) = unsafe { core::mem::zeroed() };
            assert_eq!(export_scene(&request, scene, &mut Scratch::new(&mut []), &mut export), Err(code));
            assert_eq!((export.node, export.records, export.record_offset, export.page_offset, export.used), (node, 0, 0, 0, 0));
        }
    }

    #[test]
    fn unknown_kind_is_named_before_exporting_any_offsets() {
        let group = DrawRecord { op: inuit_scene::op::BEGIN, ..DrawRecord::end() };
        for mut slot in [group, DrawRecord::linear_gradient([0.; 4], 0, 0), DrawRecord::rounded_clip([0.; 4], [0.; 4], 0)] {
            slot.color = 731;
            let scene = Scene { records: &[slot], masks: &[], pictures: &[], width: 1, height: 1, scale: 1. };
            // SAFETY: the request and descriptor contain only numbers and raw pointers.
            let (request, mut export): (RenderRequest, SceneExport) = unsafe { core::mem::zeroed() };
            assert_eq!(export_scene(&request, scene, &mut Scratch::new(&mut []), &mut export), Err(UNSUPPORTED));
            assert_eq!((export.node, export.width, export.records, export.used), (731, 0, 0, 0));
        }
    }

    #[test]
    fn long_label_uses_the_callers_record_space() {
        let ir = br#"{"version":7,"root":[{"kind":"text","bind":"title"}]}"#;
        let context = format!(r#"{{"title":"{}"}}"#, "x".repeat(10_000));
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut scratch = vec![0; 2 << 20];
        let mut pixels = vec![0; 320 * 64 * 4];
        let mut req = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
            context: context.as_ptr(), context_len: context.len() as u32,
            font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
            width: 320., height: 64., scale: 1., stride: 320 * 4,
            pixels: pixels.as_mut_ptr(), scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
        };
        let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
        // SAFETY: all inputs and disjoint writable buffers live through every call.
        unsafe {
            assert_eq!(inuit_render(&req, &mut report), OK, "needed {}", report.needed);
            assert_eq!(report.records, 10_001);
            let mut export: SceneExport = core::mem::zeroed();
            assert_eq!(inuit_export_scene(&req, &mut export), OK);
            assert_eq!(export.records, report.records);
            let mut bytes = vec![0; 6 << 20];
            let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
            assert_eq!(inuit_render_cached(&req, &mut report, &mut cache), OK);
            assert_eq!(report.records, export.records);
            req.scratch_len = export.record_offset + 10_000 * export.record_size;
            assert_eq!(inuit_render(&req, &mut report), NO_ROOM);
            assert!(report.needed > req.scratch_len);
        }
    }
}
