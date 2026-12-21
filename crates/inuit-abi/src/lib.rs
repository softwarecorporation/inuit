//! A narrow C interface over the core of Inuit.
//!
//! A guest that is not written in Rust, such as Inauguration's, calls
//! [`inuit_render`]. It reads a screen from View IR, lays it out, draws it with
//! the processor and fills the pixel buffer the caller owns. The caller gives
//! every buffer: the two documents, the font, the working memory and the
//! pixels. Nothing is allocated.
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
use inuit_soft::{paint_from, PageSource, Target};
use inuit_text::{Face, FontError, MaskPage, RgbaPage, ScratchMasks, SingleFace};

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
    /// The version of this layout, [`SCENE_VERSION`].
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
    *report = RenderReport { code: OK, node: 0, needed: 0, records: 0, warnings: 0 };
    let stride = request.stride as usize;
    let width = (request.width.max(0.0) * request.scale.max(0.0)) as usize;
    if request.pixels.is_null() || stride < width * 4 {
        return INVALID;
    }
    let code = match prepare(request, report, |_scratch, scene| {
        paint_scene(request, scene, stride)?;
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
    let code = match prepare(request, &mut report, |scratch, scene| export_scene(request, scene, scratch, export)) {
        Ok(()) => OK,
        Err(code) => code,
    };
    export.code = code;
    export.node = report.node;
    export.needed = report.needed;
    code
}

/// Draws a list of records with the processor, without reading a screen.
///
/// A record whose page is not described, or whose kind is not known, is
/// skipped, as the painter always skips it. `painted`, when it is not null,
/// receives how many records there were.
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
            let stride = request.stride as usize;
            if request.pixels.is_null() || stride < request.width as usize * 4 {
                INVALID
            } else {
                // SAFETY: the caller promises that the pixel buffer holds
                // `stride` bytes for every row of the picture.
                let pixels = unsafe { core::slice::from_raw_parts_mut(request.pixels, stride * request.height as usize) };
                paint_from(records, &pages, &mut Target { pixels, stride, width: request.width, height: request.height });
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

/// Reads a screen, lays it out and builds its scene in the working memory,
/// then gives the scene and the working memory to `with`. The result is what
/// `with` returned.
fn prepare<T>(request: &RenderRequest, report: &mut RenderReport, with: impl FnOnce(&mut Scratch<'_>, Scene<'_>) -> Result<T, u32>) -> Result<T, u32> {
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
    if request.scratch.is_null() {
        return Err(INVALID);
    }
    let (width, height) = (request.width * request.scale, request.height * request.scale);
    // SAFETY: the caller promises that the working memory holds its length.
    let working = unsafe { core::slice::from_raw_parts_mut(request.scratch, request.scratch_len as usize) };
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
    let pictures = match pages(screen.images, scratch, report) {
        Ok(pictures) => pictures,
        Err(code) => return Err(code),
    };
    let mut held = Held(screen.images);
    let count = match build(&screen, &laid, &mut masks, &mut held, scratch, records) {
        Ok(count) => count,
        Err(full) => return Err(no_room(full, report)),
    };
    report.warnings = (screen.warnings.len() + laid.warnings.len()) as u32;
    let scene = Scene { records: &records[..count], masks: masks.pages(), pictures, width: width as u32, height: height as u32, scale: request.scale };
    with(scratch, scene)
}

/// Draws a scene into the pixels of a request, whose stride is `stride`.
fn paint_scene(request: &RenderRequest, scene: Scene<'_>, stride: usize) -> Result<(), u32> {
    if stride < scene.width as usize * 4 || request.pixels.is_null() {
        return Err(INVALID);
    }
    // SAFETY: the caller promises that the pixel buffer holds `stride` bytes
    // for every row of the screen.
    let pixels = unsafe { core::slice::from_raw_parts_mut(request.pixels, stride * scene.height as usize) };
    paint_from(scene.records, &(scene.masks, scene.pictures), &mut Target { pixels, stride, width: scene.width, height: scene.height });
    Ok(())
}

/// Writes where the scene is in the working memory.
fn export_scene(request: &RenderRequest, scene: Scene<'_>, scratch: &mut Scratch<'_>, export: &mut SceneExport) -> Result<(), u32> {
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
        let descriptions = match scratch.alloc_slice::<PageExport>(count) {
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
    let count = request.masks as usize + request.pictures as usize;
    let pages = if count == 0 {
        &[]
    } else if request.pages.is_null() || request.base.is_null() {
        return Err(INVALID);
    } else {
        // SAFETY: the caller promises that `count` descriptions are at the
        // pointer, and `base_len` bytes at the base.
        let pages = unsafe { core::slice::from_raw_parts(request.pages, count) };
        let base = unsafe { core::slice::from_raw_parts(request.base, request.base_len as usize) };
        for page in pages {
            let end = (page.offset as usize).checked_add(page.length as usize).ok_or(INVALID)?;
            let rows = page.stride as u64 * page.height as u64;
            if end > base.len() || rows > page.length as u64 || !matches!(page.format, MASK | PICTURE) {
                return Err(INVALID);
            }
        }
        pages
    };
    // SAFETY: the base was checked above to hold `base_len` bytes whenever a page can name it.
    let base = if request.base.is_null() { &[] } else { unsafe { core::slice::from_raw_parts(request.base, request.base_len as usize) } };
    Ok((records, Described { pages, masks: request.masks, base }))
}

/// The pages a paint request names.
struct Described<'a> {
    pages: &'a [PageExport],
    masks: u32,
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
        if page >= self.masks {
            return None;
        }
        let described = self.pages.get(page as usize)?;
        if described.format != MASK {
            return None;
        }
        Some(MaskPage { width: described.width, height: described.height, pixels: self.bytes(described)? })
    }

    fn picture(&self, page: u32) -> Option<RgbaPage<'_>> {
        let at = self.masks.checked_add(page)?;
        let described = self.pages.get(at as usize)?;
        if described.format != PICTURE {
            return None;
        }
        Some(RgbaPage { width: described.width, height: described.height, pixels: self.bytes(described)? })
    }
}

/// One page for each picture the context holds. No file can be read inside a
/// guest.
fn pages<'a>(images: &'a [inuit_core::tree::Image<'a>], scratch: &mut Scratch<'a>, report: &mut RenderReport) -> Result<&'a mut [RgbaPage<'a>], u32> {
    let pages = match scratch.alloc_slice::<RgbaPage<'_>>(images.len()) {
        Ok(pages) => pages,
        Err(full) => return Err(no_room(full, report)),
    };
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

const _: () = assert!(core::mem::size_of::<SceneExport>() == 68);
const _: () = assert!(core::mem::size_of::<PageExport>() == 32);
