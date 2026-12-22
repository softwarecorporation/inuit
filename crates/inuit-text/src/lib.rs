//! Text for Inuit, without a standard library.
//!
//! With `shaping`, HarfRust shapes runs of one script, direction and face.
//! Without an allocator the guest maps characters and applies pair kerning.
//! Both paths break lines in logical order. Line breaking
//! decides where each line ends: at a space when the next word does not fit,
//! and inside a word that is longer than a line.
//!
//! A glyph is drawn from a mask: one byte of coverage for each device pixel.
//! [`rasterize`] makes masks from the font's outlines, on a host or in a
//! guest, so the same font gives the same masks everywhere. An [`Atlas`] can
//! keep them for a host that has `alloc`.
//!
//! A variable font is set to the weight it is asked for. A font with CFF
//! outlines and a font with TrueType outlines are drawn the same way.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]

#[cfg(feature = "shaping")]
extern crate alloc;

#[cfg(feature = "shaping")]
pub mod shaping;

/// The paragraph's start edge. The allocator-free guest draws left to right.
pub fn starts_right(text: &str) -> bool {
    #[cfg(feature = "shaping")]
    { unicode_bidi::get_base_direction(text) == unicode_bidi::Direction::Rtl }
    #[cfg(not(feature = "shaping"))]
    { let _ = text; false }
}

use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use inuit_core::scratch::{Full, Scratch, ScratchVec};
use inuit_core::tree::{Family, Style};
use ttf_parser::gpos::{PairAdjustment, PositioningSubtable, ValueRecord};
use ttf_parser::opentype_layout::LayoutTable;
use ttf_parser::GlyphId;

/// The font could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontError {
    /// The bytes are not a TrueType or OpenType font, or `index` names no face.
    BadFont,
}

/// The weight axis of a variable font.
const WEIGHT: ttf_parser::Tag = ttf_parser::Tag(u32::from_be_bytes(*b"wght"));

/// The feature of `GPOS` that holds pair kerning.
const KERN: ttf_parser::Tag = ttf_parser::Tag(u32::from_be_bytes(*b"kern"));

/// The scripts whose kerning is read, in order of preference.
const SCRIPTS: [ttf_parser::Tag; 2] = [
    ttf_parser::Tag(u32::from_be_bytes(*b"DFLT")),
    ttf_parser::Tag(u32::from_be_bytes(*b"latn")),
];

/// The least weight drawn with the bold font of a family, when the regular
/// font is not variable and a bold file was given.
pub const BOLD_FROM: u16 = 600;

/// How many pair adjustments a face remembers. A screen measures each of its
/// texts again on every frame, and the same pairs come back each time.
const REMEMBERED_PAIRS: usize = 512;

/// How many remembered pairs share a set. A pair that finds every slot of
/// its set taken replaces the first of them.
const WAYS: usize = 4;

/// [`Remembered::set`] shifts by 25 bits to choose one of the 128 sets that
/// [`REMEMBERED_PAIRS`] slots make, [`WAYS`] to a set.
const _: () = assert!(REMEMBERED_PAIRS / WAYS == 1 << 7);

/// Pair adjustments read from a face's tables. Each pair is kept in one of
/// the [`WAYS`] slots of the set its number hashes to. The slots are atomic,
/// so a face can be read from several threads, as it could be before it
/// remembered pairs.
struct Remembered {
    /// Each pair as its two glyph numbers. Zero is an empty slot, which no
    /// pair that is looked up has: a pair with glyph 0 is never kerned.
    pairs: [AtomicU32; REMEMBERED_PAIRS],
    /// Each pair's adjustment in font units.
    adjustments: [AtomicI32; REMEMBERED_PAIRS],
}

impl Remembered {
    /// Nothing remembered.
    const fn new() -> Self {
        Self { pairs: [const { AtomicU32::new(0) }; REMEMBERED_PAIRS], adjustments: [const { AtomicI32::new(0) }; REMEMBERED_PAIRS] }
    }

    /// The first slot of the set a pair belongs to. The top seven bits of the
    /// pair's number, multiplied by an odd constant, mix its two glyph numbers.
    fn set(key: u32) -> usize {
        (key.wrapping_mul(0x9E37_79B9) as usize >> 25) * WAYS
    }

    /// The adjustment remembered for a pair, when it is in its set.
    fn get(&self, key: u32) -> Option<i32> {
        let set = Self::set(key);
        (0..WAYS).find_map(|way| {
            let slot = set + way;
            self.pairs.get(slot).filter(|pair| pair.load(Ordering::Acquire) == key).map(|_| self.adjustments.get(slot).map_or(0, |held| held.load(Ordering::Relaxed)))
        })
    }

    /// Keeps the adjustment of a pair in its set, in an empty slot or else in
    /// the first of the set.
    fn keep(&self, key: u32, adjustment: i32) {
        let set = Self::set(key);
        let free = (0..WAYS).find(|way| self.pairs.get(set + way).is_none_or(|pair| pair.load(Ordering::Relaxed) == 0)).unwrap_or(0);
        let slot = set + free;
        // The adjustment is stored before the pair that names it, and read
        // after, so a face shared between threads never pairs a key with
        // another pair's adjustment.
        if let Some(held) = self.adjustments.get(slot) {
            held.store(adjustment, Ordering::Relaxed);
        }
        if let Some(pair) = self.pairs.get(slot) {
            pair.store(key, Ordering::Release);
        }
    }
}

/// The pair kerning of a face, in font units.
///
/// `GPOS` is read through the pair subtables
/// that the `kern` feature names for the default language of the first of
/// [`SCRIPTS`] that the font has, or of its first script. The `kern` table is
/// read only when `GPOS` names no pair subtable, as a font with both tables
/// keeps the same pairs in each. The kerning is read as the font holds it at
/// its default position: it does not change with the weight of a variable font.
#[derive(Clone, Copy)]
struct Kerning<'a> {
    /// The `kern` table.
    table: Option<ttf_parser::kern::Table<'a>>,
    /// The `GPOS` table.
    gpos: Option<LayoutTable<'a>>,
}

impl<'a> Kerning<'a> {
    /// Reads the kerning of a face.
    fn new(face: &ttf_parser::Face<'a>) -> Self {
        let tables = face.tables();
        Self { table: tables.kern, gpos: tables.gpos }
    }

    /// How far the pen moves after `left` before `right` is drawn, beyond
    /// the advance of `left`. A positive value moves the glyphs apart.
    fn adjustment(&self, left: GlyphId, right: GlyphId) -> i32 {
        if let Some(gpos) = self.gpos && let Some(total) = gpos_adjustment(&gpos, left, right) {
            return total;
        }
        let mut total = 0i32;
        if let Some(table) = self.table {
            for subtable in table.subtables {
                // A vertical subtable is for text written downwards, and a
                // cross-stream value moves a glyph up or down.
                if subtable.horizontal && !subtable.has_cross_stream && let Some(value) = subtable.glyphs_kerning(left, right) {
                    total += i32::from(value);
                }
            }
        }
        total
    }
}

/// The pair adjustments that the `kern` feature of `GPOS` holds for a pair,
/// added together over its lookups. The result is None when the feature
/// names no pair subtable, so that the `kern` table is read instead.
fn gpos_adjustment(gpos: &LayoutTable<'_>, left: GlyphId, right: GlyphId) -> Option<i32> {
    let script = SCRIPTS.iter().find_map(|tag| gpos.scripts.find(*tag)).or_else(|| gpos.scripts.get(0))?;
    let langsys = script.default_language.or_else(|| script.languages.get(0))?;
    let mut total = 0i32;
    let mut found = false;
    for feature_index in langsys.feature_indices {
        let Some(feature) = gpos.features.get(feature_index) else { continue };
        if feature.tag != KERN {
            continue;
        }
        for lookup_index in feature.lookup_indices {
            let Some(lookup) = gpos.lookups.get(lookup_index) else { continue };
            for at in 0..lookup.subtables.len() {
                let Some(PositioningSubtable::Pair(pair)) = lookup.subtables.get::<PositioningSubtable>(at) else {
                    continue;
                };
                found = true;
                // The advance of the first glyph is the one that moves the
                // second glyph.
                if let Some((first, _)) = pair_adjustment(&pair, left, right) {
                    total += i32::from(first.x_advance);
                    // An explicit pair can override a later class in the
                    // same lookup, even when its adjustment is zero.
                    break;
                }
            }
        }
    }
    found.then_some(total)
}

/// The value records that a pair adjustment subtable holds for two glyphs.
fn pair_adjustment<'a>(
    pair: &PairAdjustment<'a>,
    left: GlyphId,
    right: GlyphId,
) -> Option<(ValueRecord<'a>, ValueRecord<'a>)> {
    match pair {
        PairAdjustment::Format1 { coverage, sets } => sets.get(coverage.get(left)?).and_then(|set| set.get(right)),
        PairAdjustment::Format2 { coverage, classes, matrix } => {
            if !coverage.contains(left) {
                return None;
            }
            matrix.get((classes.0.get(left), classes.1.get(right)))
        }
    }
}

/// One face of a font file, read for its metrics.
///
/// A variable font is set to `weight`. A font that is not variable keeps its
/// own weight, whatever `weight` says.
///
/// All sizes are in ems: multiply by the font size in device pixels.
pub struct Face<'a> {
    #[cfg(feature = "shaping")]
    font: shaping::Font<'a>,
    face: ttf_parser::Face<'a>,
    per_unit: f32,
    ascent: f32,
    descent: f32,
    line_gap: f32,
    kerning: Kerning<'a>,
    /// The pair adjustments read so far, so that a text measured again does
    /// not read the tables again.
    remembered: Remembered,
}

impl<'a> Face<'a> {
    /// Reads face number `index` of a font file.
    pub fn new(data: &'a [u8], index: u32, weight: u16) -> Result<Self, FontError> {
        let mut face = ttf_parser::Face::parse(data, index).map_err(|_| FontError::BadFont)?;
        if face.is_variable() {
            let _ = face.set_variation(WEIGHT, f32::from(weight));
        }
        let per_unit = 1.0 / f32::from(face.units_per_em().max(1));
        let ascent = f32::from(face.ascender()) * per_unit;
        let descent = f32::from(face.descender()) * per_unit;
        let line_gap = f32::from(face.line_gap()) * per_unit;
        let kerning = Kerning::new(&face);
        Ok(Self {
            #[cfg(feature = "shaping")]
            font: shaping::Font::new(data, index, weight)?,
            face,
            per_unit,
            ascent,
            descent,
            line_gap,
            kerning,
            remembered: Remembered::new(),
        })
    }

    /// The glyph for a character. Glyph 0 means the font has none.
    pub fn glyph(&self, ch: char) -> u16 {
        self.face.glyph_index(ch).map(|glyph| glyph.0).unwrap_or(0)
    }

    /// How far the pen moves after a glyph, in ems.
    pub fn advance(&self, glyph: u16) -> f32 {
        self.face.glyph_hor_advance(GlyphId(glyph)).map_or(0.0, |advance| f32::from(advance) * self.per_unit)
    }

    /// How far a glyph moves from where the advance of the glyph before it
    /// ends, in ems. A positive value moves the glyphs apart and a negative
    /// one brings them closer, as the kerning of `To` does.
    pub fn kerning(&self, left: u16, right: u16) -> f32 {
        let key = u32::from(left) << 16 | u32::from(right);
        let adjustment = match self.remembered.get(key) {
            Some(adjustment) => adjustment,
            None => {
                let adjustment = self.kerning.adjustment(GlyphId(left), GlyphId(right));
                self.remembered.keep(key, adjustment);
                adjustment
            }
        };
        adjustment as f32 * self.per_unit
    }

    /// How far a glyph's ink starts from the pen, in ems.
    pub fn bearing(&self, glyph: u16) -> f32 {
        self.face
            .glyph_hor_side_bearing(GlyphId(glyph))
            .map_or(0.0, |bearing| f32::from(bearing) * self.per_unit)
    }

    /// The distance from the baseline to the top of a line, in ems.
    pub fn ascent(&self) -> f32 {
        self.ascent
    }

    /// The distance from the baseline to the bottom of a line, in ems. It is
    /// negative.
    pub fn descent(&self) -> f32 {
        self.descent
    }

    /// The height the font gives a line, in ems.
    pub fn line_height(&self) -> f32 {
        self.ascent - self.descent + self.line_gap
    }

    /// Device pixels in one font unit at a size of `px` pixels per em.
    pub(crate) fn scale(&self, px: f32) -> f32 {
        self.per_unit * px
    }

    /// Reads a glyph's outline through a builder.
    pub(crate) fn outline_glyph(&self, glyph: u16, builder: &mut impl ttf_parser::OutlineBuilder) {
        let _ = self.face.outline_glyph(GlyphId(glyph), builder);
    }

    /// True when the face is drawn with thick strokes, such as a bold face.
    pub fn is_bold(&self) -> bool {
        self.face.is_bold()
    }

    /// True when the face slants, such as an italic or oblique face.
    pub fn is_italic(&self) -> bool {
        !matches!(self.face.style(), ttf_parser::Style::Normal)
    }

    /// A bitmap-only or SVG face need not have even one ordinary outline.
    #[cfg(feature = "atlas")]
    pub fn has_colour(&self) -> bool {
        let t = self.face.tables();
        t.colr.is_some() || t.svg.is_some() || t.cbdt.is_some() || t.sbix.is_some()
    }

    /// True when the font's outlines can be read: a font has outlines that
    /// this crate does not read, and then every glyph would be empty.
    pub fn has_outlines(&self) -> bool {
        let letter = self.glyph('R');
        if letter != 0 {
            return self.face.glyph_bounding_box(GlyphId(letter)).is_some();
        }
        // A symbol font can lack both Latin letters and a visible glyph zero.
        (1..self.face.number_of_glyphs()).any(|id| self.face.glyph_bounding_box(GlyphId(id)).is_some())
    }

    /// True when the font changed with `weight`, as a variable font does.
    pub fn is_variable(&self) -> bool {
        self.face.is_variable()
    }
}

/// One glyph on a line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The glyph in the font.
    pub glyph: u16,
    /// Zero for the text's own font, otherwise the one-based fallback number.
    pub fallback: u16,
    /// Where the glyph's pen starts, in device pixels from the left of the text.
    pub x: f32,
    /// The baseline of the glyph's line, in device pixels from the top of the text.
    pub baseline: f32,
}

/// A grapheme in visual order, including spaces. Coordinates are relative to
/// the paragraph. A ligature shares its glyphs between several cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub start: usize,
    pub end: usize,
    pub glyph_end: usize,
    pub span: usize,
    pub level: u8,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

/// Text that has been laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextLayout<'a> {
    /// The width of the widest line, in device pixels.
    pub width: f32,
    /// The width of the widest run the text cannot break inside: its longest
    /// word, or the longest piece of a word between two of its marks. A line
    /// is narrower than this only when the run itself is longer than a line.
    pub min_width: f32,
    /// The height of the text, in device pixels.
    pub height: f32,
    /// The number of lines.
    pub lines: u32,
    /// The glyphs in visual order, offsets included in x and baseline.
    pub glyphs: &'a [Placed],
    #[cfg(not(target_os = "none"))]
    pub cells: &'a [Cell],
}

impl<'a> TextLayout<'a> {
    pub fn cells(&self) -> &[Cell] {
        #[cfg(not(target_os = "none"))]
        { self.cells }
        #[cfg(target_os = "none")]
        { &[] }
    }

    pub fn copy_into<'b>(&self, scratch: &mut Scratch<'b>) -> Result<TextLayout<'b>, Full> {
        Ok(TextLayout {
            glyphs: scratch.put_slice(self.glyphs)?,
            #[cfg(not(target_os = "none"))]
            cells: scratch.put_slice(self.cells)?,
            ..*self
        })
    }

    /// The leading edge wins at a wrap, the trailing edge at paragraph end.
    pub fn caret_at(&self, byte: usize) -> Option<(f32, f32, f32)> {
        let cells = self.cells();
        let current = cells.iter().find(|c| c.start <= byte && byte < c.end);
        let cell = current.or_else(|| cells.iter().max_by_key(|c| c.end))?;
        let left = current.is_some() == (cell.level % 2 == 0);
        Some((if left { cell.left } else { cell.right }, cell.top, cell.bottom))
    }

    /// Where the pen stands before the character that starts at byte `at` of
    /// `text`, in device pixels from the left of its line.
    ///
    /// For simple text with one glyph per non-space character only. For
    /// shaped fields use the UTF-8 stops from `shaping`. A glyph starts where the
    /// pen stands after the characters before it, with the kerning of the pair
    /// before it applied. The answer is `None` where there is no such glyph:
    /// before a space, a tab or a newline, and at the end of the text. `at`
    /// must be the first byte of a character.
    pub fn pen_before(&self, text: &str, at: usize) -> Option<f32> {
        #[cfg(feature = "shaping")]
        if !text.is_ascii() || self.glyphs.len() != text.bytes().filter(|c| !matches!(c, b' ' | b'\t' | b'\n')).count() {
            return None;
        }
        let mut glyphs = self.glyphs.iter();
        let mut rest = at;
        for ch in text.chars() {
            if rest == 0 {
                return match ch {
                    ' ' | '\t' | '\n' => None,
                    _ => glyphs.next().map(|glyph| glyph.x),
                };
            }
            rest = rest.saturating_sub(ch.len_utf8());
            if !matches!(ch, ' ' | '\t' | '\n') {
                glyphs.next()?;
            }
        }
        None
    }
}

/// A line that is wider than its room by less than this many device pixels
/// fits. The layout engine often gives a text the width it measured for it a
/// moment before, and that width comes back a rounding step smaller than the
/// text: the last letter must not move to a new line for that.
const FITS: f32 = 0.01;

/// One character after shaping.
#[derive(Clone, Copy, Debug, Default)]
struct Shaped {
    glyph: u16,
    fallback: u16,
    advance: f32,
    x: f32,
    line: u32,
    space: bool,
    /// A line may end after this character when a word is too long for a line.
    soft: bool,
    /// A line always ends after this character.
    newline: bool,
}

/// Lays out `text` in a font of `px` device pixels per em.
///
/// A line is at most `max_width` device pixels wide, give or take a rounding
/// step. [`f32::INFINITY`] lets every line grow. The height of a line is the
/// height the font gives it. A word is broken only when it is longer than a
/// line; [`TextLayout::min_width`] is the widest run that is kept whole.
pub fn layout<'a>(
    face: &Face<'_>,
    text: &str,
    px: f32,
    max_width: f32,
    scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    layout_with_fallbacks(face, &[], text, px, max_width, scratch)
}

/// Like [`layout`], using the first fallback that maps a missing character.
/// The main face still supplies the baseline and line height.
pub fn layout_with_fallbacks<'a>(
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    text: &str,
    px: f32,
    max_width: f32,
    scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    layout_lines(face, fallbacks, text, px, max_width, None, 0, scratch)
}

/// Measures a node with the resolved line height and visible line limit.
pub fn layout_styled<'a>(
    face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, style: &Style,
    max_width: f32, scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    layout_lines(face, fallbacks, text, style.font_size, max_width, style.line_height, style.line_clamp, scratch)
}

#[cfg(feature = "shaping")]
use shaping::layout_lines;
#[cfg(not(feature = "shaping"))]
use plain_lines as layout_lines;

fn plain_lines<'a>(
    face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, px: f32, max_width: f32,
    height: Option<f32>, clamp: u32, scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    // A space moves the pen by the width of the space glyph, as every other
    // character does.
    let space_glyph = face.glyph(' ');
    let mut shaped = ScratchVec::<Shaped>::with_capacity(scratch, text.len())?;
    for ch in text.chars() {
        let newline = ch == '\n';
        let tab = ch == '\t';
        let space = ch == ' ' || tab;
        let control = ch.is_control() && !newline && !space;
        let mut glyph = if newline || control { 0 } else if space { space_glyph } else { face.glyph(ch) };
        let mut source = face;
        let mut fallback = 0;
        if glyph == 0 && !ch.is_whitespace() && !control {
            for (slot, candidate) in (1..=u16::MAX).zip(fallbacks) {
                glyph = candidate.glyph(ch);
                if glyph != 0 {
                    source = candidate;
                    fallback = slot;
                    break;
                }
            }
        }
        let advance = if newline || control {
            0.0
        } else if tab {
            face.advance(space_glyph) * 4.0 * px
        } else {
            source.advance(glyph) * px
        };
        // A pair adjustment names two glyphs in the same face.
        if let Some(before) = shaped.as_mut_slice().last_mut()
            && before.fallback == fallback && before.glyph != 0 && glyph != 0
        {
            let kerning = source.kerning(before.glyph, glyph) * px;
            before.advance += kerning;
        }
        // A quote, a comma, a colon, a hyphen or a slash ends a piece of a long
        // word, so a line may break there.
        let soft = matches!(ch, '"' | ',' | ':' | '-' | '/');
        shaped.push(scratch, Shaped { glyph, fallback, advance, space, soft, newline, ..Shaped::default() })?;
    }

    let Broken { widest, min_width, line, visible, suffix } = break_lines(face, fallbacks, px, max_width, clamp, &mut shaped, false);
    let natural = face.line_height() * px;
    let line_height = height.unwrap_or(natural);
    let ascent = face.ascent() * px + (line_height - natural) * 0.5;
    let mut glyphs = ScratchVec::<Placed>::with_capacity(scratch, visible + suffix.map_or(0, |s| s.1))?;
    for item in shaped.as_slice().iter().take(visible) {
        if item.space || item.newline { continue; }
        glyphs.push(scratch, Placed { glyph: item.glyph, fallback: item.fallback, x: item.x, baseline: item.line as f32 * line_height + ascent })?;
    }
    if let Some((glyph, count, end, step)) = suffix {
        let baseline = line as f32 * line_height + ascent;
        for i in 0..count {
            glyphs.push(scratch, Placed { glyph, fallback: 0, x: end + i as f32 * step, baseline })?;
        }
    }
    Ok(TextLayout { width: widest, min_width, height: (line + 1) as f32 * line_height, lines: line + 1, glyphs: glyphs.into_slice(),
        #[cfg(not(target_os = "none"))]
        cells: &[],
    })
}

struct Broken {
    widest: f32,
    min_width: f32,
    line: u32,
    visible: usize,
    suffix: Option<(u16, usize, f32, f32)>,
}

fn break_lines(face: &Face<'_>, fallbacks: &[Face<'_>], px: f32, max_width: f32, clamp: u32,
               shaped: &mut ScratchVec<'_, Shaped>, clusters: bool) -> Broken {

    // The widest run the text cannot break inside, measured before any line
    // is broken: a word, or a piece of a word between two of its marks.
    let mut min_width = 0.0f32;
    let mut piece = 0.0f32;
    for item in shaped.as_slice() {
        if item.newline || item.space {
            min_width = min_width.max(piece);
            piece = 0.0;
            continue;
        }
        piece += item.advance;
        if item.soft {
            min_width = min_width.max(piece);
            piece = 0.0;
        }
    }
    let min_width = min_width.max(piece);

    let mut line = 0u32;
    let mut line_start = 0usize;
    let mut word_start = 0usize;
    let mut pen = 0.0f32;
    // The width of the current line up to its last character that is not a space.
    let mut ink = 0.0f32;
    // The ink of the line when its last space was laid out. A line keeps this
    // width when the word after the space moves to the next line.
    let mut ink_before_space = 0.0f32;
    let mut after_space = 0.0f32;
    // Where a long word may be cut: after its last mark, and the pen there.
    let mut cut: Option<(usize, f32)> = None;
    let mut widest = 0.0f32;
    for index in 0..shaped.len() {
        let item = shaped.as_slice()[index];
        if item.newline {
            shaped.as_mut_slice()[index].line = line;
            widest = widest.max(ink);
            ink = 0.0;
            line += 1;
            pen = 0.0;
            line_start = index + 1;
            word_start = index + 1;
            cut = None;
            continue;
        }
        // A line that exceeds its room by less than [`FITS`] still fits: the
        // room is often the text's own width come back through the layout
        // engine, a rounding step smaller.
        if pen + item.advance > max_width + FITS && index > line_start {
            if word_start > line_start {
                // The word moves to the next line whole, and the space before
                // it stays behind on the line above.
                for moved in shaped.as_mut_slice()[word_start..index].iter_mut() {
                    moved.line += 1;
                    moved.x -= after_space;
                }
                widest = widest.max(ink_before_space);
                line += 1;
                pen -= after_space;
                ink = pen;
                line_start = word_start;
                cut = None;
            } else if let Some((at, width)) = cut.filter(|(at, _)| *at > line_start && *at < index) {
                // The word is longer than a line, so it breaks after its last
                // mark, which keeps a quoted identifier whole where that fits.
                for moved in shaped.as_mut_slice()[at..index].iter_mut() {
                    moved.line += 1;
                    moved.x -= width;
                }
                widest = widest.max(width);
                line += 1;
                pen -= width;
                ink = pen;
                line_start = at;
                word_start = at;
                cut = None;
            } else {
                // The word is longer than a line, so it breaks here.
                widest = widest.max(ink);
                line += 1;
                pen = 0.0;
                ink = 0.0;
                line_start = index;
                word_start = index;
                cut = None;
            }
        }
        let item = &mut shaped.as_mut_slice()[index];
        item.x = pen;
        item.line = line;
        pen += item.advance;
        if item.space {
            word_start = index + 1;
            ink_before_space = ink;
            after_space = pen;
            cut = None;
        } else {
            ink = pen;
            if item.soft {
                cut = Some((index + 1, pen));
            }
        }
    }
    widest = widest.max(ink);

    let mut visible = shaped.len();
    let mut suffix = None;
    if clamp > 0 && (line >= clamp || (line + 1 == clamp && ink > max_width + FITS)) {
        line = clamp - 1;
        visible = shaped.as_slice().partition_point(|item| item.line < line);
        let (before, last) = shaped.as_mut_slice().split_at_mut(visible);
        widest = before.iter().filter(|item| !item.space && !item.newline)
            .map(|item| item.x + item.advance).fold(0.0, f32::max);
        let ellipsis = face.glyph('…');
        let (mark, count) = if ellipsis == 0 { (face.glyph('.'), 3) } else { (ellipsis, 1) };
        let advance = face.advance(mark) * px;
        let step = if count == 1 { advance } else { advance + face.kerning(mark, mark) * px };
        let width = advance + (count - 1) as f32 * step;
        let mut end = 0.0;
        // Fill the last line up to the marker, even if wrapping moved the
        // next word whole. Replace the last kept glyph's old pair adjustment.
        let mut x = 0.0;
        for (i, item) in last.iter_mut().enumerate() {
            if item.newline || x + width > max_width + FITS { break; }
            item.line = line;
            item.x = x;
            if !item.space {
                let advance = if clusters {
                    item.advance
                } else if item.fallback == 0 {
                    (face.advance(item.glyph) + face.kerning(item.glyph, mark)) * px
                } else {
                    fallbacks[usize::from(item.fallback - 1)].advance(item.glyph) * px
                };
                let next = x + advance;
                if next + width > max_width + FITS { break; }
                visible = before.len() + i + 1;
                end = next;
            }
            x += item.advance;
        }
        if width <= max_width + FITS {
            suffix = Some((mark, count, end, step));
            widest = widest.max(end + width);
        }
    }
    Broken { widest, min_width, line, visible, suffix }
}

/// Something that measures text for the layout engine.
pub trait TextMeasurer {
    fn measure_inline<'a>(&mut self, node: &inuit_core::Node<'_>, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        self.measure_styled(node.text, &node.style, room, scratch)
    }

    /// A shaped input may have several characters per glyph, or vice versa.
    fn input_pen(&self, _node: u32, _byte: usize) -> Option<f32> { None }

    /// Measures a node. Plain text probes still use `measure`.
    fn measure_styled<'a>(&mut self, text: &str, style: &Style, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        self.measure(text, style.font_size, style.font_weight, style.family, room, scratch)
    }

    /// Lays out text of `px` device pixels per em in the weight `weight` and
    /// the family `family`.
    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        weight: u16,
        family: Family,
        max_width: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full>;

    /// The size of a picture in pixels, when the measurer knows it.
    fn image_size(&mut self, _name: &str) -> Option<(f32, f32)> {
        None
    }
}

/// The guest's simple, single-face measurer, also used to replay guest layouts on a host.
pub struct SingleFace<'a, 'f>(pub &'f Face<'a>);

impl TextMeasurer for SingleFace<'_, '_> {
    fn measure_styled<'a>(&mut self, text: &str, style: &Style, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        plain_lines(self.0, &[], text, style.font_size, room, style.line_height, style.line_clamp, scratch)
    }

    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        _weight: u16,
        _family: Family,
        max_width: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        plain_lines(self.0, &[], text, px, max_width, None, 0, scratch)
    }
}

pub mod raster;

#[cfg(feature = "atlas")]
pub mod atlas;

#[cfg(feature = "atlas")]
pub use atlas::{Atlas, AtlasPage};

/// A glyph's mask and where it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphMask {
    /// The page of the atlas that holds the mask. `NO_PAGE` means the glyph
    /// has no ink and draws nothing.
    pub page: u32,
    /// The top left of the mask in its page, in pixels.
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// The mask's left edge, in device pixels from the glyph's pen.
    pub left: i32,
    /// The mask's top edge, in device pixels above the baseline.
    pub top: i32,
}

impl GlyphMask {
    /// The page of a glyph with no ink.
    pub const NO_PAGE: u32 = u32::MAX;

    /// A mask for a glyph with no ink.
    pub const EMPTY: Self = Self {
        page: Self::NO_PAGE,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
        left: 0,
        top: 0,
    };

    /// True when the glyph draws nothing.
    pub fn is_empty(&self) -> bool {
        self.page == Self::NO_PAGE
    }
}

/// Something that gives the mask of a glyph.
pub trait MaskSource<'a> {
    /// The mask of a glyph in a font of `px` device pixels per em, a weight
    /// and a family. Masks are kept in the arena for as long as it lives.
    fn mask(&mut self, glyph: u16, px: f32, weight: u16, family: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full>;

    /// Single-font sources cannot interpret another font's glyph numbers.
    fn placed_mask(&mut self, placed: &Placed, px: f32, weight: u16, family: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        if placed.fallback != 0 {
            return Ok(GlyphMask::EMPTY);
        }
        self.mask(placed.glyph, px, weight, family, scratch)
    }
}

#[derive(Clone, Copy)]
/// One page of glyph masks.
pub struct MaskPage<'a> {
    pub width: u32,
    pub height: u32,
    /// One byte of coverage for each pixel, a row at a time.
    pub pixels: &'a [u8],
}

#[derive(Clone, Copy)]
/// One page of a picture: red, green, blue and alpha for each pixel.
pub struct RgbaPage<'a> {
    pub width: u32,
    pub height: u32,
    pub pixels: &'a [u8],
}

/// Reads a pixel of a page of a picture. Pixels outside the page are clear.
pub fn rgba(page: &RgbaPage<'_>, x: i32, y: i32) -> [u8; 4] {
    if x < 0 || y < 0 || x >= page.width as i32 || y >= page.height as i32 {
        return [0; 4];
    }
    let at = (y as usize * page.width as usize + x as usize) * 4;
    match page.pixels.get(at..at + 4) {
        Some(pixel) => [pixel[0], pixel[1], pixel[2], pixel[3]],
        None => [0; 4],
    }
}

/// Reads a pixel of a page. Pixels outside the page are clear.
pub fn sample(page: &MaskPage<'_>, x: i32, y: i32) -> u8 {
    if x < 0 || y < 0 || x >= page.width as i32 || y >= page.height as i32 {
        return 0;
    }
    let at = y as usize * page.width as usize + x as usize;
    match page.pixels.get(at) {
        Some(value) => *value,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inuit_core::scratch::Scratch;

    const FONT: &[u8] = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");

    fn font() -> Face<'static> {
        Face::new(FONT, 0, 400).unwrap()
    }

    #[test]
    fn a_font_without_an_ellipsis_reserves_three_dots() {
        let original = font();
        let dot = original.glyph('.');
        let mut bytes = FONT.to_vec();
        let cmap = original.face.raw_face().table_records.into_iter()
            .find(|r| r.tag == ttf_parser::Tag::from_bytes(b"cmap")).unwrap();
        // A format 6 Unicode map with only the period from the original face.
        let table = &mut bytes[cmap.offset as usize..];
        for (out, value) in table.chunks_exact_mut(2).zip([0, 1, 3, 1, 0, 12, 6, 12, 0, 46, 1, dot]) {
            out.copy_from_slice(&value.to_be_bytes());
        }
        let face = Face::new(&bytes, 0, 400).unwrap();
        assert_eq!((face.glyph('…'), face.glyph('.')), (0, dot));
        let mut buffer = [0; 4096];
        let mut scratch = Scratch::new(&mut buffer);
        let dots = layout(&face, "...", 16., f32::INFINITY, &mut scratch).unwrap();
        let style = Style { line_clamp: 1, font_size: 16., ..Style::plain_text(1.) };
        let cut = layout_styled(&face, &[], "\n.", &style, dots.width, &mut scratch).unwrap();
        assert_eq!(cut.lines, 1);
        assert_eq!(cut.glyphs, dots.glyphs);
        assert!((cut.width - dots.width).abs() < 0.01);
    }

    #[test]
    fn metrics_come_from_the_font() {
        let face = font();
        assert!(face.glyph('A') > 0 && face.glyph('\u{1}') == 0);
        let advance = face.advance(face.glyph('A'));
        assert!((advance - 0.728).abs() < 0.001, "{advance}");
        assert!((face.ascent() - 0.970).abs() < 0.001);
        assert!((face.descent() + 0.250).abs() < 0.001);
        assert!((face.line_height() - 1.220).abs() < 0.001);
    }

    #[test]
    fn text_keeps_to_its_width_and_breaks_inside_a_long_word() {
        let face = font();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        let one = layout(&face, "aaa bbb", 20.0, f32::INFINITY, &mut scratch).unwrap();
        assert_eq!((one.lines, one.glyphs.len()), (1, 6));
        let two = layout(&face, "aaa bbb", 20.0, one.width - 1.0, &mut scratch).unwrap();
        assert_eq!(two.lines, 2);
        assert!(two.glyphs.iter().take(3).all(|g| g.baseline < 20.0));
        assert!(two.glyphs.iter().skip(3).all(|g| g.baseline > 20.0));
        let long = layout(&face, "aaaaaaaaaaaaaaaaaaaa", 20.0, 60.0, &mut scratch).unwrap();
        assert!(long.width <= 60.0 + 14.0, "{}", long.width);
        assert_eq!(long.lines, 4);
    }

    #[test]
    fn a_word_that_moves_to_the_next_line_leaves_the_width_of_the_line_it_left() {
        let face = font();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        // Two words with two spaces between them. The last one is wider than
        // the room left on the first line, so it moves to the second.
        let whole = layout(&face, "aaaa  bb", 20.0, f32::INFINITY, &mut scratch).unwrap();
        let wrapped = layout(&face, "aaaa  bb", 20.0, whole.width - 1.0, &mut scratch).unwrap();
        let first = layout(&face, "aaaa", 20.0, f32::INFINITY, &mut scratch).unwrap();
        assert_eq!(wrapped.lines, 2);
        assert!((wrapped.width - first.width).abs() < 0.001, "{}", wrapped.width);
    }

    #[test]
    fn a_space_moves_the_pen_by_the_width_of_the_space_glyph() {
        let face = font();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        // In Instrument Sans a space is 200 units of a thousand.
        let space = layout(&face, "n n", 100.0, f32::INFINITY, &mut scratch).unwrap().width
            - 2.0 * layout(&face, "n", 100.0, f32::INFINITY, &mut scratch).unwrap().width;
        assert!((space - 20.0).abs() < 0.01, "a space moves {space}");
    }

    #[test]
    fn a_long_word_breaks_after_its_marks() {
        let face = font();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        // The line is 700 wide. The text is broken after its second quote, so
        // the identifier, with the quote that closes it, starts a line of its own.
        let laid = layout(&face, "\"id\":\"abcdefghij\"", 100.0, 700.0, &mut scratch).unwrap();
        let second: Vec<f32> = laid.glyphs.iter().filter(|g| g.baseline > 100.0).map(|g| g.x).collect();
        assert_eq!(laid.lines, 2, "{:?}", laid.glyphs);
        assert_eq!(second.first(), Some(&0.0));
        assert_eq!(second.len(), 11, "{second:?}");
    }

    #[test]
    fn a_glyph_has_ink_inside_its_box_and_none_outside() {
        let face = font();
        let mut buffer = [0u8; 16 * 1024];
        let mut scratch = Scratch::new(&mut buffer);
        let outline = raster::outline(&face, face.glyph('A'), 40.0, &mut scratch).unwrap();
        let mask = raster::rasterize(&outline, &mut scratch).unwrap();
        assert!(mask.width > 20 && mask.height > 25, "{} by {}", mask.width, mask.height);
        let ink: u32 = mask.pixels.iter().map(|p| u32::from(*p)).sum();
        assert!(ink > 45_000 && ink < 80_000, "ink {ink}");
        // The top-left pixel of an A is outside the glyph.
        assert_eq!(mask.pixels[0], 0);
    }

    #[test]
    fn an_outline_reports_the_room_its_segments_needed() {
        let face = font();
        for held in [0, 4096] {
            // The outline starts with room for 32 segments, which does not
            // hold an O. Its 33rd segment needs a block of 64, after whatever
            // the arena held before the outline.
            let mut buffer = [0u8; 4096 + 512 + 600];
            let mut scratch = Scratch::new(&mut buffer[..held + 512 + 600]);
            scratch.alloc(held, 1).unwrap();
            let error = raster::outline(&face, face.glyph('O'), 40.0, &mut scratch).unwrap_err();
            assert_eq!(error.needed, held + (32 + 64) * core::mem::size_of::<raster::Segment>(), "{held} bytes were held before the outline");
        }
    }

    #[test]
    #[cfg(feature = "atlas")]
    fn an_atlas_keeps_each_mask_once() {
        let face = font();
        let mut buffer = [0u8; 16 * 1024];
        let mut scratch = Scratch::new(&mut buffer);
        let mut atlas = atlas::Atlas::new(FONT, 0, 128);
        let first = atlas.mask(face.glyph('A'), 20.0, 400, Family::Sans, &mut scratch).unwrap();
        let again = atlas.mask(face.glyph('A'), 20.0, 400, Family::Sans, &mut scratch).unwrap();
        assert_eq!(first, again);
    }

    #[test]
    fn a_remembered_pair_keeps_its_place_until_its_set_is_full() {
        let remembered = Remembered::new();
        // Five pairs whose numbers fall in one set, and one in another set.
        let set = Remembered::set(1);
        let keys: Vec<u32> = (1u32..).filter(|key| Remembered::set(*key) == set).take(WAYS + 1).collect();
        let elsewhere = (1u32..).find(|key| Remembered::set(*key) != set).unwrap();
        for (at, key) in keys.iter().enumerate() {
            remembered.keep(*key, at as i32);
        }
        remembered.keep(elsewhere, 99);
        // The set holds four pairs. The fifth took the place of the first.
        assert_eq!(remembered.get(keys[0]), None);
        for (at, key) in keys[1..].iter().enumerate() {
            assert_eq!(remembered.get(*key), Some(at as i32 + 1));
        }
        // A pair in another set is left alone, and a pair never kept is not found.
        assert_eq!(remembered.get(elsewhere), Some(99));
        let absent = (1u32..).find(|key| !keys.contains(key) && *key != elsewhere).unwrap();
        assert_eq!(remembered.get(absent), None);
    }

    #[test]
    fn a_face_can_be_read_from_several_threads() {
        // A host may keep a face and lend it to another thread, as it could
        // before a face remembered the pairs it had read.
        fn shared<T: Sync>() {}
        shared::<Face<'_>>();
        fn moved<T: Send>() {}
        moved::<Face<'_>>();
    }

    #[test]
    fn the_pen_before_a_glyph_is_where_that_glyph_starts() {
        let face = font();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        let (a, v) = (layout(&face, "A", 100.0, f32::INFINITY, &mut scratch).unwrap().width, layout(&face, "AV", 100.0, f32::INFINITY, &mut scratch).unwrap());
        // V is kerned towards A, so its glyph does not start one A after the left.
        assert!(v.glyphs[1].x < a - 1.0, "V starts at {}, A alone is {a}", v.glyphs[1].x);
        assert_eq!(v.pen_before("AV", 1), Some(v.glyphs[1].x));
        assert_eq!(v.pen_before("AV", 0), Some(0.0));
        assert_eq!(v.pen_before("AV", 2), None, "the end of the text has no glyph");
        let spaced = layout(&face, "A V", 100.0, f32::INFINITY, &mut scratch).unwrap();
        assert_eq!(spaced.pen_before("A V", 1), None, "a space has no glyph");
        assert_eq!(spaced.pen_before("A V", 2), Some(spaced.glyphs[1].x), "the glyph after the space");
    }

    #[test]
    fn a_text_measured_again_at_its_own_width_keeps_its_line() {
        let face = font();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        // The layout engine sizes a text to its width and measures it again at
        // that width. With padding around the text, the room comes back a
        // rounding step smaller than the text, and the last letter must not
        // move to a new line for that.
        let whole = layout(&face, "Open the box", 20.0, f32::INFINITY, &mut scratch).unwrap();
        let a_step_smaller = f32::from_bits(whole.width.to_bits() - 1);
        let again = layout(&face, "Open the box", 20.0, a_step_smaller, &mut scratch).unwrap();
        assert_eq!(again.lines, 1, "{}", again.width);
        // A line that is really too narrow still breaks, at its last space.
        let narrow = layout(&face, "Open the box", 20.0, whole.width - 2.0, &mut scratch).unwrap();
        assert_eq!(narrow.lines, 2);
    }

    #[test]
    fn the_widest_word_is_named_and_a_word_breaks_only_when_longer_than_a_line() {
        let face = font();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        let text = layout(&face, "aaa bbbbb", 20.0, f32::INFINITY, &mut scratch).unwrap();
        let word = layout(&face, "bbbbb", 20.0, f32::INFINITY, &mut scratch).unwrap();
        assert!((text.min_width - word.width).abs() < 0.001, "{}", text.min_width);
        // A word that fits in a line is kept whole, however little room is
        // left for it beside the word before: it moves to the next line.
        let moved = layout(&face, "aaa bbbbb", 20.0, text.min_width + 1.0, &mut scratch).unwrap();
        assert_eq!(moved.lines, 2);
        assert!((moved.width - text.min_width).abs() < 0.001, "{}", moved.width);
        // A word longer than a line is broken, and is the one run not kept.
        let broken = layout(&face, "aaaaaaaaaaaaaaaaaaaa", 20.0, 60.0, &mut scratch).unwrap();
        assert!(broken.lines > 1 && broken.min_width > 60.0, "{} {}", broken.lines, broken.min_width);
    }
}

/// Glyph masks kept in the caller's arena, one page for each mask.
///
/// An [`Atlas`] needs `alloc`. This source needs none, so a guest with no
/// allocator uses it. A glyph is drawn once for each size it is asked for. The
/// masks are found by a linear search, which suits a screen's few hundred
/// glyphs. The face is one face: a font that is not variable gives every weight
/// the same glyphs.
pub struct ScratchMasks<'a, 'f> {
    face: &'f Face<'f>,
    pages: ScratchVec<'a, MaskPage<'a>>,
    keys: ScratchVec<'a, ((u16, u16), GlyphMask)>,
}

impl<'a, 'f> ScratchMasks<'a, 'f> {
    /// An empty source for one face. Its lists live in the arena.
    pub fn new(face: &'f Face<'f>, scratch: &mut Scratch<'a>) -> Result<Self, Full> {
        Ok(Self { face, pages: ScratchVec::new(scratch)?, keys: ScratchVec::new(scratch)? })
    }

    /// The pages drawn so far. Each mask has a page of its own.
    pub fn pages(&self) -> &[MaskPage<'_>] {
        self.pages.as_slice()
    }
}

impl<'a, 'f> MaskSource<'a> for ScratchMasks<'a, 'f> {
    fn mask(&mut self, glyph: u16, px: f32, _weight: u16, _family: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        // The size is kept to a sixteenth of a pixel, so a glyph drawn twice
        // gives one mask.
        let key = (glyph, (px * 16.0 + 0.5) as u16);
        if let Some((_, held)) = self.keys.as_slice().iter().find(|(held, _)| *held == key) {
            return Ok(*held);
        }
        let outline = raster::outline(self.face, glyph, px, scratch)?;
        if outline.width == 0 || outline.height == 0 {
            return Ok(GlyphMask::EMPTY);
        }
        let mask = raster::rasterize(&outline, scratch)?;
        let page = self.pages.len() as u32;
        self.pages.push(scratch, MaskPage { width: mask.width, height: mask.height, pixels: mask.pixels })?;
        let packed = GlyphMask {
            page,
            x: 0,
            y: 0,
            width: mask.width,
            height: mask.height,
            left: mask.left,
            top: mask.top,
        };
        self.keys.push(scratch, (key, packed))?;
        Ok(packed)
    }
}
