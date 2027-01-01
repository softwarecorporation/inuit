//! The host side of Inuit: what a program with a standard library needs to
//! draw one screen.
//!
//! [`Host`] reads a screen, lays it out, turns it into drawing records and
//! paints it with the processor. It keeps the font and the glyph masks from one
//! frame to the next. The commands of the `inuit` program and the window use it.
//!
//! [`Fields`] keeps the state of the fields of a screen for the window and for
//! the script of the headless command, and [`change_line`] is the line a change
//! of a field's text prints.

mod bindings;
mod fields;
#[cfg(feature = "gpui-wrap")]
mod gpui_wrap;
mod handlers;
pub use handlers::{Handler, HandlerBinding, HandlerTicket, Handlers};
mod links;
mod masks;
pub use masks::SvgMask;
mod parallel;
mod pointer;
mod reader;
mod replay;
pub use pointer::PressScript;

use inuit_core::math::Rect;
use inuit_core::scratch::{Full, Scratch};
use inuit_core::tree::{Family, FontAxes, Kind, Role, Screen, Style};
use inuit_core::ReadError;
use inuit_layout::{Layout, LayoutNode, Memo};
use inuit_core::tree::{Image as ScreenImage, inline_picture};
use inuit_scene::{DrawRecord, ImageSource, disabled as boxed};
use inuit_text::RgbaPage;
use inuit_soft::{paint_with_scratch, scratch_bytes, Target};
use inuit_text::{Atlas, Face, MaskPage, TextLayout, TextMeasurer};
use inuit_text::shaping::{Fonts, Runs, layout_runs_spaced};
pub use fields::{change_line, command_line, new_id, replay, Change, Fields};
use inuit_window::Frames;
pub use inuit_window::{Input, Key};
use serde_json::{json, Value};

/// Why a frame could not be made.
#[derive(Debug)]
pub enum FrameError {
    Size,
    Read(ReadError),
    Full(Full),
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Size => write!(f, "the size of the screen is not a usable number of pixels"),
            Self::Read(error) => write!(f, "{error}"),
            Self::Full(full) => write!(f, "the arena is full: it needed at least {} bytes", full.needed),
        }
    }
}

impl From<ReadError> for FrameError {
    fn from(value: ReadError) -> Self {
        Self::Read(value)
    }
}

impl From<Full> for FrameError {
    fn from(value: Full) -> Self {
        Self::Full(value)
    }
}

/// Historical buffer size for callers with fixed storage. Hosted frames size
/// their records from the layout instead.
pub const MAX_RECORDS: usize = 4096;

/// The font a host draws with, its glyph masks, and the memory frames use.
pub type Host = BorrowedHost<'static>;

/// The bytes of a font that a host owns. They are lent to the faces of the
/// host for as long as it lives, and given back when it is dropped.
struct FontBytes(*mut [u8]);

// SAFETY: the bytes are plain data that stay at one address and are never
// written, so the owner can be moved to another thread and shared.
unsafe impl Send for FontBytes {}
unsafe impl Sync for FontBytes {}

impl FontBytes {
    fn new(bytes: Vec<u8>) -> Self {
        Self(Box::into_raw(bytes.into_boxed_slice()))
    }

    /// The bytes, lent for as long as their owner lives.
    ///
    /// # Safety
    ///
    /// Every borrow of the slice must end before the owner is dropped. A host
    /// keeps its owners in its last field, so everything that borrows from
    /// them is dropped first, and no borrow leaves the host.
    unsafe fn lend<'f>(&self) -> &'f [u8] {
        unsafe { &*self.0 }
    }
}

impl Drop for FontBytes {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `Box::into_raw`, and each owner is
        // dropped once.
        unsafe { drop(Box::from_raw(self.0)) }
    }
}

/// The working memory of a host that names no other size.
const HOST_ROOM: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Rounding { Fractional, Logical, Device }

/// A host whose fonts need only live as long as the host itself.
pub struct BorrowedHost<'f> {
    /// The sans font. Every text is drawn with it that no other font of the
    /// host names, and every weight of it when the font is variable.
    sans: Font<'f>,
    /// The bold weight of the sans family, for a sans font that is not variable.
    bold: Option<Font<'f>>,
    /// The font of the monospace family, when one was given.
    mono: Option<Font<'f>>,
    serif: Option<Font<'f>>,
    serif_bold: Option<Font<'f>>,
    atlas: Atlas<'f>,
    tried_emoji: bool,
    /// Pictures read from files, each with the name it was asked for by.
    pictures: Vec<(String, inuit_image::Image)>,
    picture_scale: f32,
    /// The folder a screen's picture names are read beside.
    folder: std::path::PathBuf,
    arena: Box<[u8]>,
    rounding: Rounding,
    align_baselines: bool,
    replay: Option<replay::Replay>,
    /// The font bytes the host owns, which its faces borrow. They come after
    /// the fields that borrow from them, so they are dropped last.
    owned: Vec<FontBytes>,
    /// The shapings of the texts the host has measured, and the lines of each
    /// for the rooms it was measured at, so that a text measured again is not
    /// shaped again and, at a room it was laid out for, only copied. They are
    /// for the fonts and the fallbacks the host has now.
    shaped: Shapings,
}

/// How many shapings a host keeps. One is found by the hash of its key, and a
/// text whose place another one takes is shaped again the next time.
const SHAPINGS: usize = 1024;

/// The most that the texts, the shapings and their lines take in a host. What
/// fits only on its own replaces the cache. Larger shapings are used once.
const SHAPING_ROOM: usize = 8 * 1024 * 1024;

/// For how many rooms a shaping keeps the lines of its text. The lines for the
/// first room inserted are dropped first. A lookup does not change this order.
const KEPT_ROOMS: usize = 4;

/// Cold workers and serial misses must break a cached shaping the same way.
#[derive(Clone, Copy, Default)]
enum Wrapping {
    #[default]
    Native,
    #[cfg(feature = "gpui-wrap")]
    Gpui { scale: f32 },
}

impl Wrapping {
    fn segments(self, style: &Style) -> bool {
        !matches!(self, Self::Native) && style.line_clamp == 0 && style.letter_spacing == 0.
    }

    #[cfg(feature = "gpui-wrap")]
    fn logical_scale(self, text: &str, style: &Style) -> Option<f32> {
        let Self::Gpui { scale } = self else { return None };
        (self.segments(style) && (text.is_ascii() || inuit_text::shaping::reordered_bytes(text).is_none())).then_some(scale)
    }

    fn shape(self, face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, _style: &Style, size: f32, _cache: Option<&mut Shapings>) -> Runs {
        #[cfg(feature = "gpui-wrap")]
        if self.logical_scale(text, _style).is_some() {
            return gpui_wrap::shape(face, fallbacks, text, _style, size, _cache);
        }
        inuit_text::shape(face, fallbacks, text, size)
    }

    fn layout<'a>(self, (face, fallbacks): (&Face<'_>, &[Face<'_>]), text: &str, style: &Style,
                  room: f32, runs: &Runs, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        #[cfg(feature = "gpui-wrap")]
        if let Some(scale) = self.logical_scale(text, style) {
            return gpui_wrap::layout(face, text, style, room, scale, runs, scratch);
        }
        layout_runs_spaced(face, fallbacks, text, style.font_size, style.letter_spacing, room,
            style.line_height, style.line_clamp, runs, scratch)
    }
}

/// The shapings a host keeps, each with what it was shaped for.
#[derive(Default)]
struct Shapings {
    wrapping: Wrapping,
    slots: Vec<Option<Shaping>>,
    #[cfg(feature = "gpui-wrap")]
    gpui: Option<Box<gpui_wrap::State>>,
    // A span can outlive the label that first used it, even after a slot collision.
    #[cfg(feature = "gpui-wrap")]
    has_spans: bool,
    /// Retained capacity in bytes, including the slot table.
    bytes: usize,
}

/// The shaping of one text, for one font size, weight and family, and the
/// lines the text was broken into for the rooms it was measured at.
struct Shaping {
    text: String,
    size: f32,
    bucket: u16,
    family: Family,
    axes: FontAxes,
    spacing: f32,
    // Clamped and unclamped labels can have different ligatures on a GPUI host.
    segmented: bool,
    runs: inuit_text::shaping::Runs,
    lines: Vec<Lines>,
}

/// The lines of a text laid out for one room, line height and line clamp.
struct Lines {
    room: u32,
    height: Option<f32>,
    clamp: u32,
    glyphs: Vec<inuit_text::Placed>,
    /// The cells of the inline spans of the text, which is empty for a text
    /// that has none.
    cells: Vec<inuit_text::Cell>,
    /// The layout without its glyphs and its cells, which are kept apart.
    laid: TextLayout<'static>,
}

fn retained_bytes<T>(items: &Vec<T>) -> usize {
    items.capacity() * size_of::<T>()
}

// A short list should not keep a previous long list's buffers. Leave
// room for ordinary growth and avoid reallocating small tables.
fn trim_tree_buffer<T>(items: &mut Vec<T>) {
    if items.len() < items.capacity() / 4 && retained_bytes(items) >= 16 * 1024 {
        items.shrink_to_fit();
    }
}

impl Shaping {
    fn matches(&self, text: &str, style: &Style, size: f32, wrapping: Wrapping) -> bool {
        self.size.to_bits() == size.to_bits() && self.bucket == style.font_weight && self.family == style.family
            && self.axes == style.axes && self.spacing == style.letter_spacing && self.segmented == wrapping.segments(style)
            && self.text == text
    }

    /// The bytes this shaping takes with its text and its lines.
    fn bytes(&self) -> usize {
        self.text.capacity() + retained_bytes(&self.runs.clusters) + retained_bytes(&self.runs.glyphs) + self.lines_bytes()
    }

    /// The lines kept for one room, line height and line clamp, when there are
    /// any.
    fn lines(&self, room: u32, height: Option<f32>, clamp: u32) -> Option<&Lines> {
        self.lines.iter().find(|lines| lines.room == room && lines.height == height && lines.clamp == clamp)
    }

    /// The bytes the lines of this shaping take.
    fn lines_bytes(&self) -> usize {
        retained_bytes(&self.lines) + self.lines.iter().map(|l| retained_bytes(&l.glyphs) + retained_bytes(&l.cells)).sum::<usize>()
    }

    /// Keeps the lines of a layout made for one room, in place of the lines
    /// kept longest when the shaping already keeps [`KEPT_ROOMS`]. Returns how
    /// many bytes the lines take more than before, or fewer when the lines
    /// dropped were larger than the ones kept.
    fn keep_lines(&mut self, room: f32, height: Option<f32>, clamp: u32, laid: &TextLayout<'_>) -> isize {
        let before = self.lines_bytes() as isize;
        if self.lines.len() == KEPT_ROOMS {
            self.lines.pop();
        }
        let (glyphs, cells) = (laid.glyphs.to_vec(), laid.cells.to_vec());
        self.lines.insert(0, Lines { room: room.to_bits(), height, clamp, glyphs, cells, laid: TextLayout { glyphs: &[], cells: &[], ..*laid } });
        self.lines_bytes() as isize - before
    }
}

impl Shapings {
    // GPUI pens are in points. Distinct point sizes can have identical
    // device pixels, so use the same size for shaping and for its cache key.
    fn size(&self, _index: u32, _text: &str, style: &Style) -> f32 {
        #[cfg(feature = "gpui-wrap")]
        if let Some(scale) = self.wrapping.logical_scale(_text, style) {
            if let Some(state) = &self.gpui
                && let Ok(i) = state.points.binary_search_by_key(&_index, |p| p.0) {
                return state.points[i].1;
            }
            return style.font_size / scale;
        }
        style.font_size
    }

    // The slot table and span history can survive the last label. With no
    // text or glyph buffers left, the next batch can still use the workers.
    fn is_empty(&self) -> bool {
        let tables = retained_bytes(&self.slots);
        #[cfg(feature = "gpui-wrap")]
        let tables = tables + self.gpui.as_ref().and_then(|s| s.recent.as_deref()).map_or(0, size_of_val);
        self.bytes == tables
    }

    /// The place of a text's shaping: the FNV-1a hash of the font size in
    /// shaping units, the weight, the family and the text.
    fn slot(text: &str, px: f32, bucket: u16, family: Family) -> usize {
        Self::hash(text, px, bucket, family) as usize % SHAPINGS
    }

    fn hash(text: &str, px: f32, bucket: u16, family: Family) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in px.to_bits().to_le_bytes().into_iter().chain(bucket.to_le_bytes()).chain([family as u8]).chain(text.bytes()) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        hash
    }

    /// The shaping kept for a text, which `shape` makes now when the host has
    /// none for this text at this font size, weight and family. A shaping is
    /// right only while the fonts and the fallbacks stay what they were.
    /// Returns the runs uncached if they cannot fit even in an empty cache.
    fn kept(&mut self, text: &str, style: &Style, size: f32, shape: impl FnOnce(&mut Self) -> Runs) -> Result<&mut Shaping, Runs> {
        let (bucket, family) = (style.font_weight, style.family);
        let (axes, spacing) = (style.axes, style.letter_spacing);
        let slot = Self::slot(text, size, bucket, family);
        if self.slots.is_empty() {
            self.slots.resize_with(SHAPINGS, || None);
            self.bytes = retained_bytes(&self.slots);
        }
        let same = self.slots[slot].as_ref().is_some_and(|shaping| shaping.matches(text, style, size, self.wrapping));
        if !same {
            let segmented = self.wrapping.segments(style);
            let made = Shaping { text: text.to_owned(), size, bucket, family, axes, spacing, segmented, runs: shape(self), lines: Vec::new() };
            let bytes = made.bytes();
            if bytes + retained_bytes(&self.slots) > SHAPING_ROOM {
                return Err(made.runs);
            }
            if let Some(old) = self.slots[slot].take() {
                self.bytes -= old.bytes();
            }
            if self.bytes + bytes > SHAPING_ROOM {
                self.clear();
            }
            self.bytes += bytes;
            self.slots[slot] = Some(made);
        }
        Ok(self.slots[slot].as_mut().expect("the shaping was found or kept"))
    }

    // Retire changed pieces with the old label. Matching pieces can be reused
    // immediately, without keeping a second copy of the text in a separate cache.
    fn retire(&mut self, old: &Saved, style: &Style, _next: Option<&inuit_core::Node<'_>>) {
        let size = self.size(old.index, &old.text, style);
        self.forget(&old.text, style, size);
        #[cfg(feature = "gpui-wrap")]
        if self.has_spans && self.wrapping.segments(style)
            && let Some(previous) = gpui_wrap::spans(&old.text) {
            let mut current = _next.filter(|node| node.inline.is_empty() && node.style == *style)
                .and_then(|node| gpui_wrap::spans(node.text)).into_iter().flatten();
            for span in previous {
                if current.next() != Some(span) {
                    self.forget(span, style, size);
                }
            }
            if self.is_empty() { self.has_spans = false; }
        }
    }

    fn forget(&mut self, text: &str, style: &Style, size: f32) {
        let slot = Self::slot(text, size, style.font_weight, style.family);
        if let Some(entry) = self.slots.get_mut(slot)
            && let Some(old) = entry.take_if(|s| s.matches(text, style, size, self.wrapping)) {
            self.bytes -= old.bytes();
        }
    }

    /// Notes that the lines kept grew by `bytes`, or shrank when it is below
    /// zero, and forgets every shaping when they no longer fit in the room.
    fn grew(&mut self, bytes: isize) {
        self.bytes = (self.bytes as isize + bytes) as usize;
        if self.bytes > SHAPING_ROOM {
            self.clear();
        }
    }

    /// Forgets every shaping and its lines.
    fn clear(&mut self) {
        #[cfg(feature = "gpui-wrap")]
        {
            if let Some(state) = &mut self.gpui { state.recent = None; }
            self.has_spans = false;
        }
        self.slots.fill_with(|| None);
        self.bytes = retained_bytes(&self.slots);
    }
}

#[cfg(test)]
mod shaping_cache {
    use super::*;
    use inuit_text::shaping::{Cluster, Glyph, Runs};

    #[cfg(feature = "gpui-wrap")]
    #[test]
    fn gpui_colliding_device_sizes_survive_rebinding_and_cold_workers() {
        let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
        for extra in [0, 32] {
            let mut host = Host::from_font(font, 0).unwrap().with_gpui_wrapping();
            let mut cache = Retained::default();
            let mut root = vec![json!({"kind":"stack","axis":"column","style":{"fontSize":13},"children":[
                {"kind":"text","bind":"label","style":{"width":79.495}},
                {"kind":"text","bind":"label","style":{"width":79.495,"fontSize":13.000001}}
            ]})];
            root.extend((0..extra).map(|i| json!({"kind":"text","content":format!("row {i}")})));
            let ir = serde_json::to_vec(&json!({"version":7,"root":root})).unwrap();
            for (pass, label) in ["We’ve arrived", "We’ve arrived", "short", "We’ve arrived"].iter().enumerate() {
                let data = serde_json::to_vec(&json!({"label":label})).unwrap();
                let frame = host.make_frame(&ir, &data, 120., 1100., 1.6, false, Some(&mut cache)).unwrap();
                let lines: Vec<_> = frame.screen.nodes.iter().zip(frame.layout.nodes)
                    .filter(|(node, _)| node.text == *label).map(|(_, n)| n.text.unwrap().lines).collect();
                assert_eq!(lines, if pass == 2 { [1, 1] } else { [1, 2] });
                assert_eq!(!frame.rebound.is_empty(), pass > 0 && inuit_inaug::binding().is_some());
                cache.install();
                cache.presented = true;
            }
        }
    }

    const EMPTY: TextLayout<'static> = TextLayout { width: 0., min_width: 0., height: 0., lines: 0, glyphs: &[], cells: &[] };

    #[test]
    fn room_hits_do_not_change_fifo_eviction() {
        let mut cache = Shapings::default();
        let entry = cache.kept("a", &Style::plain_text(1.), 17., |_| Default::default()).ok().unwrap();
        for room in 1..=KEPT_ROOMS {
            entry.keep_lines(room as f32, None, 0, &EMPTY);
        }
        assert!(entry.lines(1_f32.to_bits(), None, 0).is_some());
        entry.keep_lines((KEPT_ROOMS + 1) as f32, None, 0, &EMPTY);
        assert!(entry.lines(1_f32.to_bits(), None, 0).is_none());
        for room in 2..=KEPT_ROOMS + 1 {
            assert!(entry.lines((room as f32).to_bits(), None, 0).is_some());
        }
    }

    #[test]
    fn charges_spare_capacity_in_every_buffer() {
        let mut cache = Shapings::default();
        let entry = cache.kept("a", &Style::plain_text(1.), 17., |_| Default::default()).ok().unwrap();
        entry.text.reserve(20);
        entry.runs.clusters.reserve(3);
        entry.runs.glyphs.reserve(5);
        entry.lines.reserve(4);
        entry.keep_lines(20., None, 0, &EMPTY);
        let line = &mut entry.lines[0];
        line.glyphs.reserve(7);
        line.cells.reserve(9);
        let buffers = line.glyphs.capacity() * size_of::<inuit_text::Placed>() + line.cells.capacity() * size_of::<inuit_text::Cell>();
        assert_eq!(entry.bytes(), entry.text.capacity() + entry.runs.clusters.capacity() * size_of::<Cluster>()
            + entry.runs.glyphs.capacity() * size_of::<Glyph>() + entry.lines.capacity() * size_of::<Lines>() + buffers);
    }

    #[test]
    fn oversized_runs_are_usable_but_never_cached() {
        let mut cache = Shapings::default();
        assert!(cache.kept("a", &Style::plain_text(1.), 17., |_| Default::default()).is_ok());
        cache.clear();
        let table = cache.slots.capacity() * size_of::<Option<Shaping>>();
        let count = (SHAPING_ROOM - table) / size_of::<Glyph>() + 1;
        let runs = cache.kept("a", &Style::plain_text(1.), 17., |_| Runs { glyphs: Vec::with_capacity(count), clusters: Vec::new() });
        assert!(matches!(runs, Err(runs) if runs.glyphs.capacity() >= count));
        assert_eq!(cache.bytes, table);
        assert!(cache.slots.iter().all(Option::is_none));
        let entry = cache.kept("a", &Style::plain_text(1.), 17., |_| Default::default()).ok().unwrap();
        let more = entry.keep_lines(20., None, 0, &EMPTY);
        let expected = table + entry.text.capacity() + entry.lines.capacity() * size_of::<Lines>();
        cache.grew(more);
        assert_eq!(cache.bytes, expected);
    }
}

/// A font of a host: its bytes, the faces of it that stand upright, and a face
/// for each weight drawn so far.
struct Font<'f> {
    data: &'f [u8],
    /// The face of the file that is drawn.
    index: u32,
    /// True when the font is variable and gives every weight itself.
    variable: bool,
    /// The faces of a font collection that stand upright, with whether each
    /// is bold.
    upright: Vec<(u32, bool)>,
    faces: Vec<((u16, FontAxes), Face<'f>)>,
}

impl<'f> Font<'f> {
    /// Keep the supplied face index even if a collection contains siblings.
    fn exact(data: &'f [u8], index: u32) -> Result<Self, String> {
        let face = Face::new(data, index, 400).map_err(|_| "the file is not a TrueType or OpenType font".to_string())?;
        Ok(Self { data, index, variable: face.is_variable(), upright: Vec::new(), faces: Vec::new() })
    }

    fn new(data: &'f [u8], index: u32) -> Result<Self, String> {
        let mut font = Self::exact(data, index)?;
        for at in index..index.saturating_add(16) {
            let Ok(face) = Face::new(data, at, 400) else { break };
            if !face.is_italic() {
                font.upright.push((at, face.is_bold()));
            }
        }
        Ok(font)
    }

    /// The face for a weight, read the first time the weight is asked for.
    fn face(&mut self, bucket: u16, axes: FontAxes) -> &Face<'f> {
        if let Some(position) = self.faces.iter().position(|(held, _)| *held == (bucket, axes)) {
            return &self.faces[position].1;
        }
        // A variable font gives each weight its own face. A collection of
        // plain faces gives a bold face to the heavier weights.
        let bold = bucket >= inuit_text::BOLD_FROM;
        let index = self.upright.iter().find(|(_, is)| *is == bold).or(self.upright.first()).map_or(self.index, |(index, _)| *index);
        let fallback = Face::new(self.data, index, 400).expect("the font was readable when the host was made");
        let face = Face::with_axes(self.data, index, bucket, axes).unwrap_or(fallback);
        self.faces.push(((bucket, axes), face));
        let last = self.faces.len() - 1;
        &self.faces[last].1
    }
}

/// One frame of a screen.
pub struct Frame<'a> {
    rebound: &'a [Memo],
    scroll_rebound: bool,
    // None only when a direct edit proves the previous row keys still apply.
    rows: Option<&'a [inuit_core::tree::Row<'a>]>,
    secure_fields: Vec<(&'a str, &'a str)>,
    input_stops: Vec<(u32, Vec<inuit_text::shaping::Stop>)>,
    pub screen: Screen<'a>,
    pub layout: Layout<'a>,
    pub records: &'a [DrawRecord],
    pub pages: Vec<MaskPage<'a>>,
    /// For each page of masks, the mark that changes when a glyph is written
    /// into it. A backend keeps a page it has already given to a graphics
    /// processor while its mark stays the same.
    pub marks: Vec<u64>,
    /// Picture page numbers are local to this frame's records.
    pub images: Vec<RgbaPage<'a>>,
}

impl Frame<'_> {
    /// The warnings of the screen and of its layout, each with its node.
    pub fn warnings(&self) -> Vec<(u32, String)> {
        let read = self.screen.warnings.iter().map(|warning| (warning.node, warning.text.to_string()));
        let laid = self.layout.warnings.iter().map(|warning| (warning.node, warning.kind.text().to_string()));
        read.chain(laid).collect()
    }
}

/// The default font of the machine, when one can be found.
///
/// A font is taken only when its outlines can be read. The system font of
/// macOS, `SFNS.ttf`, is variable and each of its glyphs holds more tuple
/// variations than the font reader keeps without a heap, so its outlines do
/// not open here and the next font is taken instead. A font named with
/// `--font` is drawn as it is, Geist and Instrument Sans among others.
pub fn system_font() -> Result<(Vec<u8>, u32), String> {
    ["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc", "/System/Library/Fonts/Supplemental/Arial.ttf"]
        .into_iter().find_map(read_system_face)
        .ok_or_else(|| "no system font with readable outlines was found; pass --font with a TrueType or OpenType file".into())
}

/// Readable macOS fallback faces, in preference order. Try keyboard symbols
/// first, then broad Unicode coverage, dingbats and finally ordinary text.
/// The host reads Apple Color Emoji separately, on the first uncovered symbol.
pub fn system_fallbacks() -> Vec<(Vec<u8>, u32)> {
    [
        "/System/Library/Fonts/Apple Symbols.ttf",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        "/System/Library/Fonts/ZapfDingbats.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
    ].into_iter().filter_map(read_system_face).collect()
}

const EMOJI_FONT: &str = "/System/Library/Fonts/Apple Color Emoji.ttc";

fn read_system_face(path: &str) -> Option<(Vec<u8>, u32)> {
    #[cfg(all(test, target_os = "macos"))]
    if path == EMOJI_FONT {
        emoji_tests::READS.set(emoji_tests::READS.get() + 1);
    }
    let bytes = std::fs::read(path).ok()?;
    for index in 0..8 {
        let face = Face::new(&bytes, index, 400).ok()?;
        if !face.is_italic() && (face.has_colour() || face.has_outlines()) {
            return Some((bytes, index));
        }
    }
    None
}

#[cfg(all(test, target_os = "macos"))]
mod emoji_tests {
    use super::*;

    thread_local! {
        pub(super) static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn host() -> Host {
        READS.set(0);
        let geist = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut host = Host::new(geist.to_vec(), 0).unwrap();
        for (font, index) in system_fallbacks() {
            host.add_fallback(font, index).unwrap();
        }
        host
    }

    #[test]
    fn outline_text_never_reads_the_colour_font() {
        let mut host = host();
        let ir = inuit_crepus::lower_for_inuit("span \"Open ⌘ ⏎\"\n").unwrap();
        let frame = host.frame(ir.as_bytes(), b"{}", 240., 80., 1.).unwrap();
        assert!(frame.records.iter().any(|r| r.op == inuit_scene::op::BLIT));
        assert!(frame.images.is_empty());
        assert_eq!(READS.get(), 0);
    }

    #[test]
    fn the_first_wave_reads_the_colour_font_once() {
        let mut host = host();
        assert_eq!(READS.get(), 0);
        let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/emoji/Wave.inui")).unwrap();
        for _ in 0..2 {
            let frame = host.frame(ir.as_bytes(), b"{}", 120., 68., 1.).unwrap();
            assert_eq!(READS.get(), 1);
            assert!(frame.records.iter().any(|r| r.op == inuit_scene::op::IMAGE));
            assert!(software(&frame).chunks_exact(4).any(|p| p[0] > p[2].saturating_add(80)));
        }
    }

    #[test]
    fn a_supplied_colour_font_needs_no_system_copy() {
        let mut host = host();
        host.add_fallback(std::fs::read(EMOJI_FONT).unwrap(), 0).unwrap();
        let ir = inuit_crepus::lower_for_inuit("span leading-4 \"🌊\"\n").unwrap();
        let frame = host.frame(ir.as_bytes(), b"{}", 120., 68., 1.).unwrap();
        assert_eq!(frame.images.len(), 1);
        assert_eq!(READS.get(), 0);
    }
}

/// The size rule shared with `inuit-host`: scale must be positive and the
/// scaled screen finite, at least one device pixel on each side and at most
/// 64 million pixels in all. NaN fails the comparisons and infinity exceeds
/// the limit on the product.
pub fn valid_size(width: f32, height: f32, scale: f32) -> bool {
    let w = width * scale;
    let h = height * scale;
    scale > 0.0 && w >= 1.0 && h >= 1.0 && w * h <= 67_108_864.0
}

/// Paints a frame with the processor and gives the picture, a row at a time.
///
/// A pixel is blue, green, red and an unused byte.
pub fn software(frame: &Frame<'_>) -> Vec<u8> {
    let width = frame.layout.width as usize;
    let height = frame.layout.height as usize;
    let Some(bytes) = width.checked_mul(4).and_then(|stride| stride.checked_mul(height)) else {
        return Vec::new();
    };
    let mut pixels = vec![0u8; bytes];
    let bands = if frame.records.iter().any(|r| r.operation() == inuit_scene::op::BEGIN && r.extra == 0) {
        bytes.min(256 * 1024)
    } else { 0 };
    let mut work = vec![0; scratch_bytes(frame.records) + bands];
    paint_with_scratch(
        frame.records,
        &(frame.pages.as_slice(), frame.images.as_slice()),
        &mut Target { pixels: &mut pixels, stride: width * 4, width: width as u32, height: height as u32 },
        &mut work,
    ).expect("allocated the filter workspace for this frame");
    pixels
}

/// Writes a picture as a PNG file.
///
/// A pixel of `bgra` is blue, green, red and an unused byte. The file is
/// written here in the PNG format: a header, the compressed rows, and an end.
pub fn write_png(path: &str, width: u32, height: u32, bgra: &[u8]) -> Result<(), String> {
    std::fs::write(path, png_bytes(width, height, bgra)).map_err(|error| format!("{path}: {error}"))
}

/// Encodes the same bytes as `write_png` without opening a file.
pub fn png_bytes(width: u32, height: u32, bgra: &[u8]) -> Vec<u8> {
    if let Some(png) = inuit_inaug::encode_png(width, height, bgra) { return png; }
    let stride = width as usize * 4;
    let mut rows = Vec::with_capacity((height as usize) * (stride + 1));
    for row in bgra.chunks_exact(stride) {
        rows.push(0);
        for pixel in row.chunks_exact(4) {
            rows.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&rows, 6);
    let mut png = Vec::new();
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let (w, h) = (width.to_be_bytes(), height.to_be_bytes());
    chunk(&mut png, b"IHDR", &[w[0], w[1], w[2], w[3], h[0], h[1], h[2], h[3], 8, 6, 0, 0, 0]);
    chunk(&mut png, b"IDAT", &packed);
    chunk(&mut png, b"IEND", &[]);
    png
}

/// Adds one part of a PNG file: its length, its name, its bytes and a check
/// sum of the two.
fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    let sum = crc32(&out[start..]);
    out.extend_from_slice(&sum.to_be_bytes());
}

/// The check sum a PNG file uses for each of its parts.
fn crc32(bytes: &[u8]) -> u32 {
    let mut sum = 0xffff_ffffu32;
    for byte in bytes {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            let odd = sum & 1;
            sum >>= 1;
            if odd == 1 {
                sum ^= 0xedb8_8320;
            }
        }
    }
    !sum
}

#[derive(Clone, Copy)]
enum ReaderTarget { Software, Live }

fn control_rect<'a>(frame: &'a Frame<'_>, target: ReaderTarget) -> impl FnMut(usize) -> Rect + 'a {
    let mut objects = inuit_scene::mesh::object_bounds(&frame.screen, &frame.layout);
    move |index| objects(index).unwrap_or_else(|| reader_rect(frame, index, frame.layout.nodes[index].rect, target))
}

fn reader_rect(frame: &Frame<'_>, index: usize, rect: Rect, target: ReaderTarget) -> Rect {
    // A control's own clip constrains its contents, not its layout box.
    let parent = frame.screen.nodes[index].parent as usize;
    if frame.layout.nodes[parent].clip.is_none() && !inuit_scene::transformed(&frame.screen, index) {
        // Preserve fractional sizes without a right-minus-left round trip.
        if !rect.is_empty() && rect.x >= 0. && rect.y >= 0.
            && rect.right() <= frame.layout.width && rect.bottom() <= frame.layout.height {
            return rect;
        }
        return rect.intersect(Rect::new(0., 0., frame.layout.width, frame.layout.height))
            .unwrap_or(Rect::ZERO);
    }
    // Clipping cannot bring an offscreen row back into view. A transform can.
    if (rect.y >= frame.layout.height || rect.bottom() <= 0.
        || rect.x >= frame.layout.width || rect.right() <= 0.)
        && rect.w >= 0. && rect.h >= 0. && !inuit_scene::transformed(&frame.screen, index)
    {
        return Rect::ZERO;
    }
    // Retain offscreen controls in reading order without a visible area.
    let Some(bounds) = inuit_scene::projected_rect(&frame.screen, &frame.layout, index, rect) else {
        return Rect::ZERO;
    };
    let edge = |v: f32| (v - 0.5).ceil().max(0.);
    let limit = |v: f32| match target {
        // A live centre exactly on the viewport edge is outside the hit area.
        ReaderTarget::Live if v.fract() > 0.5 => v.ceil(),
        _ => v.floor(),
    };
    let (width, height) = (limit(frame.layout.width), limit(frame.layout.height));
    if [bounds.x, bounds.y, bounds.w, bounds.h].iter().all(|v| v.fract() == 0.) {
        // Only a pixel scan can extend past the continuous viewport. Losing
        // the last row can move the left edge too, so rescan instead of cropping.
        if bounds.right() > width || bounds.bottom() > height {
            let clipped = Layout {
                width: width.min(frame.layout.width),
                height: height.min(frame.layout.height),
                ..frame.layout
            };
            return inuit_scene::projected_rect(&frame.screen, &clipped, index, rect).unwrap_or(Rect::ZERO);
        }
        return bounds;
    }
    // Projection preserves fractional edges when all four corners fit. The
    // guest reader counts pixel centres even between a scroll's corner arcs.
    let mut ancestors = std::iter::successors(Some(parent), |&i| {
        let next = frame.screen.nodes[i].parent as usize;
        (next != i).then_some(next)
    });
    if !ancestors.any(|i| inuit_scene::clip_radii(&frame.screen.nodes[i]).is_some())
        || inuit_scene::transformed(&frame.screen, index)
    {
        return bounds;
    }
    // Keep the host's unrestricted float range beyond exact half-pixels.
    let pixels = if width.max(height) <= (1 << 23) as f32 {
        inuit_inaug::reader_pixels(
            [bounds.x, bounds.y, bounds.right(), bounds.bottom()], [width as u32, height as u32],
        )
    } else { None };
    let [x, y, right, bottom] = pixels.map(|edges| edges.map(|v| v as f32)).unwrap_or_else(|| [
        edge(bounds.x), edge(bounds.y), edge(bounds.right()).min(width), edge(bounds.bottom()).min(height),
    ]);
    let (w, h) = (right - x, bottom - y);
    if w > 0. && h > 0. { Rect::new(x, y, w, h) } else { Rect::ZERO }
}

fn local_caret(frame: &Frame<'_>, index: usize) -> Option<Rect> {
    let caret = frame.layout.nodes[index].caret?;
    // Snap the local bar before projection, just as the scene draws it.
    let width = frame.screen.scale.max(1.).round();
    let top = caret.top.round();
    Some(Rect::new(caret.x.round(), top, width, caret.bottom.round() - top))
}

fn projected_caret(frame: &Frame<'_>, index: usize) -> Option<Rect> {
    projected_ink(frame, index, local_caret(frame, index)?)
}

fn projected_ink(frame: &Frame<'_>, index: usize, rect: Rect) -> Option<Rect> {
    let local = if frame.screen.nodes[index].style.clip {
        rect.intersect(frame.layout.nodes[index].rect)?
    } else { rect };
    inuit_scene::projected_rect(&frame.screen, &frame.layout, index, local)
}

fn selection_bounds(frame: &Frame<'_>, index: usize) -> Option<Rect> {
    let node = &frame.screen.nodes[index];
    let laid = &frame.layout.nodes[index];
    let project = |rect| projected_ink(frame, index, rect);
    if laid.cells().is_empty() {
        let caret = laid.caret?;
        let left = caret.anchor_x.min(caret.x).round();
        let right = caret.anchor_x.max(caret.x).round();
        let top = caret.top.round();
        return project(Rect::new(left, top, right - left, caret.bottom.round() - top));
    }
    let range = node.caret?.selection.range();
    if range.is_empty() { return None; }
    let (x, y) = laid.text_origin;
    // The endpoints can share a column even when whole rows are selected.
    laid.cells().iter().filter(|c| c.start < range.end && c.end > range.start).filter_map(|c| {
        let left = (x + c.left).round();
        let top = (y + c.top).round();
        project(Rect::new(left, top, (x + c.right).round() - left, (y + c.bottom).round() - top))
    }).reduce(|a, b| {
        let (left, top) = (a.x.min(b.x), a.y.min(b.y));
        Rect::new(left, top, a.right().max(b.right()) - left, a.bottom().max(b.bottom()) - top)
    })
}

/// The element tree of a frame as JSON. Every rectangle is in points.
/// Elements give layout boxes; accessibility and caret bounds are on screen.
pub fn tree_json(frame: &Frame<'_>) -> Value {
    let scale = frame.screen.scale;
    let points = |rect: Rect| {
        json!([rect.x / scale, rect.y / scale, rect.w / scale, rect.h / scale])
    };
    let elements: Vec<Value> = frame
        .screen
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let laid = frame.layout.nodes.get(index)?;
            let mut element = json!({
                "path": node.path,
                "key": node.key,
                "kind": kind_name(node.kind),
                "role": role_name(node.role),
                "rect": points(laid.rect),
                "text": node.text,
                "event": if node.event.is_empty() { Value::Null } else { json!(node.event) },
            });
            if laid.caret.is_some() {
                element["caret"] = json!({
                    "rect": projected_caret(frame, index).map(points),
                    "selection": points(selection_bounds(frame, index).unwrap_or(Rect::ZERO)),
                });
            }
            Some(element)
        })
        .collect();
    let mut accessibility = Vec::new();
    let mut bounds = links::Bounds::default();
    let mut control_rect = control_rect(frame, ReaderTarget::Software);
    visit(&frame.screen, 0, &mut |index, node| {
        if frame.screen.is_control_label(node) {
            return;
        }
        if let Some(parts) = frame.visible_parts(index, &mut bounds, ReaderTarget::Software) {
            for part in parts {
                accessibility.push(json!({
                    "path": part.path, "key": part.link.map_or(node.key, |l| l.key),
                    "role": if part.link.is_some() { "link" } else { "text" },
                    "name": part.text, "label": part.text, "rect": points(part.rect),
                    "focused": part.focused, "disabled": node.disabled || boxed(&frame.screen, node.parent), "pressed": false,
                }));
            }
            return;
        }
        if matches!(node.role, Role::Group | Role::Screen) && !node.semantics.is_some_and(|s| !s.html_for.is_empty() || !s.role.is_empty())
            || matches!(node.role, Role::List | Role::ListItem) && node.semantics.is_none()
            || node.role == Role::Image && node.name.is_empty() {
            return;
        }
        let name = label_of(&frame.screen, index);
        let mut entry = json!({
            "path": node.path, "key": node.key, "role": role_name(node.role),
            "name": name, "label": name, "rect": points(control_rect(index)),
            "focused": node.focused, "disabled": node.disabled, "pressed": node.pressed,
        });
        if node.role == Role::Input {
            entry["value"] = json!(if node.muted { "" } else { node.text });
        }
        if let Some(s) = node.semantics {
            if !s.role.is_empty() { entry["role"] = json!(s.role); }
            entry["required"] = json!(s.required);
            entry["invalid"] = json!(s.invalid);
            for (key, value) in [("formName", s.form_name), ("inputType", s.input_type), ("min", s.min),
                ("max", s.max), ("step", s.step), ("htmlFor", s.html_for)] {
                if !value.is_empty() { entry[key] = json!(value); }
            }
            if node.role != Role::Input && !s.value.is_empty() { entry["value"] = json!(s.value); }
            for (key, id) in [("labelFor", s.label_for), ("labelledBy", s.labelled_by)] {
                if id != 0 && let Some(target) = frame.screen.node(id) { entry[key] = json!(target.path); }
            }
        }
        accessibility.push(entry);
    });
    let warnings: Vec<Value> = frame
        .warnings()
        .into_iter()
        .map(|(node, text)| {
            json!({ "node": node, "path": frame.screen.nodes.get(node as usize).map_or("", |n| n.path), "text": text })
        })
        .collect();
    json!({
        "viewport": [frame.layout.width / scale, frame.layout.height / scale],
        "scale": scale,
        "warnings": warnings,
        "elements": elements,
        "accessibility": accessibility,
    })
}

/// The line a program prints when the button that has the focus of the
/// keyboard is pressed. Enter and Space press it, in a window and in a script.
///
/// `None` when the control that has the focus is not a button that can be
/// pressed: a disabled one is pressed nowhere. The line is the event of that
/// button alone, whoever lies over its middle. A mesh object must still
/// own a visible sample, even if it held focus before a resize.
pub fn focused_press(frame: &Frame<'_>, fields: &Fields) -> Option<Value> {
    focused_target(frame, fields, &mut control_rect(frame, ReaderTarget::Software)).map(Press::line)
}

enum Press<'a> {
    Node(&'a inuit_core::Node<'a>),
    Link(&'a inuit_core::tree::Link<'a>),
}

impl Press<'_> {
    fn line(self) -> Value {
        match self {
            Self::Node(node) => event_line(node),
            Self::Link(link) => links::event(link),
        }
    }
}

fn focused_target<'a>(frame: &'a Frame<'_>, fields: &Fields, rect: &mut impl FnMut(usize) -> Rect) -> Option<Press<'a>> {
    let path = fields.keyboard_focus()?;
    let anchor = fields.anchor()?;
    let index = anchor.node;
    let node = frame.screen.nodes.get(index)?;
    if node.disabled || boxed(&frame.screen, node.parent) { return None; }
    if let Some(end) = anchor.end {
        let run = node.inline.iter().find(|run| run.end == end)?;
        return run.link.filter(|link| link.path == path).map(Press::Link);
    }
    (node.path == path && node.role == Role::Button && node.is_pressable()
        && (!node.is_mesh_object() || !rect(index).is_empty()))
        .then_some(Press::Node(node))
}

/// A node of the screen as the last layout placed it.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// The key of the node with the keys of the nodes above it, joined with `/`.
    pub path: String,
    /// The key of the node alone.
    pub key: String,
    /// Where the node is, in points from the top left of the screen.
    pub rect: [f32; 4],
}

/// What a tap at a point reports, as the line a program prints.
///
/// `x` and `y` are in device pixels. A tap on a node that reports an event
/// gives that event with the key and the path of the node. Any other tap says
/// that it hit nothing, and names the key the tap was given.
pub fn tap_line(frame: &Frame<'_>, x: f32, y: f32, key: Value) -> Value {
    tap_target(frame, x, y).map(Press::line).unwrap_or_else(|| json!({ "type": "tap", "key": key, "hit": false }))
}

fn tap_target<'a>(frame: &'a Frame<'_>, x: f32, y: f32) -> Option<Press<'a>> {
    let hit = frame.hit(x, y)?;
    if let Some(link) = frame.link_at(hit, x, y) { return Some(Press::Link(link)); }
    frame.screen.node(frame.screen.pressable(hit)?).map(Press::Node)
}

/// The name of what a node is.
pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Stack => "stack",
        Kind::Text => "text",
        Kind::Button => "button",
        Kind::Spacer => "spacer",
        Kind::Divider => "divider",
        Kind::Scroll => "scroll",
        Kind::List => "list",
        Kind::ListItem => "listItem",
        Kind::Input => "input",
        Kind::Image => "image",
    }
}

/// The name of what a node means to a person who cannot see the screen.
pub fn role_name(role: Role) -> &'static str {
    inuit_layout::role_name(role)
}

fn event_line(node: &inuit_core::Node<'_>) -> Value {
    json!({ "type": "event", "event": node.event, "key": node.key, "path": node.path })
}

// Siblings share a run in storage. Follow child ranges for reading order.
fn visit(screen: &Screen<'_>, index: usize, f: &mut impl FnMut(usize, &inuit_core::Node<'_>)) {
    let node = &screen.nodes[index];
    f(index, node);
    for child in node.children() {
        visit(screen, child as usize, f);
    }
}

fn label_of(screen: &Screen<'_>, index: usize) -> String {
    let node = &screen.nodes[index];
    if !node.name.is_empty() {
        return node.name.to_owned();
    }
    if node.role != Role::Button {
        return node.text.to_owned();
    }
    let mut name = String::new();
    visit(screen, index, &mut |_, child| {
        if matches!(child.role, Role::Text | Role::Image) && !child.name.trim().is_empty() {
            if !name.is_empty() {
                name.push(' ');
            }
            name.push_str(child.name.trim());
        }
    });
    if name.is_empty() { node.key.to_owned() } else { name }
}

/// Live screens retain individual subtrees across changes. A plain host
/// can also switch templates and fonts, so it only replays exact matches.
#[derive(Default)]
struct Retained {
    bindings: Option<bindings::Bindings>,
    scroll: Option<bindings::Scroll>,
    independent: Option<bool>,
    presented: bool,
    updating: bool,
    viewport: (f32, f32, f32),
    // Layout borrows the saved runs, never the inputs. Keep just one input
    // per node even when a scroll replaces every placement at once.
    inputs: Vec<SavedInput>,
    nodes: Vec<Saved>,
    // Even moved nodes can lend their slices to the returned frame. Keep
    // those buffers separate from the metadata we can overwrite during save.
    runs: Vec<SavedRun>,
    pending: Vec<SavedRun>,
    memo: Vec<Memo>,
    starts: Vec<usize>,
}

struct Saved {
    index: u32,
    uses_layout_classes: bool,
    inline: Vec<inuit_core::tree::Inline<'static>>,
    text: String,
    layout: LayoutNode<'static>,
}

#[derive(Default)]
struct SavedRun {
    index: u32,
    paint_only: bool,
    cells: Vec<inuit_text::Cell>,
    plain_cells: Vec<inuit_text::Cell>,
    glyphs: Vec<inuit_text::Placed>,
    records: Option<Vec<DrawRecord>>,
}

// Keep the frame's node layout so a rebind can copy all styles at once.
// Saved owns the text and inline runs; no frame references survive here.
type SavedInput = inuit_core::Node<'static>;

fn inputs(node: inuit_core::Node<'_>) -> SavedInput {
    let inuit_core::Node { kind, role, axis, spacing, align, justify, style, disabled, focus_ring,
        scroll, muted, multiline, placeholder_color, caret, parent, first_child, child_count,
        semantics: _, classes: _, inline: _, text: _, name: _, focused: _, pressed: _,
        src: _, bind: _, event: _, key: _, path: _ } = node;
    SavedInput { kind, role, axis, spacing, align, justify, style, disabled, focus_ring,
        scroll, muted, multiline, placeholder_color, caret, parent, first_child, child_count,
        semantics: None, classes: &[], inline: &[], text: "", name: "", focused: false, pressed: false,
        src: "", bind: "", event: "", key: "", path: "" }
}

fn paint_runs(node: inuit_core::Node<'_>) -> impl Iterator<Item = inuit_core::tree::Inline<'static>> {
    node.inline.iter().map(|run| inuit_core::tree::Inline { link: None, ..*run })
}

impl Retained {
    fn install(&mut self) {
        // A cold frame replaces every node. Do not retain a second tree's
        // worth of staging space for subsequent single-row changes.
        if self.runs.is_empty() && !self.pending.is_empty() {
            self.runs = std::mem::take(&mut self.pending);
            return;
        }
        for saved in self.pending.drain(..) {
            let index = saved.index as usize;
            if saved.paint_only {
                self.runs[index].records = saved.records;
            } else {
                self.runs[index] = saved;
            }
        }
    }

    fn prepare(&mut self, screen: &Screen<'_>, width: f32, height: f32, first: Option<usize>, scroll_rebound: bool, shaped: &mut Shapings) {
        let viewport = (width, height, screen.scale);
        let count = screen.nodes.len();
        if self.viewport != viewport || self.nodes.len() != count {
            for (i, old) in self.nodes.iter().enumerate() {
                let style = &self.inputs[i].style;
                if !old.text.is_empty() && screen.nodes.get(i).is_none_or(|node| node.text != old.text || node.style != *style) {
                    shaped.retire(old, style, screen.nodes.get(i));
                }
            }
            self.viewport = viewport;
            // A resize invalidates every placement. No frame can borrow these
            // nodes now, so stage the new tree in the old tree's storage.
            if self.nodes.len() == count {
                self.nodes.clear();
                self.pending = std::mem::take(&mut self.runs);
                self.pending.clear();
            } else {
                self.inputs = Vec::with_capacity(count);
                self.nodes = Vec::with_capacity(count);
                self.runs = Vec::new();
                self.pending = Vec::with_capacity(count);
            }
            self.memo.clear();
            self.memo.resize_with(count, Memo::default);
            self.starts.resize(count, 0);
            trim_tree_buffer(&mut self.memo);
            trim_tree_buffer(&mut self.starts);
            return;
        }
        // A direct edit changes only uses of one offset. The matcher already
        // skipped every earlier use; an identical redraw starts at the end.
        let edit = first.zip(self.bindings.as_ref());
        // Parents precede children. Invalidate the path, not sibling rows.
        let range = edit.map_or(0..count, |(start, bindings)| start..bindings.text.len());
        for slot in range {
            let i = if let Some((start, bindings)) = edit {
                if bindings.text[slot][0] != bindings.text[start][0] { continue; }
                bindings.text_nodes[slot]
            } else { slot };
            let (node, old) = (&screen.nodes[i], &self.nodes[i]);
            // A scroll rebind restores every other input, including classes.
            // Placement still checks the new origin and clip of each moved row.
            let prior = &self.inputs[i];
            if scroll_rebound && node.scroll == prior.scroll { continue; }
            let same_text = node.text == old.text;
            // Only a direct edit proves the omitted classes stayed the same.
            // A branch switch can remove a grid or placement as well as add one.
            let classes_match = first.is_some() || (!old.uses_layout_classes && !inuit_layout::uses_layout_classes(node, screen.scale));
            // A picture may change dimensions without changing its name.
            let current = inputs(*node);
            if classes_match && node.kind != Kind::Image && same_text && paint_runs(*node).eq(old.inline.iter().copied())
                && current == (SavedInput { caret: node.caret, ..*prior })
            {
                if node.caret == prior.caret { continue; }
                self.memo[i].invalidate_caret();
            } else {
                // Fields and conditional labels change without a direct rebind.
                // Sibling rows own their laid glyphs even when they share a key.
                if !old.text.is_empty() && (!same_text || node.style != prior.style) {
                    shaped.retire(old, &prior.style, Some(node));
                }
                self.memo[i] = Memo::default();
            }
            let mut at = i;
            while at != 0 {
                at = screen.nodes[at].parent as usize;
                self.memo[at] = Memo::default();
            }
        }
    }

    fn save(
        nodes: &mut Vec<Saved>, runs: &[SavedRun], pending: &mut Vec<SavedRun>,
        prior: &mut Vec<SavedInput>, memo: &[Memo], starts: &[usize],
        screen: &Screen<'_>, layout: &Layout<'_>, records: &[DrawRecord],
    ) {
        let read = |i: usize| {
            #[cfg(test)]
            SAVE_READS.set(SAVE_READS.get() + 1);
            (screen.nodes[i], layout.nodes[i])
        };
        for (i, entry) in memo.iter().enumerate() {
            if entry.reused() { continue; }
            let (node, laid) = read(i);
            let saved = Saved {
                index: i as u32,
                uses_layout_classes: inuit_layout::uses_layout_classes(&node, screen.scale),
                text: match nodes.get_mut(i) {
                    Some(old) if old.text == node.text => std::mem::take(&mut old.text),
                    _ => node.text.to_owned(),
                },
                inline: paint_runs(node).collect(),
                layout: LayoutNode { plain_cells: &[], text: laid.text.map(|t| TextLayout { glyphs: &[], cells: &[], ..t }), ..laid },
            };
            if i == nodes.len() { nodes.push(saved); } else { nodes[i] = saved; }
            if i == prior.len() { prior.push(inputs(node)); } else { prior[i] = inputs(node); }
            let end = starts.get(i + 1).copied().unwrap_or(records.len());
            // The mesh paints its children's fills. Their empty runs would
            // hide ordinary boxes if a branch later drops the triangles.
            let mesh_fill = starts[i] == end && node.style.background.is_some() && node.is_mesh_object();
            let draws = (layout.paint_indices.is_empty() && !mesh_fill).then(|| &records[starts[i]..end]);
            let (glyphs, cells) = laid.text.map_or((&[][..], &[][..]), |t| (t.glyphs, t.cells));
            // A scroll can move a row without changing any of its text.
            // Keep the borrowed buffers even when the draw positions change.
            let mut run = SavedRun { index: i as u32, ..SavedRun::default() };
            if let Some(old) = runs.get(i) && same_slice(&old.glyphs, glyphs)
                && same_slice(&old.cells, cells) && same_slice(&old.plain_cells, laid.plain_cells)
            {
                if draws.is_none_or(|r| r.is_empty()) && old.records.as_deref() == draws { continue; }
                run.paint_only = true;
            } else {
                run.glyphs = glyphs.to_vec();
                run.cells = cells.to_vec();
                run.plain_cells = laid.plain_cells.to_vec();
            }
            run.records = draws.map(<[_]>::to_vec);
            if pending.len() == pending.capacity() {
                let capacity = (pending.len() + 1).next_power_of_two().max(8).min(memo.len());
                pending.reserve_exact(capacity - pending.len());
            }
            pending.push(run);
        }
    }
}

fn same_slice<T>(old: &[T], new: &[T]) -> bool {
    (old.is_empty() && new.is_empty()) || std::ptr::eq(old, new)
}

impl<'f> BorrowedHost<'f> {
    /// The folder that a screen's pictures are read beside, when their names
    /// are relative. It is the folder of the screen's file.
    pub fn set_folder(&mut self, folder: impl Into<std::path::PathBuf>) {
        self.replay = None;
        let folder = folder.into();
        if self.folder != folder {
            self.pictures.clear();
            self.folder = folder;
        }
    }

    /// A host that draws with face number `index` of a font file.
    ///
    /// The host owns the bytes of the font and gives them back when it is
    /// dropped.
    pub fn new(font: Vec<u8>, index: u32) -> Result<Self, String> {
        Self::with_room(font, index, HOST_ROOM)
    }

    /// A host like [`Self::new`], with `room` bytes of working memory.
    ///
    /// The default arena is 4 MiB. If a frame runs out of room, the error
    /// reports how many bytes the failed allocation needed. Use
    /// [`Self::grow_room_for`] to enlarge the arena and retry the frame.
    pub fn with_room(font: Vec<u8>, index: u32, room: usize) -> Result<Self, String> {
        let owned = FontBytes::new(font);
        // SAFETY: the bytes are lent to the host alone, which keeps them in
        // its last field.
        let mut host = Self::make(unsafe { owned.lend() }, index, room)?;
        host.owned.push(owned);
        Ok(host)
    }

    /// A host that draws with face number `index` of a font file it borrows
    /// for as long as the host lives.
    pub fn from_font(font: &'f [u8], index: u32) -> Result<Self, String> {
        Self::make(font, index, HOST_ROOM)
    }

    /// Makes room for a frame that failed because the host's working memory
    /// was too small and said it needed at least `needed` bytes. The room at
    /// least doubles, as it does for an edit of the field editor, and is never
    /// more than `max` bytes or less than it was.
    ///
    /// Returns false and keeps the room when the frame needs more than `max`
    /// bytes or when the memory could not be obtained. The room is the working
    /// memory one frame is laid out in. It is not all the memory a host uses:
    /// its fonts, glyph masks and caches take more.
    pub fn grow_room_for(&mut self, needed: usize, max: usize) -> bool {
        if needed > max {
            return false;
        }
        let room = needed.max(self.arena.len().saturating_mul(2)).min(max);
        if room <= self.arena.len() {
            return false;
        }
        let mut arena = Vec::new();
        if arena.try_reserve_exact(room).is_err() {
            return false;
        }
        arena.resize(room, 0);
        self.arena = arena.into_boxed_slice();
        true
    }

    fn make(font: &'f [u8], index: u32, room: usize) -> Result<Self, String> {
        let sans = Font::new(font, index)?;
        Ok(Self {
            atlas: Atlas::new(font, index, 1024),
            tried_emoji: false,
            sans,
            bold: None,
            mono: None,
            serif: None,
            serif_bold: None,
            pictures: Vec::new(),
            picture_scale: 1.0,
            folder: std::path::PathBuf::from("."),
            arena: vec![0u8; room].into_boxed_slice(),
            rounding: Rounding::Fractional,
            align_baselines: false,
            replay: None,
            owned: Vec::new(),
            shaped: Shapings::default(),
        })
    }

    /// Keeps the bytes of a font the host is given, and lends them to
    /// `install`, which makes the host draw with them from now on.
    fn keep(&mut self, font: Vec<u8>, install: impl FnOnce(&mut Self, &'f [u8]) -> Result<(), String>) -> Result<(), String> {
        let owned = FontBytes::new(font);
        // SAFETY: the bytes are lent to the host alone, which keeps them in
        // its last field.
        let lent = unsafe { owned.lend() };
        install(self, lent)?;
        self.owned.push(owned);
        Ok(())
    }

    /// Gives the sans family its bold weight: face number `index` of a font file.
    ///
    /// A text of weight [`inuit_text::BOLD_FROM`] or more is drawn with it from
    /// the next frame on, and the other weights with the font of [`Self::new`].
    /// A variable font needs no bold file: it gives every weight itself.
    pub fn set_bold_font(&mut self, font: Vec<u8>, index: u32) -> Result<(), String> {
        self.keep(font, |host, font| host.borrow_bold_font(font, index))
    }

    pub fn borrow_bold_font(&mut self, font: &'f [u8], index: u32) -> Result<(), String> {
        let bold = Font::new(font, index)?;
        self.bold = Some(bold);
        self.renew_atlas();
        Ok(())
    }

    /// Gives the host a monospace font: face number `index` of a font file.
    ///
    /// Text of the monospace family is drawn with it from the next frame on.
    pub fn set_mono_font(&mut self, font: Vec<u8>, index: u32) -> Result<(), String> {
        self.keep(font, |host, font| host.borrow_mono_font(font, index))
    }

    pub fn borrow_mono_font(&mut self, font: &'f [u8], index: u32) -> Result<(), String> {
        let mono = Font::new(font, index)?;
        self.mono = Some(mono);
        self.renew_atlas();
        Ok(())
    }

    /// Draw `font-serif` with this face instead of the sans family.
    pub fn set_serif_font(&mut self, font: Vec<u8>, index: u32) -> Result<(), String> {
        self.keep(font, |host, font| host.borrow_serif_font(font, index))
    }

    /// Borrow a serif face for the lifetime of the host. A variable face
    /// supplies every weight, even when a separate bold face is registered.
    pub fn borrow_serif_font(&mut self, font: &'f [u8], index: u32) -> Result<(), String> {
        let serif = Font::exact(font, index)?;
        self.atlas.set_serif_font(font, index)
            .map_err(|_| "the file is not a TrueType or OpenType font".to_string())?;
        self.serif = Some(serif);
        self.replay = None;
        self.shaped.clear();
        Ok(())
    }

    /// Supply a bold companion for a static serif face at [`inuit_text::BOLD_FROM`] and above.
    pub fn set_serif_bold_font(&mut self, font: Vec<u8>, index: u32) -> Result<(), String> {
        self.keep(font, |host, font| host.borrow_serif_bold_font(font, index))
    }

    /// Borrow the bold companion instead of transferring its bytes to the host.
    pub fn borrow_serif_bold_font(&mut self, font: &'f [u8], index: u32) -> Result<(), String> {
        let bold = Font::exact(font, index)?;
        self.atlas.set_serif_bold_font(font, index)
            .map_err(|_| "the file is not a TrueType or OpenType font".to_string())?;
        self.serif_bold = Some(bold);
        self.replay = None;
        self.shaped.clear();
        Ok(())
    }

    /// Tries this face after the text's own font and all earlier fallbacks.
    pub fn add_fallback(&mut self, font: Vec<u8>, index: u32) -> Result<(), String> {
        self.keep(font, |host, font| host.borrow_fallback(font, index))
    }

    pub fn borrow_fallback(&mut self, font: &'f [u8], index: u32) -> Result<(), String> {
        if !Face::new(font, index, 400).is_ok_and(|face| face.has_colour() || face.has_outlines()) {
            return Err("the fallback font has no readable outlines or colour tables".into());
        }
        self.atlas.add_fallback(font, index)
            .map_err(|_| "too many fallback fonts".to_string())?;
        // A fallback can supply a glyph that a shaping made before it lacks.
        self.replay = None;
        self.shaped.clear();
        Ok(())
    }

    /// Makes the atlas anew with the fonts the host has. The masks drawn so
    /// far are made again on the next frame.
    fn renew_atlas(&mut self) {
        let bold = self.bold.as_ref().map(|font| (font.data, font.index));
        let mono = self.mono.as_ref().map(|font| (font.data, font.index));
        self.atlas.set_family_fonts(bold, mono);
        // Every shaping was made with the fonts there were before.
        self.replay = None;
        self.shaped.clear();
    }

    /// Round shared layout edges to whole logical points before painting and input.
    /// Measurement and flex distribution keep their fractional coordinates.
    pub fn with_rounded_layout(mut self) -> Self {
        self.rounding = Rounding::Logical;
        self.replay = None;
        self
    }

    /// Round child offsets to device pixels relative to each parent. Size
    /// each box from its two original screen edges, not its rounded origin.
    pub fn with_device_layout(mut self) -> Self {
        self.rounding = Rounding::Device;
        self.replay = None;
        self
    }

    /// Snap plain text blocks to device pixels, center ascent and descent
    /// within each line and floor the baseline. Does not change measurement.
    pub fn with_aligned_baselines(mut self) -> Self {
        self.align_baselines = true;
        self.replay = None;
        self
    }

    /// Select the binding's line breaks for this host only, even when Cargo unifies features.
    #[cfg(feature = "gpui-wrap")]
    #[doc(hidden)]
    pub fn with_gpui_wrapping(mut self) -> Self {
        self.shaped.clear();
        self.shaped.wrapping = Wrapping::Gpui { scale: 1. };
        self.shaped.gpui = Some(Box::default());
        self.replay = None;
        self
    }

    /// Align line starts to device pixels and rasterize glyphs at quarter-pixel x offsets.
    pub fn with_quarter_pixel_text(mut self) -> Self {
        self.atlas.enable_quarter_pixels();
        self.replay = None;
        self
    }

    /// Reads View IR with its context, lays it out and writes its records.
    ///
    /// `width` and `height` are in points, and `scale` is device pixels per
    /// point. The frame borrows from this host until the next frame.
    pub fn frame<'a>(
        &'a mut self,
        ir: &'a [u8],
        context: &'a [u8],
        width: f32,
        height: f32,
        scale: f32,
    ) -> Result<Frame<'a>, FrameError> {
        self.make_frame(ir, context, width, height, scale, true, None)
    }

    fn make_frame<'a>(
        &'a mut self,
        ir: &'a [u8],
        context: &'a [u8],
        width: f32,
        height: f32,
        scale: f32,
        headless: bool,
        mut cache: Option<&'a mut Retained>,
    ) -> Result<Frame<'a>, FrameError> {
        if !valid_size(width, height, scale) {
            return Err(FrameError::Size);
        }
        let viewport = (width, height, scale);
        if headless && self.replay.as_ref().is_some_and(|last| last.matches(ir, context, viewport)) {
            return self.replay.as_ref().expect("matching snapshot").frame(&mut self.arena, &self.atlas);
        }
        self.replay = None;
        let tried_emoji = self.tried_emoji;
        let scratch = &mut Scratch::new(&mut *self.arena);
        let mut secure_fields = Vec::new();
        let mut rebound = None;
        let scroll = cache.as_deref_mut().and_then(|cache| cache.scroll.take());
        if let Some(cache) = cache.as_deref_mut() {
            cache.install();
            // A scroll rebind restores every row and checks all non-scroll data,
            // so it can use the hit-test pass before controls have been published.
            let presented = std::mem::take(&mut cache.presented);
            if (presented || scroll.is_some()) && cache.viewport == viewport && let Some(bindings) = &mut cache.bindings {
                rebound = bindings.rebind(&cache.nodes, &cache.inputs, context, scale, scratch, scroll.as_ref())?;
            }
        }
        let scroll_rebound = scroll.is_some() && rebound.is_some();
        let (screen, rows, first) = if let Some(frame) = rebound {
            frame
        } else {
            let mut rows = &[][..];
            let mut field = |path, text| secure_fields.push((path, text));
            let view = inuit_core::lower::Viewport { width, scale };
            let mut points = &[][..];
            let mut escaped = bindings::Escaped::default();
            let previous = cache.as_ref().and_then(|c| c.bindings.as_ref());
            let mut observe = |s, at, len| escaped.observe(previous, context, s, at, len);
            let track = cache.is_some() && scroll.is_none() && context.len() <= 256 * 1024 && inuit_inaug::binding().is_some();
            let (screen, direct) = inuit_core::lower::read_with_source(ir, Some(context), view, scratch,
                (!headless).then_some(&mut rows), (!matches!(self.shaped.wrapping, Wrapping::Native)).then_some(&mut points),
                track.then_some(&mut observe), &mut field)?;
            // Direct rebinds preserve the tree and its font sizes. A fresh
            // read can change points without changing any device style.
            #[cfg(feature = "gpui-wrap")]
            if let Some(state) = &mut self.shaped.gpui && state.points.as_ref() != points {
                state.points = points.into();
                if let Some(cache) = cache.as_deref_mut() { cache.memo.fill_with(Memo::default); }
            }
            if let Some(cache) = cache.as_deref_mut() {
                cache.bindings = if direct || scroll.is_some() {
                    bindings::Bindings::capture(&screen, rows, context, scratch, scroll.as_ref(), escaped)
                } else { None };
            }
            (screen, Some(rows), None)
        };
        let reused = first.is_some();
        if self.picture_scale != scale {
            self.pictures.clear();
            self.picture_scale = scale;
        }
        // Equal device widths at different scales can have different logical breaks.
        #[cfg(feature = "gpui-wrap")]
        if let Wrapping::Gpui { scale: old } = self.shaped.wrapping && old != scale {
            self.shaped.clear();
            self.shaped.wrapping = Wrapping::Gpui { scale };
        }
        let mut measurer = Measurer {
            input_stops: Vec::new(),
            sans: &mut self.sans,
            bold: self.bold.as_mut(),
            mono: self.mono.as_mut(),
            serif: self.serif.as_mut(),
            serif_bold: self.serif_bold.as_mut(),
            atlas: &mut self.atlas,
            tried_emoji: &mut self.tried_emoji,
            owned: &mut self.owned,
            held: screen.images,
            next_inline: 0,
            pictures: &mut self.pictures,
            next_picture: 0,
            scale,
            folder: &self.folder,
            shaped: &mut self.shaped,
        };
        // Prewarm labels before a field can populate the cold cache.
        parallel::prewarm(&screen, &mut measurer);
        // Plain ASCII fields share their shaping with layout. Inline layout
        // shapes its own runs, including at direction changes.
        let mut runs = inuit_text::shaping::Runs::default();
        for (index, node) in screen.nodes.iter().enumerate() {
            if node.kind != Kind::Input || node.multiline || node.muted || node.text.is_empty() { continue; }
            let kept;
            let shared = node.text.is_ascii() && node.inline.is_empty();
            let logical = shared && measurer.shaped.wrapping.segments(&node.style);
            let field_runs = if shared {
                (_, _, kept) = measurer.shaping(index as u32, node.text, &node.style);
                match &kept { Ok(shaping) => &shaping.runs, Err(runs) => runs }
            } else {
                let (face, fallbacks) = measurer.faces(node.text, node.style.family, node.style.font_weight, node.style.axes);
                inuit_text::shaping::shape(face, fallbacks, node.text, node.style.font_size, &mut runs);
                &runs
            };
            let mut stops = inuit_text::shaping::stops_spaced(node.text, field_runs, node.style.letter_spacing);
            if logical {
                for stop in &mut stops { stop.x *= scale; }
            }
            measurer.input_stops.push((index as u32, stops));
        }
        let mut update = None;
        let mut rebound: &[Memo] = &[];
        // Resolve inline pictures and files together in Measurer::image_size.
        let view = Screen { images: &[], ..screen };
        let saved_pages = measurer.pictures.len();
        let layout = if let Some(cache) = cache {
            cache.prepare(&screen, width, height, first, scroll_rebound, measurer.shaped);
            let count = cache.nodes.len().min(cache.runs.len());
            let layout = inuit_layout::layout_cached_by(&view, width * scale, height * scale, &mut measurer, scratch, &mut cache.memo, count, &|i| {
                let old = cache.nodes[i].layout;
                let run = &cache.runs[i];
                LayoutNode {
                    text: old.text.map(|t| TextLayout { glyphs: &run.glyphs, cells: &run.cells, ..t }),
                    plain_cells: &run.plain_cells,
                    ..old
                }
            });
            if self.rounding == Rounding::Device && let Ok(current) = &layout {
                // An ancestor can move while a descendant stays at the same
                // fractional coordinate. Borrow the run offsets until paint.
                for (i, old) in cache.nodes.iter().enumerate() {
                    let node = &screen.nodes[i];
                    let moved = i != 0 && cache.starts[node.parent as usize] != 0;
                    if moved { cache.memo[i].invalidate_paint(); }
                    cache.starts[i] = usize::from(moved || old.layout.rect != current.nodes[i].rect
                        || cache.inputs[i].parent != node.parent || cache.inputs[i].style.clip != node.style.clip);
                }
            }
            if reused { rebound = &cache.memo; }
            update = Some((&cache.runs, &cache.memo, &mut cache.starts, &mut cache.pending, &mut cache.inputs, &mut cache.nodes));
            layout
        } else {
            inuit_layout::layout(&view, width * scale, height * scale, &mut measurer, scratch)
        }.inspect_err(|_| measurer.pictures.truncate(saved_pages))?;
        let input_stops = measurer.input_stops;
        // Placement reuse needs the original fractional sizes and offsets, not
        // the edges shared by this frame's masks, accessibility and hit tests.
        let measured = layout;
        let layout = if self.rounding != Rounding::Fractional {
            let nodes = scratch.put_slice_mut(measured.nodes).inspect_err(|_| self.pictures.truncate(saved_pages))?;
            if self.rounding == Rounding::Device {
                device_layout(&screen, measured.nodes, nodes);
            } else {
                round_layout(nodes, scale);
            }
            Layout { nodes, ..measured }
        } else { measured };
        // Only a successful layout can release old files. Paint resolves image
        // nodes by name after compaction, even when other runs are replayed.
        trim_pictures(&mut self.pictures, &screen);
        let runs: Vec<_> = update.as_ref().map_or_else(Vec::new, |(nodes, memo, ..)| {
            nodes.iter().zip(memo.iter()).map(|(old, memo)| {
                // Only direct edits prove that an empty run still has the
                // same ancestors, event state and viewport as the last draw.
                old.records.as_deref().filter(|run| memo.reused() && (reused || !run.is_empty()))
            }).collect()
        });
        let records = inuit_scene::viewport_record_buffer_cached(&screen, &layout, scratch, &runs)?;
        let mut images = pages(screen.images, &self.pictures);
        let mut pictures = Pictures { held: screen.images, next_inline: 0, read: &self.pictures, next: 0 };
        let mut masks = masks::prepare(&mut self.atlas, &screen, &layout);
        if self.align_baselines { masks.align_baselines(); }
        let count = if let Some((old, memo, starts, pending, prior, nodes)) = update {
            inuit_scene::build_viewport_cached(&screen, &layout, &mut masks, &mut pictures, scratch, records, &runs, starts,
                |starts, draws| Retained::save(nodes, old, pending, prior, memo, starts, &screen, &measured, draws))?
        } else {
            inuit_scene::build_viewport(&screen, &layout, &mut masks, &mut pictures, scratch, records)?
        };
        drop(masks);
        let records = &mut records[..count];
        // Retain atlas numbers in cached runs. Only this frame knows how many
        // ordinary pictures precede its colour glyphs.
        if self.atlas.has_pictures() {
            use inuit_scene::op;
            let mut used = std::collections::BTreeMap::new();
            for draw in records.iter_mut().filter(|r| r.operation() == op::BLIT) {
                let Some(mut image) = self.atlas.picture(draw.extra) else { continue };
                let opacity = inuit_core::color::alpha(draw.color);
                let page = used.entry((draw.extra, opacity));
                draw.op = (draw.clip_index() << 8) | op::IMAGE;
                draw.color = 0;
                draw.detail = [0., 0., image.width as f32, image.height as f32];
                draw.extra = match page {
                    std::collections::btree_map::Entry::Occupied(entry) => *entry.get(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        if opacity != 255 {
                            let pixels = scratch.put_slice_mut(image.pixels)?;
                            inuit_inaug::fade_rgba(pixels, opacity);
                            image.pixels = pixels;
                        }
                        let index = images.len() as u32;
                        images.push(image);
                        *entry.insert(index)
                    }
                };
            }
        }
        let pages = self
            .atlas
            .pages()
            .iter()
            .map(|page| MaskPage { width: page.width, height: page.height, pixels: page.data.as_slice() })
            .collect();
        let marks = self.atlas.pages().iter().map(|page| page.mark).collect();
        let frame = Frame { screen, layout, records, pages, marks, images, input_stops, secure_fields, rebound, scroll_rebound, rows };
        if headless && tried_emoji == self.tried_emoji {
            self.replay = replay::Replay::capture(ir, context, viewport, &frame);
        }
        Ok(frame)
    }
}

fn device_layout(screen: &Screen<'_>, measured: &[LayoutNode<'_>], nodes: &mut [LayoutNode<'_>]) {
    // Parents precede their children. Read local offsets from the unrounded
    // tree and add them to the parent's final location exactly once.
    for (i, node) in screen.nodes.iter().enumerate() {
        let parent = node.parent as usize;
        let origin = measured[parent].rect;
        let placed = nodes[parent].rect;
        let raw = measured[i].rect;
        let [x, y, w, h] = inuit_inaug::device_rect(
            [raw.x, raw.y, raw.w, raw.h], [origin.x, origin.y], [placed.x, placed.y],
        ).unwrap_or_else(|| [
            placed.x + (raw.x - origin.x).round(), placed.y + (raw.y - origin.y).round(),
            raw.right().round() - raw.x.round(), raw.bottom().round() - raw.y.round(),
        ]);
        let rect = Rect::new(x, y, w, h);
        let clip = if i == 0 { None } else { nodes[parent].clip };
        let out = &mut nodes[i];
        out.rect = rect;
        out.clip = if node.style.clip { inuit_layout::clipped(clip, rect) } else { clip };
        if out.text.is_some() {
            let (dx, dy) = (rect.x - raw.x, rect.y - raw.y);
            out.text_origin.0 += dx;
            out.text_origin.1 += dy;
            if let Some(caret) = &mut out.caret {
                caret.x += dx;
                caret.anchor_x += dx;
                caret.top += dy;
                caret.bottom += dy;
                caret.marked = caret.marked.map(|(a, b)| (a + dx, b + dx));
            }
        }
    }
}

fn round_layout(nodes: &mut [LayoutNode<'_>], scale: f32) {
    let math = inuit_inaug::math();
    let edge = |value: f32| {
        if let Some(math) = math {
            // SAFETY: the function reads and returns only f32 bits.
            return f32::from_bits(unsafe { (math.snap)(value.to_bits(), scale.to_bits()) });
        }
        let points = value / scale;
        if points.abs() >= 8388608. { value } else { points.round() * scale }
    };
    let rect = |r: Rect| {
        let (x, y) = (edge(r.x), edge(r.y));
        Rect::new(x, y, edge(r.right()) - x, edge(r.bottom()) - y)
    };
    // Keep glyph origins, selections and carets together on the text engine's
    // subpixel grid. Only boxes and clips share these logical edges.
    for node in nodes {
        node.rect = rect(node.rect);
        node.clip = node.clip.map(rect);
    }
}

fn trim_pictures(files: &mut Vec<(String, inuit_image::Image)>, screen: &Screen<'_>) {
    const BUDGET: usize = 4 * 1024 * 1024;
    let bytes = |entry: &(String, inuit_image::Image)| {
        std::mem::size_of_val(entry) + entry.0.capacity() + entry.1.pixels.capacity()
    };
    if files.iter().map(bytes).sum::<usize>() <= BUDGET { return; }

    // Include clipped and reused nodes, not just calls to image_size or visible draws.
    let mut next = 0;
    let names = screen.nodes.iter()
        .filter(move |n| n.kind == Kind::Image && inline_picture(screen.images, &mut next, n.src).is_none())
        .map(|n| n.src);
    // A large list still in decode order has no spare pages to evict.
    if names.clone().eq(files.iter().map(|(name, _)| name.as_str())) { return; }
    let current: std::collections::HashSet<_> = names.collect();
    let live = files.iter().filter(|(name, _)| current.contains(name.as_str())).map(bytes).sum();
    let mut spare = BUDGET.saturating_sub(live);
    // Keep earlier pages in spare space so a loop just over budget still gets hits.
    files.retain(|entry| {
        if current.contains(entry.0.as_str()) { return true; }
        if bytes(entry) > spare { return false; }
        spare -= bytes(entry);
        true
    });
}

/// The pictures a frame draws: the pixels the context holds, then the files
/// read beside the screen. Every picture is a page, numbered in this order.
struct Pictures<'p, 'a> {
    held: &'a [ScreenImage<'a>],
    next_inline: usize,
    read: &'p [(String, inuit_image::Image)],
    next: usize,
}

// Layout and paint usually visit files in the order layout first decoded them.
// Each pass checks its own hint by name, since pictures can move or repeat.
fn picture_index(read: &[(String, inuit_image::Image)], next: &mut usize, name: &str) -> Option<usize> {
    let index = if read.get(*next).is_some_and(|(held, _)| held == name) {
        *next
    } else {
        read.iter().position(|(held, _)| held == name)?
    };
    *next = index + 1;
    Some(index)
}

impl ImageSource for Pictures<'_, '_> {
    fn image(&mut self, name: &str) -> Option<(u32, u32, u32)> {
        if let Some(image) = inline_picture(self.held, &mut self.next_inline, name) { return Some(image); }
        let position = picture_index(self.read, &mut self.next, name)?;
        let read = &self.read[position].1;
        Some((self.held.len() as u32 + position as u32, read.width, read.height))
    }
}

/// One page for every picture the frame can draw, in the order `Pictures`
/// numbers them.
fn pages<'a>(held: &'a [ScreenImage<'a>], read: &'a [(String, inuit_image::Image)]) -> Vec<RgbaPage<'a>> {
    held.iter()
        .map(|held| RgbaPage { width: held.width, height: held.height, pixels: held.pixels })
        .chain(read.iter().map(|(_, read)| RgbaPage { width: read.width, height: read.height, pixels: &read.pixels }))
        .collect()
}

/// Layout resolves context pictures first. Cache decoded files and data addresses.
fn picture(
    read: &mut Vec<(String, inuit_image::Image)>,
    next: &mut usize,
    folder: &std::path::Path,
    name: &str,
    scale: f32,
) -> Option<(u32, u32)> {
    let position = if let Some(position) = picture_index(read, next, name) {
        position
    } else {
        let bytes = read_picture(name, folder)?;
        let source = if name.starts_with("data:") { "embedded picture" } else { name };
        let report = |element: &str| eprintln!("{source}: skipped SVG element <{element}>");
        let decoded = if name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("svg"))
            || name.starts_with("data:image/svg+xml;")
        {
            inuit_image::decode_svg(&bytes, scale, report)
        } else {
            inuit_image::decode_at_scale(&bytes, scale, report)
        }.inspect_err(|error| eprintln!("{source}: {error:?}")).ok()?;
        read.push((name.to_string(), decoded));
        *next = read.len();
        read.len() - 1
    };
    let decoded = &read[position].1;
    Some((decoded.width, decoded.height))
}

/// The bytes of a picture: a file beside the screen, or a data address that
/// holds the picture as base64 text.
fn read_picture(name: &str, folder: &std::path::Path) -> Option<Vec<u8>> {
    if name.starts_with("path:") || name.contains("://") || name.starts_with("//") { return None; }
    if let Some(rest) = name.strip_prefix("data:") {
        let encoded = rest.split_once("base64,")?.1;
        return Some(unbase64(encoded));
    }
    let path = std::path::Path::new(name);
    let path = if path.is_absolute() { path.to_path_buf() } else { folder.join(path) };
    std::fs::read(path).ok()
}

/// Decodes base64 text, ignoring characters that are not part of it.
fn unbase64(text: &str) -> Vec<u8> {
    let mut out = vec![0; text.len() - text.len().div_ceil(4)];
    if let Some(written) = inuit_inaug::decode_base64(text.as_bytes(), &mut out) {
        out.truncate(written);
        return out;
    }
    out.clear();
    let value = |byte: u8| match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => 255,
    };
    let mut group = [255u8; 4];
    let mut count = 0;
    for byte in text.bytes() {
        let digit = value(byte);
        if digit == 255 {
            continue;
        }
        group[count] = digit;
        count += 1;
        if count == 4 {
            out.extend_from_slice(&[(group[0] << 2) | (group[1] >> 4), ((group[1] & 15) << 4) | (group[2] >> 2), ((group[2] & 3) << 6) | group[3]]);
            count = 0;
        }
    }
    if count > 1 {
        out.push((group[0] << 2) | (group[1] >> 4));
    }
    if count > 2 {
        out.push(((group[1] & 15) << 4) | (group[2] >> 2));
    }
    out
}

#[test]
fn embedded_picture_bytes() {
    let folder = std::path::Path::new(".");
    for (text, bytes) in [
        ("", &b""[..]),
        ("Z", b""),
        ("Zg==", b"f"),
        ("Zm8", b"fo"),
        ("Z=m 9\nv🦀YmFy", b"foobar"),
        ("+/8=", b"\xfb\xff"),
    ] {
        let address = format!("data:image/png;base64,{text}");
        assert_eq!(read_picture(&address, folder).as_deref(), Some(bytes));
    }
}

/// The part of a host that measures text. It is separate so that it can be
/// lent to the layout engine while the arena is lent too.
struct Measurer<'h, 'f> {
    input_stops: Vec<(u32, Vec<inuit_text::shaping::Stop>)>,
    sans: &'h mut Font<'f>,
    bold: Option<&'h mut Font<'f>>,
    mono: Option<&'h mut Font<'f>>,
    serif: Option<&'h mut Font<'f>>,
    serif_bold: Option<&'h mut Font<'f>>,
    atlas: &'h mut Atlas<'f>,
    tried_emoji: &'h mut bool,
    owned: &'h mut Vec<FontBytes>,
    held: &'h [ScreenImage<'h>],
    next_inline: usize,
    pictures: &'h mut Vec<(String, inuit_image::Image)>,
    next_picture: usize,
    scale: f32,
    folder: &'h std::path::Path,
    shaped: &'h mut Shapings,
}

#[cfg(test)]
thread_local! {
    static FRAME_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SAVE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static MEASURED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The texts a frame shaped and the texts whose lines it broke, which a
    /// frame that measures a text again for a room it was laid out for adds
    /// nothing to.
    static SHAPED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static BROKEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl TextMeasurer for Measurer<'_, '_> {
    #[cfg(feature = "gpui-wrap")]
    fn measure_at<'a>(&mut self, index: u32, node: &inuit_core::Node<'_>, room: f32, scratch: &mut Scratch<'a>)
        -> Option<Result<TextLayout<'a>, Full>> {
        self.shaped.gpui.as_ref()?;
        Some(self.laid(index, node.text, &node.style, room, scratch))
    }

    fn measure_inline<'a>(&mut self, node: &inuit_core::Node<'_>, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        inuit_text::shaping::inline(self, node, room, scratch)
    }

    fn input_pen(&self, node: u32, byte: usize) -> Option<f32> {
        let (_, stops) = self.input_stops.iter().find(|(id, _)| *id == node)?;
        stops.iter().rev().find(|stop| stop.byte <= byte).map(|stop| stop.x)
    }

    fn measure_styled<'a>(&mut self, text: &str, style: &inuit_core::tree::Style, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        self.laid(u32::MAX, text, style, room, scratch)
    }

    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        weight: u16,
        family: Family,
        max_width: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        #[cfg(test)]
        MEASURED.with_borrow_mut(|calls| calls.push(text.to_owned()));
        let style = Style { family, font_weight: weight, font_size: px, ..Style::plain_text(1.) };
        self.laid(u32::MAX, text, &style, max_width, scratch)
    }

    fn image_size(&mut self, name: &str) -> Option<(f32, f32)> {
        if let Some((_, width, height)) = inline_picture(self.held, &mut self.next_inline, name) {
            return Some((width as f32, height as f32));
        }
        let (width, height) = picture(self.pictures, &mut self.next_picture, self.folder, name, self.scale)?;
        Some((width as f32, height as f32))
    }
}

/// Where the caret of the field that has the focus is in a frame, as a
/// rectangle in device pixels from the top left of the screen. `None` when no
/// field has the focus or the caret is clipped out.
pub fn caret_rect(frame: &Frame<'_>) -> Option<(f32, f32, f32, f32)> {
    let index = frame.layout.nodes.iter().position(|laid| laid.caret.is_some())?;
    let rect = projected_caret(frame, index)?;
    Some((rect.x, rect.y, rect.w, rect.h))
}

/// Shows a screen until its window closes. On macOS call this on the main thread.
///
/// `size` is the size of the window's content in points. A click prints the
/// same line that a tap of a script prints. A click on an input gives it the
/// focus, and what is typed into it changes its text, which is drawn with its
/// caret; each change prints the line [`change_line`] describes.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub fn show_in_window(host: Host, ir: Vec<u8>, context: Vec<u8>, size: (f32, f32), title: String) -> Result<(), String> {
    let screen = ScreenFrames::from_ir(host, ir, &context)?;
    inuit_window::show(inuit_window::Options { size, title }, Box::new(screen))
}

/// The screen of a program that embeds it: a window of its own, a panel of
/// another program, or a view on a phone. It is built for every target.
pub use live::{ScreenFrames, ScreenHandle};

mod live {
    use super::*;
    use std::{cell::{Cell, RefCell}, rc::Rc};

    fn semantics(screen: &Screen<'_>, node: &inuit_core::Node<'_>) -> inuit_window::Semantics {
        let Some(s) = node.semantics else { return Default::default() };
        let path = |id| screen.node(id).filter(|_| id != 0).map_or_else(String::new, |n| n.path.to_owned());
        inuit_window::Semantics {
            role: s.role.into(), form_name: s.form_name.into(), input_type: s.input_type.into(),
            value: s.value.into(), min: s.min.into(), max: s.max.into(), step: s.step.into(),
            required: s.required, invalid: s.invalid, html_for: s.html_for.into(),
            label_for: path(s.label_for), labelled_by: path(s.labelled_by),
        }
    }

    // A node number belongs to one layout. Resolve the published identity
    // before choosing an enabled control, never the first enabled sibling.
    enum KeyboardTarget {
        Button(Box<str>),
        Editor,
        BoundEditor(reader::EditorKey),
        Ambiguous,
        Row(u64),
    }

    impl KeyboardTarget {
        fn resolve(&self, frame: &Frame<'_>, ids: &reader::Readers, fields: &Fields) -> Option<(usize, usize)> {
            let (role, path, action) = match self {
                Self::Row(id) => return ids.target(*id),
                Self::BoundEditor(key) => return ids.editor_target(key).map(|index| (index, 0)),
                Self::Ambiguous => return None,
                Self::Button(event) => (Role::Button, fields.keyboard_focus()?, event.as_ref()),
                Self::Editor => (Role::Input, fields.focused_path()?, fields.binding()?),
            };
            let current = fields.anchor()?.node;
            let mut matches = frame.screen.nodes.iter().enumerate().filter(|(i, node)| {
                // A disabled node no longer exposes its action. Do not let
                // its newly enabled twin at another slot claim the focus.
                node.role == role && node.path == path && ids.id(*i, 0).is_none()
                    && (Activation::action(node) == action || (*i == current && node.disabled))
            });
            let (index, _) = matches.next()?;
            matches.next().is_none().then_some((index, 0))
        }

        fn remap(&self, frame: &Frame<'_>, ids: &reader::Readers, fields: &mut Fields) -> Option<fields::Ring> {
            let target = self.resolve(frame, ids, fields).and_then(|(index, part)| {
                let node = &frame.screen.nodes[index];
                if node.disabled || boxed(&frame.screen, node.parent) { return None; }
                if let Some(mut groups) = frame.reading_groups(index) {
                    let (_, group, _) = groups.nth(part)?;
                    return Some((group[0].link?.path, frame.anchor(index, Some(group.last()?.end))));
                }
                Some((node.path, frame.anchor(index, None)))
            });
            fields.move_ring(target)
        }
    }

    enum Activation {
        Key(String),
        Keyboard,
        Row(u64),
        Reader { target: String, path_len: usize, name: String, role: Role },
    }

    impl Activation {
        fn action<'a>(node: &inuit_core::Node<'a>) -> &'a str {
            if node.role == Role::Input { node.bind } else { node.event }
        }

        fn target<'s, 'a>(&self, screen: &'s Screen<'a>, ids: &reader::Readers) -> Option<(usize, &'s inuit_core::Node<'a>)> {
            let mut controls = screen.nodes.iter().enumerate().filter(|(_, n)| matches!(n.role, Role::Button | Role::Input));
            match self {
                Self::Keyboard | Self::Row(_) => None,
                Self::Key(key) => controls.find(|(_, n)| n.path == key || n.key == key),
                Self::Reader { target, path_len, name, role } => {
                    let (path, action) = target.split_at(*path_len);
                    let mut matches = controls.filter(|(i, n)| ids.id(*i, 0).is_none() && n.path == path && n.role == *role
                        && Self::action(n) == action && label_of(screen, *i) == *name);
                    let target = matches.next()?;
                    matches.next().is_none().then_some(target)
                }
            }
        }
    }

    enum Data {
        Object(Value, Option<usize>),
        StringEdit(String),
    }

    #[derive(Default)]
    struct Updates {
        bytes: Vec<u8>,
        data: Option<Data>,
        slot: Option<bindings::StringSlot>,
        last_diff: Option<usize>,
        reveal: Option<String>,
        has_controls: bool,
        focus: Vec<Input>,
        activations: Vec<Activation>,
        /// A field edit or a document replacement needs a new frame.
        edited: bool,
        capture: Rc<Cell<bool>>,
    }

    /// Retain this before attaching the screen. Updates are picked up on the
    /// next frame, including those submitted from an event callback.
    #[derive(Clone)]
    pub struct ScreenHandle(Rc<RefCell<Updates>>);

    impl ScreenHandle {
        fn row_action(&self, id: u64) -> Rc<dyn Fn()> {
            let handle = self.clone();
            Rc::new(move || handle.0.borrow_mut().activations.push(Activation::Row(id)))
        }

        /// Report the next key instead of typing it or running its command.
        pub fn capture_next_key(&self) {
            self.0.borrow().capture.set(true);
        }

        /// Tap a control on the next frame. Use its full path for repeated keys.
        /// Disabled or absent controls do nothing.
        pub fn activate(&self, key: &str) {
            self.0.borrow_mut().activations.push(Activation::Key(key.to_owned()));
        }

        /// Queue a Tab step if the last frame contained an enabled button, input or link.
        pub fn focus_next(&self, backward: bool) -> bool {
            let mut updates = self.0.borrow_mut();
            if updates.has_controls {
                updates.focus.push(Input::Key(if backward { Key::BackTab } else { Key::Tab }));
            }
            updates.has_controls
        }

        /// Reveal a row by its element key after applying any pending data.
        pub fn scroll_into_view(&self, key: &str) {
            self.0.borrow_mut().reveal = Some(key.to_owned());
        }

        /// Validate and queue one JSON object. Identical bytes do no work.
        pub fn set_data(&self, data: &[u8]) -> Result<bool, String> {
            let mut updates = self.0.borrow_mut();
            if updates.bytes == data {
                return Ok(false);
            }
            let pending = updates.data.is_some();
            // Learn one location only after two edits at the same byte. A
            // second queued update must not depend on an unapplied change.
            let binding = inuit_inaug::binding().filter(|_| !pending && data.len() <= 256 * 1024);
            let diff = binding.map(|b| b.prefix(&updates.bytes, data));
            let Updates { bytes, slot, .. } = &mut *updates;
            if let (Some(b), Some(at), Some(slot)) = (binding, diff, slot)
                && at >= slot.range.start && at <= slot.range.end
                && let Some(text) = b.replacement(&bytes[slot.range.end..], &data[slot.range.start..])
                && let Ok(text) = std::str::from_utf8(text)
            {
                slot.range.end = slot.range.start + text.len();
                updates.data = Some(Data::StringEdit(text.to_owned()));
            } else {
                let learn = diff.filter(|_| diff == updates.last_diff);
                updates.data = Some(Data::Object(parse(data)?, learn));
                updates.slot = None;
                updates.last_diff = if learn.is_some() { None } else { diff };
            }
            if pending {
                // Reusing the buffer slowed repeated replacements before a frame.
                updates.bytes = data.to_vec();
            } else {
                updates.bytes.clear();
                updates.bytes.reserve_exact(data.len());
                updates.bytes.extend_from_slice(data);
                trim_tree_buffer(&mut updates.bytes);
            }
            Ok(true)
        }
    }

    fn parse(data: &[u8]) -> Result<Value, String> {
        let context: Value = serde_json::from_slice(data)
            .map_err(|error| format!("the context is not valid JSON: {error}"))?;
        if !context.is_object() {
            return Err("the context must be a JSON object".into());
        }
        Ok(context)
    }

    /// The screen of the window: its host, its documents and the state of its
    /// fields, which the screen keeps.
    pub struct ScreenFrames {
        retained: Option<Retained>,
        redraw: Vec<DrawRecord>,
        pointer: pointer::Pointer,
        hovered_row: Option<(usize, u64)>,
        handle: ScreenHandle,
        event: Box<dyn FnMut(&str)>,
        handlers: Option<Box<Handlers>>,
        autofocus: bool,
        resync_editor: bool,
        native_keyboard: bool,
        host: Host,
        ir: Vec<u8>,
        context: Value,
        fields: Fields,
        controls: Vec<inuit_window::Control>,
        row_ids: Vec<Option<u64>>,
        // The paint cache keeps neither paths nor events.
        keyboard_target: Option<KeyboardTarget>,
        readers: reader::Readers,
        document: u64,
        caret: Option<(f32, f32, f32, f32)>,
        layout: Option<Box<dyn FnMut(&[Placed])>>,
    }
    impl ScreenFrames {
        /// Lower a template once and focus its first bound input when it opens.
        pub fn new(host: Host, template: &str, data: &[u8]) -> Result<Self, String> {
            let ir = inuit_crepus::lower_for_inuit(template).map_err(|error| error.to_string())?;
            let mut screen = Self::from_ir(host, ir.into_bytes(), data)?;
            screen.autofocus = true;
            Ok(screen)
        }

        pub fn handle(&self) -> ScreenHandle {
            self.handle.clone()
        }

        /// Replace stdout with a callback receiving one JSON object per call.
        pub fn on_event(mut self, event: impl FnMut(&str) + 'static) -> Self {
            self.event = Box::new(event);
            self
        }

        /// Compile the template and check its initial resolved events before
        /// returning a screen. Later layouts check their own resolved names.
        pub fn new_with_handlers(host: Host, template: &str, data: &[u8], mut program: Handlers) -> Result<Self, String> {
            let mut view = Self::new(host, template, data)?;
            let mut scratch = Scratch::new(&mut view.host.arena);
            let screen = inuit_core::read_view_ir(&view.ir, Some(data), 1., &mut scratch)
                .map_err(|e| e.to_string())?;
            program.begin()?;
            program.bind(&screen, None)?;
            Ok(view.with_handlers(program))
        }

        /// Check events at the next layout. Declared presses and field edits
        /// go to the program instead of JSON. Unnamed edits still reach `on_event`.
        pub fn with_handlers(mut self, handlers: Handlers) -> Self {
            self.redraw.clear();
            self.handlers = Some(Box::new(handlers));
            self
        }

        /// Consume a deferred ticket once. Foreign tickets leave the current one intact.
        pub fn dispatch(&mut self, ticket: HandlerTicket) -> Result<(), String> {
            self.handlers.as_mut().ok_or("no handler program")?.dispatch(ticket, &self.handle)
        }

        /// Gives the host every node of the screen with the place the layout
        /// gave it, after each layout and before the screen is drawn. The
        /// rectangles are in points from the top left of the screen, as
        /// [`inuit_window::Frames::accessibility`] gives them. A host that sets
        /// no callback pays nothing for it.
        pub fn on_layout(mut self, placed: impl FnMut(&[Placed]) + 'static) -> Self {
            self.layout = Some(Box::new(placed));
            self
        }

        /// Makes the screen from View IR as JSON, with the data it starts with.
        ///
        /// `ir` is the View IR that an `.inui` file was lowered to already, as
        /// the bytes of its JSON. `data` is the JSON object that binds the
        /// screen. [`ScreenFrames::new`] does this after lowering a template,
        /// and then makes the first field that is bound take the focus when the
        /// screen opens; call [`ScreenFrames::autofocus`] for the same here.
        pub fn from_ir(host: Host, ir: Vec<u8>, data: &[u8]) -> Result<Self, String> {
            let handle = ScreenHandle(Rc::new(RefCell::new(Updates {
                bytes: data.to_vec(),
                ..Updates::default()
            })));
            Ok(Self {
                retained: Some(Retained::default()),
                redraw: Vec::new(),
                host,
                ir,
                context: parse(data)?,
                fields: Fields::new(),
                controls: Vec::new(),
                row_ids: Vec::new(),
                keyboard_target: None,
                readers: reader::Readers::default(),
                document: 0,
                caret: None,
                layout: None,
                handle,
                event: Box::new(|line| println!("{line}")),
                handlers: None,
                autofocus: false,
                resync_editor: false,
                native_keyboard: false,
                pointer: pointer::Pointer::default(),
                hovered_row: None,
            })
        }

        /// Replace the document without replacing the host, callbacks or window.
        /// Validate the data and lower the IR before retiring the old controls.
        /// Layout and paint still run on the next frame. Obtain a fresh handle
        /// after success: previous handles and reader actions become detached.
        pub fn replace_ir(&mut self, ir: Vec<u8>, data: &[u8]) -> Result<(), String> {
            let context = parse(data)?;
            let (width, _, scale) = self.retained.as_ref().map(|r| r.viewport).unwrap_or_default();
            let view = inuit_core::lower::Viewport { width, scale: if scale > 0. { scale } else { 1. } };
            let mut scratch = Scratch::new(&mut self.host.arena);
            let mut rows = &[][..];
            let (screen, _) = inuit_core::lower::read_with_rows(&ir, Some(data), view, &mut scratch, &mut rows, &mut |_, _| {})
                .map_err(|e| e.to_string())?;
            if let Some(program) = &mut self.handlers { program.replace(&screen)?; }

            // The native keyboard holds the cell for the lifetime of the window.
            // Move it to a fresh queue so stale handles cannot capture a key.
            let capture = self.handle.0.take().capture;
            capture.set(false);
            self.handle = ScreenHandle(Rc::new(RefCell::new(Updates {
                bytes: data.to_vec(), capture, edited: true, ..Updates::default()
            })));
            self.ir = ir;
            self.context = context;
            self.retained = Some(Retained::default());
            self.redraw.clear();
            self.fields = Fields::new();
            self.pointer = pointer::Pointer::default();
            self.hovered_row = None;
            self.controls.clear();
            self.row_ids.clear();
            self.readers = reader::Readers::default();
            self.document += 1;
            self.keyboard_target = None;
            self.caret = None;
            self.autofocus = false;
            self.resync_editor = false;
            Ok(())
        }

        /// Makes the first enabled, bound field take the focus when the screen
        /// is first drawn, so that typing starts at once.
        pub fn autofocus(mut self) -> Self {
            self.autofocus = true;
            self
        }

        /// Move the caret by UTF-16 units without ending an input method's composition.
        pub fn offset_caret(&mut self, delta: isize) {
            self.fields.offset_caret(delta);
            self.handle.0.borrow_mut().edited = true;
        }

        /// Delete around the selection in UTF-16 units or Unicode code points.
        pub fn delete_surrounding(&mut self, before: usize, after: usize, code_points: bool) -> Result<(), String> {
            if let Some(program) = &self.handlers { program.check_bound()?; }
            self.handle.0.borrow_mut().edited = true;
            if let Some(change) = self.fields.delete_surrounding(before, after, code_points) {
                Self::report_change(&self.fields, &mut self.event, self.handlers.as_deref_mut(), &self.handle, change, None)?;
            }
            Ok(())
        }

        /// Applies one input to the field that has the focus at once, before
        /// the next frame is drawn, and reports what it did as a frame does: a
        /// change of the text calls the event callback with its line.
        ///
        /// The keyboard of a phone asks for the text of the field right after it
        /// gives new text, and a view cannot wait for a frame to answer. It
        /// calls this and then [`inuit_window::Frames::field`], which gives the
        /// field as it stands. The input is not kept for the next frame, so
        /// do not give it to `frame` as well. `needs_frame` then says a frame is
        /// needed until one is drawn.
        ///
        /// The input must be one that acts on the field that has the focus:
        /// text, a composition, a replacement, a selection, or a key other than
        /// Tab and Shift+Tab. A tap, a drag or a scroll needs the drawn screen,
        /// and is refused: give it to the next frame.
        pub fn apply(&mut self, input: &Input) -> Result<(), String> {
            let acts_on_field = match input {
                Input::Text(_) | Input::Pasted(_) | Input::Marked { .. } | Input::Unmarked
                | Input::Replace { .. } | Input::Select { .. } => true,
                Input::Key(key) => !matches!(key, Key::Tab | Key::BackTab),
                Input::Tap(..) | Input::PressDown(..) | Input::PressUp(..) | Input::Drag(..) | Input::Hover(_)
                | Input::Scroll { .. } | Input::FingerScroll { .. } => false,
            };
            if !acts_on_field {
                return Err(format!("{input:?} needs the drawn screen: give it to the next frame"));
            }
            // Enter and Space press the button that has the focus of the keyboard
            // when the next frame is drawn, as they do in a frame, and reach no
            // field.
            let press = matches!(input, Input::Key(Key::Enter)) || matches!(input, Input::Text(text) if text == " ");
            if press && self.keyboard_target.is_some() && self.fields.focused_path().is_none() {
                self.handle.0.borrow_mut().activations.push(Activation::Keyboard);
                return Ok(());
            }
            let capture = self.handle.0.borrow().capture.clone();
            let mut edited = false;
            // The one-shot flag of `capture_next_key` is read as a frame reads
            // it: the next key is reported and edits nothing.
            if !self.native_keyboard && capture.get() && let Some(line) = fields::captured_line(input) {
                capture.set(false);
                (self.event)(&line.to_string());
            } else {
                // Use the last viewport without consuming messages queued for show().
                if matches!(input, Input::Key(Key::Up | Key::Down)) && self.fields.needs_reflow()
                    && let Some(retained) = &self.retained {
                    let (width, height, scale) = retained.viewport;
                    let data = self.frame_context(true)?;
                    let frame = self.host.frame(&self.ir, &data, width, height, scale).map_err(|e| e.to_string())?;
                    self.fields.reflow(&frame);
                }
                edited = Self::edit(&mut self.fields, &mut self.event, self.handlers.as_deref_mut(), &self.handle, input, None)?;
            }
            self.handle.0.borrow_mut().edited |= edited;
            Ok(())
        }

        /// Applies an input to the field that has the focus and reports its
        /// lines: the line of a key that gives no text, then the line of a
        /// change. Says whether the field may have changed: a key that is the
        /// host's alone, such as Enter, reports its line and changes nothing.
        ///
        /// The fields and the callback are taken one by one, because a frame
        /// borrows the rest of the screen while its inputs are applied.
        fn edit(
            fields: &mut Fields, event: &mut dyn FnMut(&str), program: Option<&mut Handlers>,
            handle: &ScreenHandle, input: &Input, batch: Option<&mut Vec<handlers::DeferredEdit>>,
        ) -> Result<bool, String> {
            if let Some(program) = &program { program.check_bound()?; }
            if let Input::Key(key) = input
                && !(fields.multiline() && matches!(key, Key::Enter | Key::Up | Key::Down)) {
                // An arrow key is a key event for the program and never text.
                if let Some(line) = fields::key_line(key) {
                    event(&line.to_string());
                }
                // Enter, Escape, up, down, a key held with Command and a
                // modifier pressed or released alone are the host's alone. Left and right
                // also move the caret of the field that has the focus, as
                // Backspace, Delete and SelectAll do their work.
                let hosts = matches!(key, Key::Enter | Key::Escape | Key::Up | Key::Down | Key::Command(_) | Key::Modifier { .. });
                let caret = matches!(key, Key::Move { .. }) && fields.focused_key().is_some();
                if hosts || (matches!(key, Key::Move { .. }) && !caret) {
                    return Ok(false);
                }
            }
            let before = fields.edit_state(input);
            if let Some(change) = fields.apply(input)? {
                Self::report_change(fields, event, program, handle, change, batch)?;
                return Ok(true);
            }
            Ok(before != fields.edit_state(input))
        }

        fn report_change(
            fields: &Fields, event: &mut dyn FnMut(&str), program: Option<&mut Handlers>,
            handle: &ScreenHandle, change: Change, batch: Option<&mut Vec<handlers::DeferredEdit>>,
        ) -> Result<(), String> {
            if let Some(program) = program {
                let field = fields.binding().ok_or("missing field target")?;
                let index = fields.anchor().ok_or("missing field focus")?.node;
                if program.edit(index, &change.path, field, handle, batch)? { return Ok(()); }
            }
            event(&change_line(&change, &new_id()?).to_string());
            Ok(())
        }

        fn frame_context(&mut self, bind_field: bool) -> Result<Vec<u8>, String> {
            let idle = bind_field && self.fields.anchor().is_none() && self.pointer.unbound() && self.context.get("inuit").is_none();
            let mut bind = |context: &mut Value| {
                if bind_field { self.fields.bind(context); }
                self.pointer.bind(context);
                self.fields.bind_focus(context);
                if let Some(cache) = &mut self.retained {
                    cache.scroll = None;
                    let mut updates = self.handle.0.borrow_mut();
                    let Updates { bytes, slot, data, .. } = &mut *updates;
                    if let Some(slot) = slot {
                        // The range belongs to the last presented, idle frame only.
                        // A callback can already have queued the next document.
                        let range = slot.frame.take();
                        if idle && data.is_none() && cache.presented
                            && let Some(previous) = cache.bindings.as_ref().filter(|b| !b.scroll)
                        {
                            let old = &previous.context;
                            if let Some(range) = range {
                                let text = &bytes[slot.range.clone()];
                                slot.frame = Some(range.start..range.start + text.len());
                                return Ok([&old[..range.start], text, &old[range.end..]].concat());
                            }
                            // Serialization can reorder keys. Prove the pointer in
                            // both documents rather than searching for equal text.
                            let frame = serde_json::to_vec(context).map_err(|e| e.to_string())?;
                            if frame.len() <= 256 * 1024 && let Some(reader) = inuit_inaug::binding()
                                && let Some(found) = bindings::StringSlot::locate(&frame, reader.prefix(old, &frame), &mut self.host.arena)
                                && found.pointer == slot.pointer
                            {
                                slot.frame = Some(found.range);
                            }
                            return Ok(frame);
                        }
                    }
                    // Host style overrides can themselves bind sizes to scroll.
                    if let Some(root) = context.as_object()
                        && let Some(state) = root.get("inuit").and_then(Value::as_object)
                        && let Some(map) = state.get("scroll").and_then(Value::as_object)
                        && !map.is_empty() && map.values().all(Value::is_number)
                        && state.iter().all(|(k, v)| k == "scroll" || (k == "fields" && v.as_object().is_some_and(|m| m.is_empty())))
                        && inuit_inaug::binding().is_some()
                        && *cache.independent.get_or_insert_with(|| bindings::independent(&self.ir, &mut self.host.arena))
                    {
                        // Record the top-level state as we write it. A nested
                        // object may have the same name and identical bytes.
                        let mut bytes = Vec::with_capacity(128);
                        let mut state = 0..0;
                        bytes.push(b'{');
                        for (key, value) in root {
                            if bytes.len() > 1 { bytes.push(b','); }
                            serde_json::to_writer(&mut bytes, key).map_err(|e| e.to_string())?;
                            bytes.push(b':');
                            let start = bytes.len();
                            serde_json::to_writer(&mut bytes, value).map_err(|e| e.to_string())?;
                            if key == "inuit" { state = start..bytes.len(); }
                        }
                        bytes.push(b'}');
                        // Use the reader's decimal rounding.
                        if bytes.len() <= 256 * 1024
                            && let Ok(interaction) = inuit_core::json::parse(&bytes[state.clone()], &mut Scratch::new(&mut self.host.arena))
                            && let Some(map) = interaction.field("scroll")
                        {
                            let offsets = map.fields().iter().map(|f| (f.key.to_owned(), f.value.num().unwrap() as f32)).collect();
                            cache.scroll = Some(bindings::Scroll { state, offsets });
                        }
                        return Ok(bytes);
                    }
                }
                serde_json::to_vec(context).map_err(|e| e.to_string())
            };
            // Only a focused editor can replace an application value. Otherwise
            // save just the interaction state, not every row in the document.
            if bind_field && self.fields.focused_path().is_some() {
                return bind(&mut self.context.clone());
            }
            let original = self.context.get("inuit").cloned();
            let bytes = bind(&mut self.context);
            if let Some(value) = original {
                self.context["inuit"] = value;
            } else if let Some(object) = self.context.as_object_mut() {
                object.remove("inuit");
            }
            bytes
        }

        /// Draws the screen with what came in taken, and draws it again when a
        /// field changed.
        pub fn show(
            &mut self,
            input: &[Input],
            width: f32,
            height: f32,
            scale: f32,
            draw: &mut dyn FnMut(&Frame<'_>),
        ) -> Result<(), String> {
            let mut published = self.readers.published();
            let had_editor = self.fields.focused_path().is_some();
            // A caught panic can leave inputs, layout and staged runs from
            // different passes. Discard them together before any reuse.
            if let Some(cache) = &mut self.retained {
                if cache.updating { *cache = Retained::default(); }
                cache.updating = true;
            }
            let result = self.try_show(input, width, height, scale, draw, &mut published);
            if let Some(cache) = &mut self.retained { cache.updating = false; }
            if result.is_err() {
                if had_editor {
                    self.fields.restore_editor(published.editor.take(), self.resync_editor);
                } else if published.ring.is_some() || self.fields.focused_path().is_some() {
                    self.fields.restore_ring(published.ring.take());
                }
                self.readers.restore(published);
            }
            result
        }

        fn try_show(
            &mut self,
            input: &[Input],
            width: f32,
            height: f32,
            scale: f32,
            draw: &mut dyn FnMut(&Frame<'_>),
            published: &mut reader::Published,
        ) -> Result<(), String> {
            // The next stationary down would read the same unpressed tree
            // before retrying with pressPath. Only reuse the published hit.
            let previous = self.hovered_row.take();
            let unchanged = matches!(input, [Input::Hover(Some(_))] | [Input::PressDown(..)])
                && !self.needs_frame() && !self.autofocus && !self.resync_editor && !self.readers.changed
                && self.handlers.is_none() && self.layout.is_none() && self.fields.anchor().is_none()
                && self.pointer.unbound() && self.context.get("inuit").is_none() && !self.handle.0.borrow().capture.get()
                && self.retained.as_ref().is_some_and(|r| r.presented && r.bindings.is_none() && r.viewport == (width, height, scale));
            self.redraw.clear();
            let mut refresh_focus = self.retained.as_ref().is_none_or(|r| !r.presented || r.viewport.0 != width);
            let mut updates = self.handle.0.borrow_mut();
            if updates.data.is_some() { self.resync_editor = self.fields.begin_sync(); }
            let mut refocus = self.resync_editor;
            let mut same_controls = updates.data.is_none() && self.retained.as_ref().is_some_and(|r| r.presented);
            if let Some(data) = updates.data.take() {
                let changed = match data {
                    Data::StringEdit(text) => {
                        if let Some(slot) = &updates.slot && let Some(value) = self.context.pointer_mut(&slot.pointer) {
                            *value = Value::String(text);
                        } else {
                            self.context = parse(&updates.bytes)?;
                        }
                        true
                    }
                    Data::Object(value, learn) => {
                        if let Some(diff) = learn
                            && self.retained.as_ref().is_some_and(|r| r.bindings.is_some())
                            && inuit_inaug::binding().is_some_and(|b| b.candidate(&updates.bytes, diff))
                        {
                            updates.slot = bindings::StringSlot::locate(&updates.bytes, diff, &mut self.host.arena);
                        }
                        refresh_focus |= self.context["inuit"]["appearance"] != value["inuit"]["appearance"];
                        let changed = self.context != value;
                        self.context = value;
                        changed
                    }
                };
                self.readers.changed |= changed;
            }
            // Adaptive styles can hide a sibling without changing the data.
            // Resolve the published action before using this frame's node indices.
            let mut remap = self.readers.changed || refresh_focus || refocus;
            let had_action = self.keyboard_target.is_some() && self.fields.focused_path().is_none();
            let mut reveal = updates.reveal.take();
            drop(updates);
            let mut edited = self.handle.0.borrow().edited;
            let focus = std::mem::take(&mut self.handle.0.borrow_mut().focus);
            let activations = std::mem::take(&mut self.handle.0.borrow_mut().activations);
            let mut activations = activations.iter();
            let capture = self.handle.0.borrow().capture.clone();
            let mut events = focus.iter().chain(input).enumerate().peekable();
            let mut deferred_edits = Vec::new();
            let mut hovered = false;
            if unchanged && let [Input::PressDown(x, y)] = input
                && let Some((index, id)) = previous
                && let Some((current, event)) = self.readers.action(index, 0) && current == id
                && let Some(slot) = self.row_ids.iter().position(|&row| row == Some(id))
                && self.pointer.press_hovered(*x, *y, scale, &self.controls[slot].path, event, id)
            {
                events.next();
                hovered = true;
            }
            let mut correcting = false;
            let mut batch_editor = None;
            'frame: loop {
                #[cfg(test)]
                FRAME_PASSES.set(FRAME_PASSES.get() + 1);
                if let Some(program) = &mut self.handlers { program.begin()?; }
                let context = self.frame_context(!refocus)?;
                let mut retry = self.retained.as_ref().is_some_and(|r| r.bindings.is_some());
                let frame = loop {
                    match self.host.make_frame(&self.ir, &context, width, height, scale, false, self.retained.as_mut()) {
                        Ok(frame) => break frame,
                        Err(error) => {
                            // Restoring a binding can leave less layout room than
                            // a full read. Drop the partial memo before retrying
                            // the same context, before any input is delivered.
                            self.retained = Some(Retained { updating: true, ..Retained::default() });
                            if !retry || !matches!(error, FrameError::Full(_)) { return Err(error.to_string()); }
                            retry = false;
                        }
                    }
                };
                // Each pass must match the published tree. A scroll rebind after
                // an intermediate full read only proves a match to that read.
                same_controls &= frame.scroll_rebound;
                // Only direct frames exclude fields, whose confirmations can
                // modify context independently of set_data.
                if frame.rebound.is_empty() { self.handle.0.borrow_mut().slot = None; }
                let deliver = |target: Option<Press<'_>>, event: &mut dyn FnMut(&str), handlers: &mut Option<Box<Handlers>>| -> Result<(), String> {
                    if let (Some(program), Some(target)) = (handlers, &target) {
                        let name = match target { Press::Node(n) => n.event, Press::Link(l) => l.event };
                        return program.activate(&frame.screen, name, &self.handle);
                    }
                    let line = target.map(Press::line).unwrap_or_else(|| json!({"type":"tap", "key":null, "hit":false}));
                    event(&line.to_string());
                    Ok(())
                };
                let clamped = self.pointer.clamp(&frame, &self.context["inuit"]["scroll"]);
                let mut changed = false;
                // An edit can move or remove its own control. Read the identity
                // while the anchor still indexes the previous layout.
                let editor = if batch_editor.is_none() && self.fields.focused_path().is_some() {
                    self.fields
                        .anchor()
                        .and_then(|a| self.readers.editor(a.node))
                        .map(KeyboardTarget::BoundEditor)
                } else {
                    None
                };
                let ids = if same_controls { &self.readers } else { self.readers.frame(&self.context, &frame, published) };
                if let Some(program) = &mut self.handlers { program.bind(&frame.screen, Some(ids))?; }
                let resolve = std::mem::take(&mut remap);
                // A plain input can move on an edit even without a data or viewport change.
                let text_changed = self.fields.take_change();
                let target = batch_editor.as_ref().or(self.keyboard_target.as_ref());
                let composing = self.fields.composing();
                let plain_editor = matches!(target, Some(KeyboardTarget::Editor))
                    || ((text_changed || composing) && matches!(target, Some(KeyboardTarget::Ambiguous)));
                let mut switched = self.autofocus;
                if self.autofocus || editor.is_some() || ((resolve || plain_editor) && self.fields.focused_path().is_some()) {
                    let field = if self.autofocus {
                        frame.screen.nodes.iter().position(|node| Fields::editable(&frame, node))
                    } else if plain_editor && editor.is_none() && composing && !text_changed && !resolve
                        && let Some(index) = self.fields.anchored_editor(&frame)
                        && ids.id(index, 0).is_none()
                    {
                        // A preview can reveal a twin. Keep the selected slot until
                        // confirmation, without guessing if the editor moved.
                        Some(index)
                    } else {
                        editor.as_ref().or(target).and_then(|key| key.resolve(&frame, ids, &self.fields))
                            .map(|(index, _)| index).filter(|&i| Fields::editable(&frame, &frame.screen.nodes[i]))
                    };
                    if let Some(redraw) = field.and_then(|index| {
                        self.fields.sync(&frame, index, refocus, correcting, &mut published.editor)
                    }) {
                        changed = redraw;
                        correcting = redraw && !refocus && !self.autofocus;
                        // Only a pending model can need a retry. A focus switch also saves
                        // the old editor, but replaying its model would erase later edits.
                        self.resync_editor &= published.editor.is_some();
                    } else if self.fields.focused_path().is_some() {
                        // Drop preedit before handling this frame's input. A replacement
                        // model already owns its value; a resize needs our confirmed text.
                        if !refocus { self.fields.bind_confirmed(&mut self.context); }
                        self.fields.save_departure(&mut published.editor);
                        correcting = false;
                        refocus = false;
                        continue;
                    }
                    self.autofocus = false;
                    refocus = false;
                } else if resolve && let Some(key) = &self.keyboard_target {
                    published.ring = key.remap(&frame, ids, &mut self.fields);
                    changed |= published.ring.is_some();
                }
                if let Some(key) = reveal.take() {
                    if self.pointer.reveal(&frame, scale, &key) {
                        continue;
                    }
                }
                // Reveal the new preedit caret once after layout. A later scroll
                // must still be able to move it out of view.
                if std::mem::take(&mut edited)
                    && let Some(i) = frame.screen.nodes.iter().position(|node| node.caret.is_some_and(|c| c.marked.is_some()))
                    && let Some(rect) = local_caret(&frame, i)
                    && self.pointer.reveal_rect(&frame, scale, i as u32, rect, 0.)
                {
                    continue;
                }
                if std::mem::take(&mut refresh_focus) && self.fields.refresh_focus(&frame)? {
                    continue;
                }
                let mut control_rect = control_rect(&frame, ReaderTarget::Live);
                let mut before_focus_change = |fields: &mut Fields| {
                    switched = true;
                    fields.bind_confirmed(&mut self.context);
                    // A replacement model can reuse the old path and binding.
                    // Its editor must not replace the one from the visible model.
                    if !self.resync_editor && !had_action {
                        fields.save_departure(&mut published.editor);
                    }
                    // A reorder may already have saved the original action.
                    if had_action && published.ring.is_none() {
                        published.ring = fields.ring().cloned();
                    }
                };
                for activation in activations.by_ref() {
                    if let Activation::Keyboard = activation {
                        if let Some(target) = focused_target(&frame, &self.fields, &mut control_rect) {
                            deliver(Some(target), &mut self.event, &mut self.handlers)?;
                        }
                        continue;
                    }
                    if let Activation::Key(path) = activation && let Some(link) = frame.link_by_path(path) {
                        deliver(Some(Press::Link(link)), &mut self.event, &mut self.handlers)?;
                        continue;
                    }
                    let (index, node) = if let Activation::Row(id) = activation {
                        let Some((index, part)) = ids.target(*id) else { continue };
                        let node = &frame.screen.nodes[index];
                        if let Some(mut groups) = frame.reading_groups(index) {
                            if !node.disabled && !boxed(&frame.screen, node.parent)
                                && let Some((_, group, _)) = groups.nth(part)
                                && let Some(link) = group[0].link {
                                deliver(Some(Press::Link(link)), &mut self.event, &mut self.handlers)?;
                            }
                            continue;
                        }
                        (index, node)
                    } else {
                        let Some(target) = activation.target(&frame.screen, ids) else { continue };
                        target
                    };
                    if node.disabled || boxed(&frame.screen, node.parent)
                        || (node.is_mesh_object() && control_rect(index).is_empty()) {
                        continue;
                    }
                    if node.is_pressable() {
                        deliver(Some(Press::Node(node)), &mut self.event, &mut self.handlers)?;
                    }
                    // A queued activation must not read the previous editor's preview.
                    if self.fields.tap(&frame, Some(index), &mut before_focus_change) {
                        continue 'frame;
                    }
                }
                self.fields.reflow(&frame);
                while let Some(&(position, input)) = events.peek() {
                    // Check before consuming the event: an ignored key can skip
                    // the rest of the loop after a wheel moved the hit boxes.
                    if changed && match input {
                        Input::Scroll { .. } => edited,
                        Input::FingerScroll { .. } => edited,
                        Input::Key(Key::Up | Key::Down) => self.fields.multiline(),
                        Input::Tap(..) | Input::PressDown(..) | Input::PressUp(..) | Input::Key(Key::Tab | Key::BackTab) => true,
                        _ => false,
                    } {
                        break;
                    }
                    events.next();
                    // Native views already consumed capture at key down. Do not
                    // intercept earlier input still waiting for this frame.
                    if !self.native_keyboard && position >= focus.len() && capture.get()
                        && let Some(line) = fields::captured_line(input)
                    {
                        capture.set(false);
                        (self.event)(&line.to_string());
                        continue;
                    }
                    match input {
                        Input::Hover(point) => self.pointer.track(&frame, ids, *point, scale),
                        Input::Drag(x, y) => self.pointer.track(&frame, ids, Some((*x, *y)), scale),
                        Input::Scroll { x, y, dx, dy } => {
                            changed |= self.pointer.wheel(&frame, ids, scale, *x, *y, *dx, *dy);
                        }
                        Input::FingerScroll { x, y, dx, dy } => {
                            changed |= self.pointer.finger_scroll(&frame, scale, *x, *y, *dx, *dy);
                        }
                        Input::PressUp(x, y) => {
                            if self.pointer.up(&frame, ids, *x, *y, scale) {
                                deliver(tap_target(&frame, *x, *y), &mut self.event, &mut self.handlers)?;
                            }
                        }
                        Input::Tap(x, y) | Input::PressDown(x, y) => {
                            if matches!(input, Input::PressDown(..)) {
                                self.pointer.down(&frame, ids, *x, *y, scale);
                            }
                            if pointer::disabled(&frame, *x, *y) {
                                continue;
                            }
                            if matches!(input, Input::Tap(..)) {
                                deliver(tap_target(&frame, *x, *y), &mut self.event, &mut self.handlers)?;
                            }
                            let mut change = None;
                            changed |= self.fields.focus_reporting(&frame, *x, *y, &mut change, &mut before_focus_change);
                            if let Some(change) = change {
                                Self::report_change(&self.fields, &mut self.event, self.handlers.as_deref_mut(),
                                    &self.handle, change, Some(&mut deferred_edits))?;
                            }
                        }
                        Input::Key(key @ (Key::Tab | Key::BackTab)) => {
                            let current = self.fields.anchor().map(|a| a.node);
                            if let Some((index, line)) = self.fields.advance(&frame, *key == Key::BackTab, current, &mut before_focus_change)? {
                                self.pointer.reveal_focus(&frame, scale, index, self.fields.anchor().and_then(|a| a.end));
                                (self.event)(&line.to_string());
                                changed = true;
                                break;
                            }
                            if let Some(line) = fields::key_line(key) {
                                (self.event)(&line.to_string());
                            }
                        }
                        // A key that is not Tab, or text, a composition, or a
                        // replacement or a selection that the keyboard of a
                        // phone sends.
                        input => {
                            // Enter presses the control that has the focus of the
                            // keyboard, as a tap on it does. Space does the same
                            // there and is not text.
                            let press = matches!(input, Input::Key(Key::Enter))
                                || matches!(&input, Input::Text(text) if text == " ");
                            if press && let Some(target) = focused_target(&frame, &self.fields, &mut control_rect) {
                                // The button is pressed now, on the screen that was
                                // drawn, and the ring of the keyboard stays on it.
                                deliver(Some(target), &mut self.event, &mut self.handlers)?;
                                changed = true;
                                continue;
                            }
                            if !Self::edit(&mut self.fields, &mut self.event, self.handlers.as_deref_mut(),
                                &self.handle, input, Some(&mut deferred_edits))? {
                                continue;
                            }
                            edited = true;
                            correcting = false;
                            changed = true;
                            // Resolve a declared editor again before the next keystroke.
                            if self.handlers.is_some() && self.fields.anchor().is_some_and(|a| ids.id(a.node, 0).is_some()) {
                                break;
                            }
                        }
                    }
                }
                if changed {
                    // Autofocus, Tab or a tap can select an editor before this batch
                    // publishes a keyboard target. Remember twins before typing
                    // can remove one of them from the next layout.
                    if switched {
                        batch_editor = self.fields.anchor().filter(|a| self.fields.focused_path().is_some() && ids.id(a.node, 0).is_none())
                            .map(|_| if KeyboardTarget::Editor.resolve(&frame, ids, &self.fields).is_some() {
                                KeyboardTarget::Editor
                            } else {
                                KeyboardTarget::Ambiguous
                            });
                    }
                    continue;
                }
                if !hovered && self.pointer.hover(&frame, ids, scale)? {
                    hovered = true;
                    continue;
                }
                if let Some(program) = &mut self.handlers {
                    program.finish_edits(deferred_edits, &self.handle)?;
                }
                self.caret = caret_rect(&frame);
                self.resync_editor = false;
                self.handle.0.borrow_mut().has_controls = Fields::has_controls(&frame);
                self.handle.0.borrow_mut().edited = false;
                // Direct edits preserve control order and actions. A changed
                // descendant invalidates its button's spoken label too.
                let rebuild = !same_controls && frame.rebound.is_empty();
                if rebuild {
                    self.controls.clear();
                    self.row_ids.clear();
                }
                self.keyboard_target = None;
                let mut next_control = 0;
                let mut bounds = links::Bounds::default();
                visit(&frame.screen, 0, &mut |index, node| {
                    if frame.screen.is_control_label(node) {
                        return;
                    }
                    if let Some(parts) = frame.visible_parts(index, &mut bounds, ReaderTarget::Live) {
                        for (i, part) in parts.enumerate() {
                            let rect = part.rect;
                            let mut semantics = inuit_window::Semantics::default();
                            let row_id = ids.id(index, i);
                            self.row_ids.push(row_id);
                            let activate: Rc<dyn Fn()> = if let Some(link) = part.link {
                                if part.focused && self.fields.keyboard_focus() == Some(link.path)
                                    && !node.disabled && !boxed(&frame.screen, node.parent) {
                                    self.keyboard_target = row_id.map(KeyboardTarget::Row);
                                }
                                semantics.role = "link".into();
                                if let Some(id) = row_id && ids.can_save(index, i) {
                                    self.handle.row_action(id)
                                } else { Rc::new(|| {}) }
                            } else { Rc::new(|| {}) };
                            self.controls.push(inuit_window::Control {
                                path: part.path, role: if part.link.is_some() { Role::Button } else { Role::Text },
                                semantics, name: part.text.to_owned(), activate,
                                rect: [rect.x / scale, rect.y / scale, rect.w / scale, rect.h / scale],
                                focused: part.focused, disabled: node.disabled || boxed(&frame.screen, node.parent),
                                pressed: false, value: None,
                            });
                        }
                        return;
                    }
                    if !matches!(node.role, Role::Button | Role::Input | Role::Text)
                        && !(node.role == Role::Image && !node.name.is_empty())
                        && !(matches!(node.role, Role::List | Role::ListItem) && node.semantics.is_some())
                        && !(node.role == Role::Group && node.semantics.is_some_and(|s| !s.html_for.is_empty() || !s.role.is_empty())) {
                        return;
                    }
                    let rect = control_rect(index);
                    let rect = [rect.x / scale, rect.y / scale, rect.w / scale, rect.h / scale];
                    let slot = next_control;
                    next_control += 1;
                    let row_id = ids.id(index, 0);
                    if node.focused && self.fields.anchor().is_some_and(|a| a.node == index && a.end.is_none())
                        && (node.role == Role::Input || (node.role == Role::Button && node.is_pressable())) && !boxed(&frame.screen, node.parent)
                        && (!node.is_mesh_object() || rect[2] > 0.) {
                        self.keyboard_target = Some(if let Some(id) = row_id {
                            KeyboardTarget::Row(id)
                        } else {
                            let key = if node.role == Role::Input { KeyboardTarget::Editor } else { KeyboardTarget::Button(node.event.into()) };
                            if key.resolve(&frame, ids, &self.fields).is_some() { key } else { KeyboardTarget::Ambiguous }
                        });
                    }
                    if same_controls || (frame.rebound.get(index).is_some_and(Memo::reused)
                        && self.row_ids[slot] == row_id) {
                        self.controls[slot].rect = rect;
                        return;
                    }
                    let name = label_of(&frame.screen, index);
                    let role = node.role;
                    let activate: Rc<dyn Fn()> = if !matches!(role, Role::Button | Role::Input) {
                        Rc::new(|| {})
                    } else if let Some(id) = row_id {
                        self.handle.row_action(id)
                    } else {
                        let handle = self.handle.clone();
                        // Keep both strings in one allocation. The byte boundary
                        // is unambiguous even when the action contains a slash.
                        let target = [node.path, Activation::action(node)].concat();
                        let (path_len, name) = (node.path.len(), name.clone());
                        Rc::new(move || handle.0.borrow_mut().activations.push(Activation::Reader {
                            target: target.clone(), path_len, name: name.clone(), role,
                        }))
                    };
                    let control = inuit_window::Control {
                        path: node.path.to_owned(),
                        role,
                        semantics: semantics(&frame.screen, node),
                        name,
                        rect,
                        focused: node.focused,
                        disabled: node.disabled || boxed(&frame.screen, node.parent),
                        pressed: node.pressed,
                        value: (node.role == Role::Input).then(|| if node.muted { String::new() } else { node.text.to_owned() }),
                        activate,
                    };
                    if rebuild {
                        self.controls.push(control);
                        self.row_ids.push(row_id);
                    } else {
                        self.controls[slot] = control;
                        self.row_ids[slot] = row_id;
                    }
                });
                drop((bounds, control_rect));
                if let Some(placed) = self.layout.as_mut() {
                    // Every node is given, in the order a reader meets them.
                    let mut nodes = Vec::with_capacity(frame.screen.nodes.len());
                    visit(&frame.screen, 0, &mut |index, node| {
                        let rect = frame.layout.nodes[index].rect;
                        nodes.push(Placed {
                            path: node.path.to_owned(),
                            key: node.key.to_owned(),
                            rect: [rect.x / scale, rect.y / scale, rect.w / scale, rect.h / scale],
                        });
                    });
                    placed(&nodes);
                }
                let settled = !hovered || (!clamped && matches!(input.last(), Some(Input::PressUp(..)))
                    && self.pointer.release_settled(&frame, scale));
                if self.layout.is_none() && frame.images.is_empty() && settled
                    && !frame.screen.nodes.iter().any(|n| matches!(n.kind, Kind::Image | Kind::Input) || (hovered && n.pressed)) {
                    self.redraw.extend_from_slice(frame.records);
                    if unchanged && !clamped && matches!(input, [Input::Hover(Some(_))]) {
                        self.hovered_row = self.pointer.hovered_row(&frame, ids, scale);
                    }
                }
                if frame.rebound.is_empty() {
                    trim_tree_buffer(&mut self.controls);
                    trim_tree_buffer(&mut self.row_ids);
                    if settled { trim_tree_buffer(&mut self.redraw); }
                }
                draw(&frame);
                if let Some(cache) = &mut self.retained {
                    cache.install();
                    cache.presented = true;
                }
                return Ok(());
            }
        }
    }

    impl Frames for ScreenFrames {
        fn pointing_hand(&self) -> bool { self.pointer.pointing_hand }

        fn accessibility(&self) -> &[inuit_window::Control] {
            &self.controls
        }

        fn reader_key(&self, index: usize) -> std::borrow::Cow<'_, str> {
            let key: std::borrow::Cow<'_, str> = match self.row_ids[index] {
                Some(id) => format!("row:{id}").into(),
                None => self.controls[index].path.as_str().into(),
            };
            if self.document == 0 { key } else { format!("doc:{}:{key}", self.document).into() }
        }

        fn key_capture(&mut self) -> Option<Rc<Cell<bool>>> {
            self.native_keyboard = true;
            Some(self.handle.0.borrow().capture.clone())
        }

        fn needs_frame(&self) -> bool {
            let updates = self.handle.0.borrow();
            updates.data.is_some()
                || updates.reveal.is_some()
                || !updates.focus.is_empty()
                || !updates.activations.is_empty()
                || updates.edited
        }

        fn field(&self) -> Option<inuit_window::Field> {
            self.fields.field()
        }

        fn frame(
            &mut self,
            width: f32,
            height: f32,
            scale: f32,
            input: &[Input],
            draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
        ) -> Result<(), String> {
            if input.is_empty() && !self.needs_frame() && !self.autofocus && self.layout.is_none()
                && !self.redraw.is_empty() && self.retained.as_ref().is_some_and(|r| !r.updating && r.viewport == (width, height, scale)) {
                self.hovered_row = None;
                if let Some(program) = &mut self.handlers { program.retire()?; }
                let pages: Vec<_> = self.host.atlas.pages().iter().map(|p| MaskPage {
                    width: p.width, height: p.height, pixels: &p.data,
                }).collect();
                let marks: Vec<_> = self.host.atlas.pages().iter().map(|p| p.mark).collect();
                draw(inuit_gpu::Source { records: &self.redraw, masks: &pages, pictures: &[], marks: &marks });
                return Ok(());
            }
            self.show(input, width, height, scale, &mut |frame| draw(inuit_gpu::Source {
                records: frame.records,
                masks: &frame.pages,
                pictures: &frame.images,
                marks: &frame.marks,
            }))
        }

        fn caret_rect(&self) -> Option<(f32, f32, f32, f32)> {
            self.caret
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use inuit_window::Key;

        fn screen(template: &str, data: &[u8]) -> ScreenFrames {
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            ScreenFrames::new(Host::new(font.to_vec(), 0).unwrap(), template, data)
                .unwrap().on_event(|_| {})
        }

        #[test]
        fn unchanged_editor_batches_do_not_repeat_layout() {
            if inuit_inaug::handler().is_none() { return; }
            let program = Handlers::new(&[HandlerBinding { event: "save", export: "save", argument: None }],
                vec![("save", Handler::Action(Box::new(|_| panic!("unexpected edit"))))]).unwrap();
            let mut view = screen(r#"input #title bind=draft @input="save""#, br#"{"draft":""}"#).with_handlers(program);
            view.show(&[], 160., 48., 1., &mut |_| {}).unwrap();
            assert!(view.field().is_some());
            for count in [1, 64] {
                let batch: Vec<_> = (0..count).map(|_| Input::Unmarked).collect();
                FRAME_PASSES.set(0);
                view.show(&batch, 160., 48., 1., &mut |_| {}).unwrap();
                assert_eq!(FRAME_PASSES.get(), 1);
            }
            for text in ["x", "y"] {
                let marked = Input::Marked { text: text.into(), selected: 1..1 };
                view.show(&[marked], 160., 48., 1., &mut |frame| assert_eq!(frame.screen.nodes[1].text, text)).unwrap();
            }
        }

        #[test]
        fn repeated_string_edits_validate_the_whole_update_and_keep_the_last_pending_object() {
            let template = "span\n  \"{label}\"\n";
            let data = |label: &str| serde_json::to_vec(&json!({"label": label, "other": "same"})).unwrap();
            let mut view = screen(template, &data("a"));
            let handle = view.handle();
            let draw = |view: &mut ScreenFrames| view.show(&[], 200., 100., 1., &mut |_| {}).unwrap();
            draw(&mut view);
            for label in ["ab", "a", "猫", "a/b~c"] {
                handle.set_data(&data(label)).unwrap();
                draw(&mut view);
                assert_eq!(view.context, parse(&data(label)).unwrap());
            }
            handle.set_data(&data("pending")).unwrap();
            assert!(handle.set_data(b"{\"label\":\"\xff\",\"other\":\"same\"}").is_err());
            draw(&mut view);
            assert_eq!(view.context["label"], "pending");
            assert!(handle.set_data(br#"{"label":"bad"quote","other":"same"}"#).is_err());
            handle.set_data(&data("skipped")).unwrap();
            let last = br#"{"label":"escaped\nline","other":"different"}"#;
            handle.set_data(last).unwrap();
            draw(&mut view);
            assert_eq!(view.context, parse(last).unwrap());
        }

        #[test]
        fn redraw_keeps_controls_and_observes_data_scale_and_layout_callbacks() {
            let mut view = screen("span\n  \"{label}\"\n", br#"{"label":"A","inuit":{"fields":{"other":1}}}"#);
            let original = view.context.clone();
            let draw = |view: &mut ScreenFrames, scale| {
                let mut records = Vec::new();
                view.frame(200., 100., scale, &[], &mut |source| records.extend_from_slice(source.records)).unwrap();
                records
            };
            let first = draw(&mut view, 1.);
            assert!(!view.redraw.is_empty());
            assert_eq!(draw(&mut view, 1.), first);
            assert_eq!(view.context, original);
            assert!(view.accessibility().iter().any(|c| c.name == "A"));
            view.handle().set_data(br#"{"label":"Changed"}"#).unwrap();
            let changed = draw(&mut view, 1.);
            assert_ne!(first, changed);
            assert!(view.accessibility().iter().any(|c| c.name == "Changed"));
            assert_ne!(changed, draw(&mut view, 2.));
            let calls = Rc::new(Cell::new(0));
            let count = calls.clone();
            let mut view = view.on_layout(move |_| count.set(count.get() + 1));
            draw(&mut view, 2.);
            draw(&mut view, 2.);
            assert_eq!(calls.get(), 2);
        }

        #[test]
        fn holding_a_bar_row_darkens_its_own_fill_or_its_hover_until_release() {
            let mut bar = screen(include_str!("../../../examples/bar/bar.inui"),
                include_bytes!("../../../examples/bar/results.json"));
            for (event, held, released) in [
                ("row:1", 0x212124ff, 0x252529ff),
                ("row:2", 0x27272dff, 0x35353dff),
            ] {
                let mut point = (0., 0.);
                bar.show(&[], 620., 520., 1., &mut |frame| {
                    let i = frame.screen.nodes.iter().position(|n| n.event == event).unwrap();
                    let rect = frame.layout.nodes[i].rect;
                    point = (rect.x + rect.w / 2., rect.y + rect.h / 2.);
                }).unwrap();
                let (x, y) = point;
                for (input, fill) in [(Input::PressDown(x, y), held), (Input::PressUp(x, y), released)] {
                    bar.show(&[input], 620., 520., 1., &mut |frame| {
                        let row = frame.screen.nodes.iter().find(|n| n.event == event).unwrap();
                        assert_eq!(row.style.background, Some(fill));
                        assert!(frame.records.iter().any(|r| r.color == fill && r.detail[0] > 0.));
                    }).unwrap();
                }
            }
        }

        #[test]
        fn bar_press_waits_for_release_and_cancels_on_exit() {
            let template = include_str!("../../../examples/bar/bar.inui")
                .replace(" hover:", " active:bg-[#394665] hover:");
            for (data, event) in [
                (&include_bytes!("../../../examples/bar/results.json")[..], "row:1"),
                (&include_bytes!("../../../examples/bar/actions.json")[..], "run:0"),
            ] {
                let lines = Rc::new(RefCell::new(Vec::new()));
                let output = lines.clone();
                let mut bar = screen(&template, data).on_event(move |line| output.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
                let mut point = (0., 0.);
                let mut draw = |input: &[Input], pressed: bool| {
                    bar.show(input, 620., 520., 2., &mut |frame| {
                        let i = frame.screen.nodes.iter().position(|n| n.event == event).unwrap();
                        let rect = frame.layout.nodes[i].rect;
                        point = (rect.x + rect.w / 2., rect.y + rect.h / 2.);
                        assert_eq!(frame.screen.nodes[i].style.background == Some(0x394665ff), pressed);
                    }).unwrap();
                    point
                };
                let (x, y) = draw(&[], false);
                draw(&[Input::PressDown(x, y)], true);
                assert!(lines.borrow().is_empty());
                draw(&[Input::Drag(0., 0.), Input::PressUp(x, y)], false);
                assert!(lines.borrow().is_empty());
                draw(&[Input::PressDown(x, y), Input::PressUp(x, y)], false);
                assert_eq!(lines.borrow().len(), 1);
                assert_eq!(lines.borrow()[0]["event"], event);
            }
        }

        #[test]
        fn a_held_press_cannot_transfer_to_another_list_item() {
            let a = json!({"id":"a", "label":"A", "locked":false});
            let b = json!({"id":"b", "label":"B", "locked":false});
            let original = json!([a, b]);
            let swapped = json!([b, a]);
            let data = |items: &Value| serde_json::to_vec(&json!({"items":items})).unwrap();
            for action in ["open", "open:{item.id}"] {
                let template = format!("for item in {{items}}\n  button h-[32px] w-[160px] disabled={{item.locked}} @click=\"{action}\"\n    \"{{item.label}}\"\n");
                let lines = Rc::new(RefCell::new(Vec::new()));
                let output = lines.clone();
                let mut list = screen(&template, &data(&original)).on_event(move |line| output.borrow_mut().push(serde_json::from_str::<Value>(line).unwrap()));
                let handle = list.handle();
                let mut draw = |input: &[Input]| {
                    let mut held = false;
                    list.show(input, 200., 150., 1., &mut |frame| {
                        held = frame.screen.nodes.iter().any(|n| n.pressed);
                    }).unwrap();
                    held
                };
                let down = [Input::PressDown(6., 6.)];
                let up = [Input::PressUp(6., 6.)];
                for changes in [
                    vec![swapped.clone()],
                    vec![swapped.clone(), original.clone()],
                    vec![json!([{"id":"c", "label":"A", "locked":false}, b])],
                    vec![json!([a, a])],
                    vec![json!([{"id":"a", "label":"A", "locked":true}, b]), original.clone()],
                ] {
                    handle.set_data(&data(&original)).unwrap();
                    assert!(draw(&down));
                    for items in &changes {
                        handle.set_data(&data(items)).unwrap();
                        assert!(!draw(&[]), "{action} stayed pressed after {items}");
                    }
                    assert!(!draw(&up));
                    assert!(lines.borrow().is_empty(), "{action}: {changes:?}");
                }
                handle.set_data(&data(&original)).unwrap();
                assert!(draw(&down));
                handle.set_data(&data(&swapped)).unwrap();
                assert!(!draw(&up));
                assert!(lines.borrow().is_empty());
                assert!(draw(&down));
                handle.set_data(&data(&json!([b]))).unwrap();
                assert!(draw(&[]));
                assert!(!draw(&up));
                assert_eq!(lines.borrow().len(), 1);
                assert_eq!(lines.borrow()[0]["event"], if action == "open" { "open" } else { "open:b" });
            }
        }

        #[test]
        fn settings_script_skips_disabled_switch_and_releases_only_on_same_key() {
            let template = include_str!("../../../examples/settings/general.inui")
                .replace("#launch-at-login", "#launch-at-login disabled disabled:bg-[#29293c]")
                .replace("#compact-mode", "#compact-mode active:bg-[#394665]");
            let data = include_bytes!("../../../examples/settings/default.json");
            let mut settings = screen(&template, data).on_event(|line| panic!("disabled tap: {line}"));
            let mut script = PressScript::default();
            let mut context: Value = serde_json::from_slice(data).unwrap();
            let mut lines = Vec::new();
            let mut click = Vec::new();
            settings.show(&[], 460., 420., 2., &mut |frame| {
                let i = frame.screen.find("launch-at-login").unwrap() as usize;
                let node = &frame.screen.nodes[i];
                assert!(node.disabled && node.event.is_empty());
                assert_eq!(node.style.background, Some(0x29293cff));
                let rect = frame.layout.nodes[i].rect;
                let (x, y) = (rect.x + rect.w / 2., rect.y + rect.h / 2.);
                click.extend([Input::Tap(x, y), Input::PressDown(x, y), Input::PressUp(x, y)]);
                for (op, key) in [("press-down", "launch-at-login"), ("press-up", "launch-at-login"),
                                  ("press-down", "compact-mode"), ("press-up", "show-recent-apps"),
                                  ("press-down", "compact-mode"), ("press-up", "compact-mode")] {
                    assert!(script.replay(frame, &json!({(op): key}), &mut context, |line| lines.push(line)).unwrap());
                    assert_eq!(context["inuit"]["pressed"].is_object(), op == "press-down" && key == "compact-mode");
                }
            }).unwrap();
            settings.show(&click, 460., 420., 2., &mut |_| {}).unwrap();
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0]["event"], "toggle:compact_mode");
        }

        #[test]
        fn disabling_the_bar_input_drops_focus_and_blocks_typing() {
            let template = include_str!("../../../examples/bar/bar.inui").replace("#search", "#search disabled={locked}");
            let data = include_bytes!("../../../examples/bar/actions.json");
            let mut bar = screen(&template, data).on_event(|line| panic!("unexpected event: {line}"));
            bar.show(&[], 620., 520., 1., &mut |_| {}).unwrap();
            assert!(bar.field().is_some());
            let mut context: Value = serde_json::from_slice(data).unwrap();
            context["locked"] = json!(true);
            bar.handle().set_data(&serde_json::to_vec(&context).unwrap()).unwrap();
            bar.show(&[Input::Text("x".into())], 620., 520., 1., &mut |frame| {
                let node = frame.screen.node(frame.screen.find("search").unwrap()).unwrap();
                assert_eq!(node.text, "sa");
                assert!(node.disabled && node.caret.is_none());
            }).unwrap();
            assert!(bar.field().is_none());
        }

        // Both atlases see the same sequence, including intermediate focus
        // frames, so page numbers and mask coordinates must match exactly.
        fn compare(live: &mut ScreenFrames, full: &mut ScreenFrames, input: &[Input], size: (f32, f32, f32)) -> Vec<String> {
            compare_edit(live, full, input, size).0
        }

        fn compare_edit(live: &mut ScreenFrames, full: &mut ScreenFrames, input: &[Input], size: (f32, f32, f32)) -> (Vec<String>, bool) {
            full.retained = None;
            let (w, h, scale) = size;
            let mut calls = Vec::new();
            let mut rebound = false;
            full.show(input, w, h, scale, &mut |expected| {
                MEASURED.with_borrow_mut(Vec::clear);
                live.show(input, w, h, scale, &mut |actual| {
                    rebound = !actual.rebound.is_empty();
                    assert_eq!(actual.screen, expected.screen);
                    assert_eq!(actual.layout, expected.layout);
                    assert_eq!(tree_json(actual), tree_json(expected));
                    assert_eq!(actual.records, expected.records);
                    assert!(software(actual) == software(expected), "pixels differ");
                }).unwrap();
                calls = MEASURED.take();
            }).unwrap();
            assert_eq!(live.controls.len(), full.controls.len());
            assert_eq!(live.row_ids, full.row_ids);
            for (a, b) in live.controls.iter().zip(&full.controls) {
                assert_eq!((&a.path, &a.name, a.rect, a.role, a.disabled), (&b.path, &b.name, b.rect, b.role, b.disabled));
            }
            (calls, rebound)
        }

        #[test]
        fn scrolling_nested_rows_matches_full_lowering() {
            let template = "scroll #outer h-[72px] w-full\n  scroll #inner h-[100px] w-full\n    for row in {rows}\n      button h-[40px] @click=\"read:{row}\"\n        \"{caption}:{row}\"\n";
            let data = br#"{"caption":"old","inuit":{"scroll":{"screen/outer":1}},"rows":["a","b","c","d","e"]}"#;
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let mut context: Value = serde_json::from_slice(data).unwrap();
            compare(&mut live, &mut full, &[], (180., 120., 1.25));
            assert_eq!(live.retained.as_ref().unwrap().bindings.is_some(), inuit_inaug::binding().is_some());
            for (i, scale) in [1.25, 1.25, 1.25, 1.5, 1.5].into_iter().enumerate() {
                context["inuit"]["scroll"] = json!({"screen/outer": 14.75, "screen/outer/inner": 19.375 * i as f32});
                if i == 1 { context["caption"] = json!("new"); }
                if i == 2 { context["rows"][2] = json!("changed"); }
                if i == 4 { context["inuit"]["scroll"].as_object_mut().unwrap().remove("screen/outer"); }
                let bytes = serde_json::to_vec(&context).unwrap();
                for view in [&live, &full] { view.handle().set_data(&bytes).unwrap(); }
                compare(&mut live, &mut full, &[], (180., 120., scale));
                if i == 1 {
                    live.show(&[], 180., 120., scale, &mut |frame| {
                        assert!(frame.screen.nodes.iter().any(|n| n.text == "new:a"));
                        let offsets: Vec<_> = frame.screen.nodes.iter().filter(|n| n.kind == Kind::Scroll).map(|n| n.scroll).collect();
                        assert_eq!(offsets, [14.75 * scale, 19.375 * scale]);
                    }).unwrap();
                }
            }
        }

        #[test]
        fn escaped_scroll_bindings_read_the_new_value() {
            let template = "span\n  \"{inuit.scroll.y}\"\n";
            let data = br#"{"inuit":{"scroll":{"y":1}}}"#;
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            live.ir = String::from_utf8(live.ir).unwrap().replace("inuit.scroll", r"in\u0075it.scroll").into_bytes();
            compare(&mut live, &mut full, &[], (180., 120., 1.));
            assert!(live.retained.as_ref().unwrap().bindings.is_none());
            for view in [&live, &full] {
                view.handle().set_data(br#"{"in\u0075it":{"scro\u006cl":{"y":42}}}"#).unwrap();
            }
            compare(&mut live, &mut full, &[], (180., 120., 1.));
        }

        #[test]
        fn direct_edits_move_later_bindings_and_miss_on_structural_changes() {
            let template = "vstack\n  span\n    \"{a}\"\n  span\n    \"{a}\"\n  span\n    \"{b}\"\n";
            let data = br#"{"a":"cat","b":"cat"}"#;
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let size = (180., 120., 1.);
            compare(&mut live, &mut full, &[], size);
            if inuit_inaug::binding().is_some() {
                // The matcher moves three string uses, not their enclosing stacks.
                assert_eq!(live.retained.as_ref().unwrap().bindings.as_ref().unwrap().text.len(), 3);
            }
            for (a, b, direct) in [
                ("cats", "cat", true), ("cats", "猫", true), ("c", "猫", true),
                ("猫🐾", "猫", true), ("山", "川", false), ("山", "川岸", true),
                ("d", "bird", false), ("", "bird", false), ("line\nbreak", "bird", false),
                ("line\nbreak", "dog", true),
            ] {
                let bytes = serde_json::to_vec(&json!({"a": a, "b": b})).unwrap();
                for view in [&live, &full] { assert!(view.handle().set_data(&bytes).unwrap()); }
                let (_, hit) = compare_edit(&mut live, &mut full, &[], size);
                assert_eq!(hit, direct && inuit_inaug::binding().is_some(), "{a:?} {b:?}");
            }
        }

        #[test]
        fn repeated_row_edits_match_a_full_read_across_press_and_release() {
            let template = "for item in {items}\n  button @click=\"open\"\n    \"{item.label}\"\n";
            // The two labels start equal, and the caller puts the extra key
            // before the list. The compact frame has a different byte order.
            let data = |label: &str| format!(r#"{{ "z": "cat", "items": [{{"label":"cat"}}, {{"label":{}}}] }}"#,
                serde_json::to_string(label).unwrap());
            let make = || screen(template, data("cat").as_bytes());
            let (mut live, mut full) = (make(), make());
            let size = (180., 120., 1.);
            compare(&mut live, &mut full, &[], size);
            for (label, event) in [
                ("cats", None), ("cat", None), ("猫", None), ("longer", Some(Input::PressDown(2., 2.))),
                ("dog", Some(Input::PressUp(2., 2.))), ("cat", None), ("line\nbreak", None),
            ] {
                for view in [&live, &full] { assert!(view.handle().set_data(data(label).as_bytes()).unwrap()); }
                compare(&mut live, &mut full, event.as_slice(), size);
            }
        }

        #[test]
        fn direct_edits_can_reuse_the_readers_grouping_space() {
            let ir = json!({"version":7,"root":[{"kind":"text","content":"x".repeat(1280)},
                {"kind":"text","bind":"value"}]});
            let make = || {
                let host = Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
                ScreenFrames::from_ir(host, serde_json::to_vec(&ir).unwrap(), br#"{"value":"cat"}"#).unwrap()
            };
            let (mut live, mut full) = (make(), make());
            let size = (320., 240., 1.);
            compare(&mut live, &mut full, &[], size);
            for value in ["cats", "cat"] {
                let data = serde_json::to_vec(&json!({"value":value})).unwrap();
                for view in [&live, &full] { assert!(view.handle().set_data(&data).unwrap()); }
                assert_eq!(compare_edit(&mut live, &mut full, &[], size).1, inuit_inaug::binding().is_some());
            }
        }

        #[test]
        fn direct_label_changes_release_old_shapings_and_reuse_the_last_binding() {
            if inuit_inaug::binding().is_none() { return; }
            let template = "span\n  \"{label}\"\n";
            let data = br#"{"label":"first"}"#;
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let size = (180., 120., 1.);
            compare(&mut live, &mut full, &[], size);
            for i in 0..16 {
                let label = format!("Update {i:06}");
                let bytes = serde_json::to_vec(&json!({"label":label})).unwrap();
                for view in [&live, &full] { assert!(view.handle().set_data(&bytes).unwrap()); }
                assert!(compare_edit(&mut live, &mut full, &[], size).1);
                let cache = &live.host.shaped;
                let mut entries = cache.slots.iter().flatten();
                let current = entries.next().unwrap();
                assert_eq!(current.text, label);
                assert!(entries.next().is_none());
                assert_eq!(cache.bytes, retained_bytes(&cache.slots) + current.bytes());
            }
            assert!(compare_edit(&mut live, &mut full, &[], size).1);
        }

        #[cfg(feature = "gpui-wrap")]
        #[test]
        fn gpui_label_edits_match_cold_shaping_and_release_replaced_spans() {
            let make = || {
                let mut view = screen("if {visible}\n  span w-16 text-[17px]\n    \"{label}\"\n", br#"{}"#);
                view.host = view.host.with_gpui_wrapping();
                view
            };
            let (mut live, mut full) = (make(), make());
            // At this size, ">suffix1507" and "A-" share a cache slot. Neither
            // a collision nor a switch to bidi text may strand an old span.
            for label in ["m.\\a->b", "m.\\a->cd", "m.\\a->ef", "A.\\a->ef", "é.\\a->ef",
                          "é.\\b->ef", "é.\\b->e\u{301}", "é.\\b->e\u{301}\r\nnext", "done",
                          "A->one", "A->two", "A->suffix1507", "A->three", "end",
                          "A->four", "A->five", "A->שלום", "done", ""] {
                let data = serde_json::to_vec(&json!({"label": label, "visible": !label.is_empty()})).unwrap();
                for view in [&live, &full] { view.handle().set_data(&data).unwrap(); }
                full.host.shaped.clear();
                compare(&mut live, &mut full, &[], (140., 160., 1.25));
                let cache = &live.host.shaped;
                assert_eq!(cache.is_empty(), label.is_empty());
                let mut retained = retained_bytes(&cache.slots);
                if let Some(recent) = cache.gpui.as_ref().and_then(|s| s.recent.as_deref()) { retained += size_of_val(recent); }
                for entry in cache.slots.iter().flatten() {
                    retained += entry.bytes();
                    assert!(label.contains(&entry.text), "kept {:?} after edit to {label:?}", entry.text);
                }
                assert_eq!(cache.bytes, retained);
            }
        }

        #[test]
        fn direct_label_edits_retire_renamed_and_ambiguous_actions_only() {
            let template = "for item in {items}\n  button @click=\"open\"\n    \"{item.label}\"\n";
            let data = |name| serde_json::to_vec(&json!({"items":[
                {"id":"a","label":name}, {"id":"b","label":"Open"}, {"label":"Open"}
            ]})).unwrap();
            let mut live = screen(template, &data("Open")).on_event(|_| panic!("retired action fired"));
            live.show(&[], 200., 240., 1., &mut |_| {}).unwrap();
            let buttons = |view: &ScreenFrames| view.controls.iter().enumerate().filter(|(_, c)| c.role == Role::Button)
                .map(|(i, c)| (view.reader_key(i).into_owned(), c.activate.clone())).collect::<Vec<_>>();
            let old = buttons(&live);
            live.handle().set_data(&data("Rename")).unwrap();
            old[0].1();
            old[2].1();
            live.show(&[], 200., 240., 1., &mut |frame| assert_eq!(frame.rows.is_none(), inuit_inaug::binding().is_some())).unwrap();
            let new = buttons(&live);
            assert_ne!(old[0].0, new[0].0);
            assert_eq!(old[1].0, new[1].0);
            assert_ne!(old[2].0, new[2].0);
        }

        #[test]
        fn direct_edits_track_repeated_keys_around_a_label() {
            let template = "for item in {items}\n  vstack\n    span\n      \"{item.key}\"\n    button @click=\"open\"\n      \"{item.label}\"\n    span\n      \"{item.key}\"\n";
            let data = |key, label| serde_json::to_vec(&json!({"items":[{"key":"one","label":"A"},{"key":key,"label":label}]})).unwrap();
            let mut live = screen(template, &data("two", "A"));
            let mut full = screen(template, &data("two", "A"));
            let size = (200., 240., 1.);
            compare(&mut live, &mut full, &[], size);
            for (key, label) in [("longer", "A"), ("longer", "A"), ("longer", "B"), ("two", "B"), ("two", "A")] {
                for view in [&live, &full] { view.handle().set_data(&data(key, label)).unwrap(); }
                assert_eq!(compare_edit(&mut live, &mut full, &[], size).1, inuit_inaug::binding().is_some());
            }
        }

        #[test]
        fn replacing_only_a_bound_row_key_retires_the_cached_button_action() {
            for field in ["id", "key"] {
                let template = format!("for item in {{items}}\n  vstack\n    span\n      \"{{item.{field}}}\"\n    button @click=\"open\"\n      \"Open\"\n");
                let data = |first| serde_json::to_vec(&json!({"items":[{(field):first},{(field):"b"}]})).unwrap();
                let count = Rc::new(Cell::new(0));
                let log = count.clone();
                let mut live = screen(&template, &data("a")).on_event(move |_| log.set(log.get() + 1));
                let mut full = screen(&template, &data("a"));
                let size = (200., 240., 1.);
                compare(&mut live, &mut full, &[], size);
                let buttons = |view: &ScreenFrames| view.controls.iter().filter(|c| c.role == Role::Button)
                    .map(|c| c.activate.clone()).collect::<Vec<_>>();
                let old = buttons(&live);
                for view in [&live, &full] { view.handle().set_data(&data("c")).unwrap(); }
                let (_, hit) = compare_edit(&mut live, &mut full, &[], size);
                assert_eq!(hit, inuit_inaug::binding().is_some());
                let new = buttons(&live);
                assert!(!Rc::ptr_eq(&old[0], &new[0]));
                if hit { assert!(Rc::ptr_eq(&old[1], &new[1])); }
                old[0]();
                live.show(&[], 200., 240., 1., &mut |_| {}).unwrap();
                assert_eq!(count.get(), 0);
                new[0]();
                live.show(&[], 200., 240., 1., &mut |_| {}).unwrap();
                assert_eq!(count.get(), 1);
            }
        }

        #[test]
        fn escaped_edits_update_every_use_but_not_equal_text() {
            let template = "vstack\n  span\n    \"{before}\"\n  button @click=\"open\"\n    \"{label}\"\n  span\n    \"abcd\"\n  span\n    \"{label}\"\n";
            let data = |before, label| serde_json::to_vec(&json!({"before": before, "label": label})).unwrap();
            let seed = data("A", "a\"b");
            let (mut live, mut full) = (screen(template, &seed), screen(template, &seed));
            let size = (200., 240., 1.);
            compare(&mut live, &mut full, &[], size);
            for label in ["a\"b", "abcd", "c\"d"] {
                let bytes = data("longer", label);
                for view in [&live, &full] { view.handle().set_data(&bytes).unwrap(); }
                assert_eq!(compare_edit(&mut live, &mut full, &[], size).1, inuit_inaug::binding().is_some());
            }
        }

        #[test]
        fn edited_rows_match_a_rebuild_including_actions_and_viewport_changes() {
            let template = include_str!("../../../examples/companion/CompanionScreen.inui");
            let mut context: Value = serde_json::from_slice(include_bytes!("../../../examples/companion/context.json")).unwrap();
            context["items"] = (0..320).map(|i| {
                let mut row = context["items"][i % 5].clone();
                row["id"] = i.into();
                row
            }).collect();
            let data = serde_json::to_vec(&context).unwrap();
            // Serial cold shaping can exceed the default arena on one core.
            let make = || {
                let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
                let host = Host::with_room(font.to_vec(), 0, 8 * 1024 * 1024).unwrap();
                ScreenFrames::new(host, template, &data).unwrap()
            };
            let (mut live, mut full) = (make(), make());
            compare(&mut live, &mut full, &[], (390., 844., 2.));
            for (row, key, value, width, direct) in [
                (1, "label", "Ridge map!", 390., true), (319, "tag", "later", 390., true),
                (0, "label", "A long row that wraps over several lines and pushes later rows out of view", 390., true),
                (0, "label", "Lake trail", 390., true),
                (0, "tag", "First\nA", 390., false),
                (1, "label", "First\nA", 390., false),
                (0, "label", "A longer preceding string", 390., true),
                (1, "label", "First\nB", 390., true),
                (0, "tag", "First\nB", 390., false),
                (0, "tag", "First\nC", 390., true),
                (1, "label", "First\nBB", 390., false),
                (1, "label", "First\nBC", 390., true),
                (1, "label", "Short", 360., false), (1, "id", "new", 360., false),
                (1, "label", "Next", 360., false),
            ] {
                context["items"][row][key] = value.into();
                let bytes = serde_json::to_vec(&context).unwrap();
                for view in [&live, &full] { assert!(view.handle().set_data(&bytes).unwrap()); }
                let (_, hit) = compare_edit(&mut live, &mut full, &[], (width, 844., 2.));
                assert_eq!(hit, direct && inuit_inaug::binding().is_some(), "{row} {key}");
            }
            // Queue two full edits, resize, then change one row in the rebuilt tree.
            for label in ["Queued", "A longer label that wraps onto a second line"] {
                for row in context["items"].as_array_mut().unwrap() { row["label"] = label.into(); }
                context["inuit"] = json!({"scroll":{"screen/#0":105.25}});
                let bytes = serde_json::to_vec(&context).unwrap();
                for view in [&live, &full] { assert!(view.handle().set_data(&bytes).unwrap()); }
            }
            compare(&mut live, &mut full, &[], (360., 844., 2.));
            compare(&mut live, &mut full, &[], (390., 844., 2.));
            context["items"][3]["label"] = "Short".into();
            let bytes = serde_json::to_vec(&context).unwrap();
            for view in [&live, &full] { assert!(view.handle().set_data(&bytes).unwrap()); }
            compare(&mut live, &mut full, &[], (390., 844., 2.));
            // Drop the loop, then grow it again after a rejected update.
            context["items"] = json!([]);
            let empty = serde_json::to_vec(&context).unwrap();
            for update in [&empty, &data] {
                for view in [&live, &full] {
                    assert!(view.handle().set_data(update).unwrap());
                    assert!(view.handle().set_data(b"[").is_err());
                }
                compare(&mut live, &mut full, &[], (390., 844., 2.));
            }
        }

        #[test]
        fn binding_a_long_key_does_not_take_room_from_layout() {
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            for (count, len, room) in [(8, 1795, 59456), (1, 3574, 13504)] {
                let key = format!("é/{}//尾", "x".repeat(len));
                let button = json!({"kind":"button", "onClick":"open/a", "style":{"height":32,"width":160,"id":key},
                    "children":[{"kind":"text","bind":"item.id","content":""}]});
                let ir = json!({"version":7,"root":[{"kind":"forEach","bind":"rows","itemName":"item","itemBody":[button]}]});
                let mut rows: Vec<_> = (0..count).map(|i| json!({"id":format!("k{i}"),"name":format!("v{i}")})).collect();
                let make = |room| {
                    let host = Host::with_room(font.to_vec(), 0, room).unwrap();
                    ScreenFrames::from_ir(host, serde_json::to_vec(&ir).unwrap(), &serde_json::to_vec(&json!({"rows":rows})).unwrap()).unwrap()
                };
                let (mut live, mut full) = (make(room), make(HOST_ROOM));
                let size = (240., 480., 1.);
                compare(&mut live, &mut full, &[], size);
                for id in ["xy", "猫/a", "zz", "k0"] {
                    rows[0]["id"] = id.into();
                    let data = serde_json::to_vec(&json!({"rows":rows})).unwrap();
                    for view in [&live, &full] { assert!(view.handle().set_data(&data).unwrap()); }
                    compare(&mut live, &mut full, &[], size);
                }
            }
        }

        #[test]
        fn oversized_loop_bindings_fall_back_to_the_full_reader() {
            // Displaying a key saves each row's scope, including the list
            // name. The full reader only needs the original name once.
            let list = "x".repeat(8192);
            let label = json!({"kind":"text", "bind":"item.id", "content":"",
                "style":{"classes":["text-sm"]}});
            let ir = json!({"version":7,"root":[{"kind":"forEach","bind":list,
                "itemName":"item","itemBody":[label]}]});
            let mut context = json!({(list.clone()):vec![json!({"id":"A"}); 16]});
            let make = || {
                let host = Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
                ScreenFrames::from_ir(host, serde_json::to_vec(&ir).unwrap(), &serde_json::to_vec(&context).unwrap()).unwrap()
            };
            let (mut live, mut full) = (make(), make());
            let size = (200., 240., 1.);
            compare(&mut live, &mut full, &[], size);
            assert!(live.retained.as_ref().unwrap().bindings.is_none());
            context[&list][1]["id"] = "B".into();
            let data = serde_json::to_vec(&context).unwrap();
            for view in [&live, &full] { assert!(view.handle().set_data(&data).unwrap()); }
            assert!(!compare_edit(&mut live, &mut full, &[], size).1);
        }

        #[test]
        fn repeated_classes_follow_keyed_rows_after_structural_edits() {
            let template = include_str!("../../../examples/companion/CompanionScreen.inui");
            let data = include_bytes!("../../../examples/companion/context.json");
            let mut context: Value = serde_json::from_slice(data).unwrap();
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let size = (390., 844., 1.);
            compare(&mut live, &mut full, &[], size);
            for step in 0..4 {
                let rows = context["items"].as_array_mut().unwrap();
                match step {
                    0 => rows.insert(1, json!({"id": 42, "label": "New", "tag": "open"})),
                    1 => rows.swap(0, 3),
                    2 => { rows.remove(1); }
                    _ => rows[0]["label"] = "A \"quote\" and a \\slash".into(),
                }
                for direct in [false, true] {
                    if direct { context["items"][1]["tag"] = format!("tag{step}").into(); }
                    let bytes = serde_json::to_vec(&context).unwrap();
                    for view in [&live, &full] { assert!(view.handle().set_data(&bytes).unwrap()); }
                    let (_, hit) = compare_edit(&mut live, &mut full, &[], size);
                    assert_eq!(hit, direct && inuit_inaug::binding().is_some(), "step {step}");
                }
            }
        }

        #[test]
        fn replacing_a_mesh_with_boxes_restores_the_child_on_later_edits() {
            let template = r#"if {depth}
  vstack mesh-3d w-[48px] h-[48px]
    vstack w-[24px] h-[12px] bg-[#ec5247] triangle-[-1,-1,2,1,-1,2,0,1,2]
else
  vstack w-[48px] h-[48px]
    vstack w-[24px] h-[12px] bg-[#ec5247]
span
  "{label}"
"#;
            let data = br#"{"depth":true,"label":"A"}"#;
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let size = (96., 96., 1.);
            compare(&mut live, &mut full, &[], size);
            for (depth, label) in [(false, "A"), (false, "B"), (true, "B"), (false, "C"), (false, "D")] {
                let data = serde_json::to_vec(&json!({"depth":depth,"label":label})).unwrap();
                for view in [&live, &full] { assert!(view.handle().set_data(&data).unwrap()); }
                compare(&mut live, &mut full, &[], size);
            }
        }

        #[test]
        fn retained_inline_layout_tracks_style_boundaries_when_words_stay_the_same() {
            let template = "p #title\n  span font-bold\n    \"{first}\"\n  \"{last}\"\n";
            let data = br#"{"first":"Night","last":" train"}"#;
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let size = (84., 100., 1.);
            compare(&mut live, &mut full, &[], size);
            compare(&mut live, &mut full, &[], size);
            for view in [&mut live, &mut full] {
                view.handle().set_data(br#"{"first":"Ni","last":"ght train"}"#).unwrap();
            }
            compare(&mut live, &mut full, &[], size);
        }

        #[test]
        fn companion_remeasures_only_the_changed_row() {
            let template = include_str!("../../../examples/companion/CompanionScreen.inui");
            let data = include_bytes!("../../../examples/companion/context.json");
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let size = (390., 844., 2.);
            compare(&mut live, &mut full, &[], size);
            let mut context: Value = serde_json::from_slice(data).unwrap();
            for label in ["Ridge map!", "A long label that wraps over several lines and moves the following rows", "Short"] {
                context["items"][1]["label"] = label.into();
                let bytes = serde_json::to_vec(&context).unwrap();
                for s in [&live, &full] { assert!(s.handle().set_data(&bytes).unwrap()); }
                let calls = compare(&mut live, &mut full, &[], size);
                assert!(calls.iter().any(|text| text == label));
                assert!(calls.iter().all(|text| text == label || text == "day_hike"), "{calls:?}");
            }
            assert!(compare(&mut live, &mut full, &[], size).is_empty());
            // The retained layout can supply the whole tree on another draw.
            SAVE_READS.set(0);
            live.show(&[], size.0, size.1, size.2, &mut |_| {}).unwrap();
            assert_eq!(SAVE_READS.get(), 0);
        }

        #[test]
        fn a_frame_measures_a_text_twice_at_most() {
            let template = include_str!("../../../examples/companion/CompanionScreen.inui");
            let data = include_bytes!("../../../examples/companion/context.json");
            let ir = inuit_crepus::lower_for_inuit(template).unwrap();
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            let mut host = Host::new(font.to_vec(), 0).unwrap();
            let frame = host.frame(ir.as_bytes(), data, 390., 844., 2.).unwrap();
            let texts = frame.screen.nodes.iter().filter(|node| node.kind == Kind::Text).count();
            MEASURED.with_borrow_mut(Vec::clear);
            host.frame(ir.as_bytes(), data, 390., 844., 2.).unwrap();
            let calls = MEASURED.take();
            // Each stack around a text asks for it at its own width and again at
            // the room the stack has. No stack around those asks must ask again.
            assert!(calls.len() <= 2 * texts, "each of {texts} texts was measured {:1.1} times: {calls:?}", calls.len() as f32 / texts as f32);
        }

        /// Lays the companion screen out with a host, and gives the rects of
        /// its nodes and its records as values that outlive the frame.
        fn laid_out(host: &mut Host, ir: &[u8], data: &[u8], width: f32) -> (Vec<[f32; 4]>, Vec<DrawRecord>) {
            let frame = host.frame(ir, data, width, 844., 2.).unwrap();
            let rects = frame.layout.nodes.iter().map(|node| [node.rect.x, node.rect.y, node.rect.w, node.rect.h]).collect();
            (rects, frame.records.to_vec())
        }

        #[test]
        fn edits_and_field_removal_release_replaced_shapings() {
            let template = "vstack\n  span\n    \"{label}\"\n  if {visible}\n    input bind=q w-60 h-12\n";
            let data = br#"{"visible":false,"label":"Ready"}"#;
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            for i in 0..=17 {
                let label = format!("مرحبا 猫 café {i}");
                let field = match i {
                    0..=7 => format!("edit {i}"),
                    8..=15 => format!("हिन्दी שלום {i}"),
                    16 => "a".repeat(16384),
                    _ => String::new(),
                };
                let bytes = serde_json::to_vec(&json!({"visible": i != 17, "label": label, "q": field})).unwrap();
                for view in [&live, &full] { view.handle().set_data(&bytes).unwrap(); }
                full.host.shaped.clear();
                compare(&mut live, &mut full, &[], (240., 96., 1.));
                let cache = &live.host.shaped;
                let retained = retained_bytes(&cache.slots) + cache.slots.iter().flatten().map(Shaping::bytes).sum::<usize>();
                assert_eq!(cache.bytes, retained);
                assert_eq!(retained, full.host.shaped.bytes, "edit {i}");
            }
        }

        #[test]
        fn retained_fields_share_shaping_but_keep_click_stops_after_an_edit() {
            let mut view = screen("vstack\n  input bind=q w-60 h-12\n  input bind=r w-60 h-12\n", br#"{"q":"f","r":"other"}"#);
            view.show(&[], 240., 96., 1., &mut |_| {}).unwrap();
            SHAPED.with_borrow_mut(Vec::clear);
            view.show(&[Input::Text("i".into())], 240., 96., 1., &mut |_| {}).unwrap();
            assert_eq!(SHAPED.take(), ["fi"]);
            let mut middle = 0.;
            view.show(&[], 240., 96., 1., &mut |frame| {
                let node = frame.layout.nodes[frame.input_stops[0].0 as usize];
                middle = node.text_origin.0 + node.text.unwrap().width * 0.5;
            }).unwrap();
            assert!(SHAPED.take().is_empty());
            view.show(&[Input::Tap(middle, 18.), Input::Text("!".into())], 240., 96., 1., &mut |_| {}).unwrap();
            assert_eq!(view.field().unwrap().text, "f!i");
        }

        #[test]
        fn a_text_is_shaped_once_while_the_fonts_of_its_host_stay() {
            let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/companion/CompanionScreen.inui")).unwrap();
            let data = include_bytes!("../../../examples/companion/context.json");
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            let mut host = Host::new(font.to_vec(), 0).unwrap();
            let first = laid_out(&mut host, ir.as_bytes(), data, 390.);
            SHAPED.with_borrow_mut(Vec::clear);
            BROKEN.with_borrow_mut(Vec::clear);
            // The same data again shapes no text and breaks no lines: every
            // text is only copied into the frame. At another width the lines
            // are broken again and no text is shaped.
            assert_eq!(laid_out(&mut host, ir.as_bytes(), data, 390.), first);
            assert_eq!(SHAPED.take(), Vec::<String>::new());
            assert_eq!(BROKEN.take(), Vec::<String>::new());
            laid_out(&mut host, ir.as_bytes(), data, 320.);
            assert_eq!(SHAPED.take(), Vec::<String>::new());
            assert!(!BROKEN.take().is_empty());
            // Of a screen where one row changed, only the changed text is shaped,
            // and only its lines are broken again: once for each room it is
            // measured at.
            let mut context: Value = serde_json::from_slice(data).unwrap();
            context["items"][1]["label"] = "A label no other row has".into();
            let changed = serde_json::to_vec(&context).unwrap();
            laid_out(&mut host, ir.as_bytes(), &changed, 390.);
            assert_eq!(SHAPED.take(), vec!["A label no other row has".to_string()]);
            let broken = BROKEN.take();
            assert!(!broken.is_empty() && broken.iter().all(|text| text == "A label no other row has"), "{broken:?}");
            assert_eq!(laid_out(&mut host, ir.as_bytes(), data, 390.), first);
            assert_eq!(SHAPED.take(), Vec::<String>::new());
            assert_eq!(BROKEN.take(), Vec::<String>::new());
        }

        #[test]
        fn a_new_font_makes_a_host_shape_its_texts_again() {
            let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/companion/CompanionScreen.inui")).unwrap();
            let data = include_bytes!("../../../examples/companion/context.json");
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            let mut host = Host::new(font.to_vec(), 0).unwrap();
            let (_, regular) = laid_out(&mut host, ir.as_bytes(), data, 390.);
            laid_out(&mut host, ir.as_bytes(), data, 390.);
            // The title is semibold. Its glyphs take the room of the bold font
            // from now on, which a shaping kept for the regular font would hide.
            host.set_bold_font(include_bytes!("../../../examples/fonts/Geist-Bold.ttf").to_vec(), 0).unwrap();
            let (_, bold) = laid_out(&mut host, ir.as_bytes(), data, 390.);
            assert_ne!(bold, regular);
            assert!(!SHAPED.take().is_empty());
            host.add_fallback(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf").to_vec(), 0).unwrap();
            laid_out(&mut host, ir.as_bytes(), data, 390.);
            assert!(!SHAPED.take().is_empty());
        }

        #[test]
        fn a_long_list_needs_a_host_with_more_room() {
            let template = include_str!("../../../examples/companion/CompanionScreen.inui");
            let mut context: Value = serde_json::from_slice(include_bytes!("../../../examples/companion/context.json")).unwrap();
            context["items"] = json!((0..400).map(|at| json!({"id": at, "label": "Ridge map", "tag": "day_hike"})).collect::<Vec<_>>());
            // Wrap a long log entry below the list without adding visible records.
            context["log"][0]["json"] = json!("wrap me ".repeat(10000));
            let data = serde_json::to_vec(&context).unwrap();
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            let small = Host::new(font.to_vec(), 0).unwrap();
            let mut screen = ScreenFrames::new(small, template, &data).unwrap();
            let mut errors = Vec::new();
            for _ in 0..5 {
                if let Err(error) = screen.frame(390., 844., 2., &[], &mut |_| {}) {
                    errors.push(error.to_string());
                }
            }
            assert!(errors.iter().any(|error| error.contains("arena is full")), "{errors:?}");
            let large = Host::with_room(font.to_vec(), 0, 12 * 1024 * 1024).unwrap();
            let mut screen = ScreenFrames::new(large, template, &data).unwrap();
            let mut records = 0;
            for _ in 0..5 {
                screen.frame(390., 844., 2., &[], &mut |frame| records = frame.records.len()).unwrap();
            }
            assert!(records > 0 && records < 253 + 6 * 12, "{records} records");
        }

        #[test]
        fn rows_beyond_the_screen_write_no_record() {
            let template = include_str!("../../../examples/companion/CompanionScreen.inui");
            let mut context: Value = serde_json::from_slice(include_bytes!("../../../examples/companion/context.json")).unwrap();
            let ir = inuit_crepus::lower_for_inuit(template).unwrap();
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            let mut host = Host::new(font.to_vec(), 0).unwrap();
            let (mut counts, mut pictures) = (Vec::new(), Vec::new());
            for rows in [80, 320] {
                context["items"] = json!((0..rows).map(|at| json!({"id": at, "label": "Ridge map", "tag": "day_hike"})).collect::<Vec<_>>());
                let data = serde_json::to_vec(&context).unwrap();
                let frame = host.frame(ir.as_bytes(), &data, 390., 844., 2.).unwrap();
                counts.push(frame.records.len());
                pictures.push(software(&frame));
            }
            assert_eq!(counts[0], counts[1], "rows beyond the screen wrote records");
            // The screen with five rows has 253 records, and about six more rows
            // reach the screen.
            assert!(counts[0] < 253 + 6 * 12, "{} records", counts[0]);
            assert_eq!(pictures[0], pictures[1]);
        }

        #[test]
        fn a_host_given_more_room_draws_the_frame_that_did_not_fit() {
            let template = include_str!("../../../examples/companion/CompanionScreen.inui");
            let ir = inuit_crepus::lower_for_inuit(template).unwrap();
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            let mut context: Value = serde_json::from_slice(include_bytes!("../../../examples/companion/context.json")).unwrap();
            let small = serde_json::to_vec(&context).unwrap();
            // More rows can exhaust the reader. Make layout run out of room instead.
            context["items"] = json!((0..400).map(|at| json!({"id": at, "label": "Ridge map", "tag": "day_hike"})).collect::<Vec<_>>());
            context["log"][0]["json"] = json!("wrap me ".repeat(10000));
            let large = serde_json::to_vec(&context).unwrap();
            let mut host = Host::new(font.to_vec(), 0).unwrap();
            let (width, height, scale) = (390., 844., 2.);
            let before = software(&host.frame(ir.as_bytes(), &small, width, height, scale).unwrap());
            let start = host.arena.len();
            let needed = match host.frame(ir.as_bytes(), &large, width, height, scale) {
                Err(FrameError::Full(full)) => full.needed,
                Err(error) => panic!("a list of 400 rows failed for another reason: {error}"),
                Ok(_) => panic!("a list of 400 rows fit into {start} bytes"),
            };
            assert!(needed > start, "a frame that failed asked for {needed} of {start} bytes");
            // A need past the limit and a room that cannot be obtained are refused.
            assert!(!host.grow_room_for(needed, needed - 1), "a need past the limit grew the room");
            assert!(!host.grow_room_for(usize::MAX - 1, usize::MAX), "an impossible room was taken");
            assert!(!host.grow_room_for(start / 2, start), "the room changed without a need for more");
            assert_eq!(host.arena.len(), start, "a refused need changed the room");
            // The need is of one allocation. Later ones need more, so the room doubles.
            assert!(host.grow_room_for(needed, 12 * 1024 * 1024));
            assert_eq!(host.arena.len(), start * 2, "the room did not double");
            let frame = host.frame(ir.as_bytes(), &large, width, height, scale).unwrap();
            assert!(!frame.records.is_empty(), "the list drew no record");
            let after = software(&host.frame(ir.as_bytes(), &small, width, height, scale).unwrap());
            assert!(before == after, "the host drew differently after it was given more room");
        }

        #[test]
        fn the_focus_utilities_of_a_control_are_resolved_once() {
            let template = include_str!("../../../examples/settings/general.inui")
                .replace("button #launch-at-login", "button #launch-at-login focus:bg-[#123456]");
            let mut settings = screen(&template, include_bytes!("../../../examples/settings/default.json"));
            pointer::RESOLVED.with(|count| count.set(0));
            // The ring leaves the control on a Tab and comes back on a BackTab,
            // however many controls stand between.
            for (outlined, key) in [(true, Key::Tab), (false, Key::Tab), (true, Key::BackTab), (false, Key::Tab)] {
                settings.frame(460., 420., 1., &[Input::Key(key)], &mut |source| {
                    assert!(source.records.iter().any(|r| r.color == 0x123456ff) == outlined, "the control with the utility is outlined while the ring is on it");
                }).unwrap();
            }
            assert_eq!(pointer::RESOLVED.get(), 1, "the focus utilities are resolved once, not on every Tab");
        }

        #[test]
        fn failed_frame_does_not_publish_partial_layout() {
            let template = "div\n  span h-1\n    \"{label}\"\n  span\n    \"{other}\"\n";
            let data = br#"{"label":"tiny","other":"before"}"#;
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let size = (120., 80., 1.);
            compare(&mut live, &mut full, &[], size);
            // The records alone must exceed the host's arena.
            let too_many = json!({"label":"tiny", "other":"x".repeat(70_000)});
            for s in [&mut live, &mut full] {
                s.handle().set_data(&serde_json::to_vec(&too_many).unwrap()).unwrap();
                let error = s.frame(120., 80., 1., &[], &mut |_| panic!("partial draw")).unwrap_err();
                assert!(error.contains("arena is full"), "{error}");
                s.handle().set_data(data).unwrap();
            }
            compare(&mut live, &mut full, &[], size);
            for s in [&live, &full] {
                s.handle().set_data(br#"{"label":"tiny","other":"after"}"#).unwrap();
            }
            let calls = compare(&mut live, &mut full, &[], size);
            assert!(!calls.iter().any(|s| s == "tiny"));
        }

        #[test]
        fn panel_edits_match_full_layout_and_paint() {
            let template = include_str!("../../../examples/panel/Panel.inui");
            let data = include_bytes!("../../../examples/panel/data.json");
            let (mut live, mut full) = (screen(template, data), screen(template, data));
            let size = (360., 192., 2.);
            compare(&mut live, &mut full, &[], size);
            for event in [Input::Text("f".into()), Input::Text("é".into()), Input::Key(Key::SelectAll),
                Input::Marked { text: "ab".into(), selected: 1..2 }, Input::Text("files".into())] {
                let calls = compare(&mut live, &mut full, &[event], size);
                assert!(!calls.iter().any(|s| s == "Open file" || s == "Preferences"));
            }
            let mut context: Value = serde_json::from_slice(data).unwrap();
            context["query"] = "files".into();
            context["results"][1] = "Changed".into();
            for s in [&live, &full] { s.handle().set_data(&serde_json::to_vec(&context).unwrap()).unwrap(); }
            let calls = compare(&mut live, &mut full, &[], size);
            assert!(calls.iter().any(|s| s == "Changed"));
            assert!(calls.iter().all(|s| s == "Changed"), "{calls:?}");
            compare(&mut live, &mut full, &[Input::Scroll { x: 50., y: 150., dx: 0., dy: 50. }], size);
            compare(&mut live, &mut full, &[], (150., 180., 1.));
            context["results"].as_array_mut().unwrap().remove(0);
            for s in [&live, &full] { s.handle().set_data(&serde_json::to_vec(&context).unwrap()).unwrap(); }
            compare(&mut live, &mut full, &[], (150., 180., 1.));
        }
    }
}

impl<'f> Measurer<'_, 'f> {
    fn shaping(&mut self, index: u32, text: &str, style: &Style) -> (&Face<'f>, &[Face<'f>], Result<&mut Shaping, inuit_text::shaping::Runs>) {
        let (face, fallbacks, changed) = Self::faces(text, style.family, style.font_weight, style.axes, self.sans, self.bold.as_deref_mut(), self.mono.as_deref_mut(), self.serif.as_deref_mut(), self.serif_bold.as_deref_mut(), self.atlas, self.tried_emoji, self.owned);
        if changed {
            self.shaped.clear();
        }
        let wrapping = self.shaped.wrapping;
        let size = self.shaped.size(index, text, style);
        let kept = self.shaped.kept(text, style, size, |cache| {
            #[cfg(test)]
            SHAPED.with_borrow_mut(|texts| texts.push(text.to_owned()));
            wrapping.shape(face, fallbacks, text, style, size, Some(cache))
        });
        (face, fallbacks, kept)
    }

    /// Lays a text out from what the host keeps: its shaping, which is made
    /// now when the host has none for this text at this size and weight, and
    /// its lines for this room, which are copied when it has them and broken
    /// now when it has none.
    fn laid<'a>(&mut self, index: u32, text: &str, style: &Style, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        let (height, clamp) = (style.line_height, style.line_clamp);
        let wrapping = self.shaped.wrapping;
        let (face, fallbacks, kept) = self.shaping(index, text, style);
        if let Some(lines) = kept.as_ref().ok().and_then(|s| s.lines(room.to_bits(), height, clamp)) {
            return Ok(TextLayout { glyphs: scratch.put_slice(&lines.glyphs)?, cells: scratch.put_slice(&lines.cells)?, ..lines.laid });
        }
        #[cfg(test)]
        BROKEN.with_borrow_mut(|texts| texts.push(text.to_owned()));
        let runs = match &kept { Ok(shaping) => &shaping.runs, Err(runs) => runs };
        let laid = wrapping.layout((face, fallbacks), text, style, room, runs, scratch)?;
        if let Ok(shaping) = kept {
            let more = shaping.keep_lines(room, height, clamp, &laid);
            self.shaped.grew(more);
        }
        Ok(laid)
    }
}

impl Fonts for Measurer<'_, '_> {
    fn faces(&mut self, text: &str, family: Family, weight: u16, axes: FontAxes) -> (&Face<'_>, &[Face<'_>]) {
        let (face, fallbacks, changed) = Self::faces(text, family, weight, axes, self.sans, self.bold.as_deref_mut(), self.mono.as_deref_mut(), self.serif.as_deref_mut(), self.serif_bold.as_deref_mut(), self.atlas, self.tried_emoji, self.owned);
        // A fallback that was just added makes every shaping kept before it wrong.
        if changed {
            self.shaped.clear();
        }
        (face, fallbacks)
    }
}

impl<'f> Measurer<'_, 'f> {
    /// [`Fonts::faces`] for the fields of a measurer, and true when a fallback
    /// was just added.
    #[allow(clippy::too_many_arguments)]
    fn faces<'h>(
        text: &str,
        family: Family,
        weight: u16,
        axes: FontAxes,
        sans: &'h mut Font<'f>,
        bold: Option<&'h mut Font<'f>>,
        mono: Option<&'h mut Font<'f>>,
        serif: Option<&'h mut Font<'f>>,
        serif_bold: Option<&'h mut Font<'f>>,
        atlas: &'h mut Atlas<'f>,
        tried_emoji: &'h mut bool,
        owned: &'h mut Vec<FontBytes>,
    ) -> (&'h Face<'f>, &'h [Face<'f>], bool) {
        let bucket = weight;
        let font = match (family, serif) {
            (Family::Serif, Some(font)) if bucket >= inuit_text::BOLD_FROM && !font.variable => {
                serif_bold.unwrap_or(font)
            }
            (Family::Serif, Some(font)) => font,
            (Family::Mono, _) => mono.unwrap_or(&mut *sans),
            _ if bucket >= inuit_text::BOLD_FROM && !sans.variable => {
                bold.unwrap_or(&mut *sans)
            }
            _ => &mut *sans,
        };
        let face = font.face(bucket, axes);
        // Check before line breaking so the first emoji already has the right
        // advance. A missing letter in another script need not load a 192 MB
        // collection: only the symbol ranges of Apple's cmap can supply ink.
        // True when a fallback was just added, which makes every shaping made before it wrong.
        let mut changed = false;
        if cfg!(target_os = "macos") && !*tried_emoji && !text.is_ascii() {
            let fallbacks = atlas.fallback_faces_with_axes(weight, axes);
            if text.chars().any(|ch| {
                matches!(ch, '©' | '®' | '\u{203c}'..='\u{3299}' | '\u{1f000}'..='\u{1faff}')
                    && face.glyph(ch) == 0 && fallbacks.iter().all(|f| f.glyph(ch) == 0)
            }) {
                *tried_emoji = true;
                if let Some((bytes, index)) = read_system_face(EMOJI_FONT) {
                    let bytes = FontBytes::new(bytes);
                    // SAFETY: the host drops its atlas before its owned fonts.
                    if atlas.add_fallback(unsafe { bytes.lend() }, index).is_ok() {
                        owned.push(bytes);
                        changed = true;
                    }
                }
            }
        }
        (face, atlas.fallback_faces_with_axes(weight, axes), changed)
    }
}
