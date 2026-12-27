//! Text for Inuit, without a standard library.
//!
//! With `shaping`, HarfRust shapes runs of one script, direction and face.
//! Without an allocator the guest maps characters, kerns pairs and anchors marks to bases and marks.
//! Both paths break lines in logical order. Line breaking
//! decides where each line ends: at a space when the next word does not fit,
//! and inside a word that is longer than a line.
//!
//! A glyph is drawn from a mask: one byte of coverage for each device pixel.
//! [`rasterize`] makes masks from the font's outlines, on a host or in a
//! guest, so the same font gives the same masks everywhere. An [`Atlas`] can
//! keep them for a host that has `alloc`.
//!
//! A variable font uses the requested weight and design axes. A font with CFF
//! outlines and a font with TrueType outlines are drawn the same way.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]

#[cfg(feature = "shaping")]
extern crate alloc;

#[cfg(feature = "shaping")]
pub mod shaping;

mod levels;
#[doc(hidden)]
pub use levels::Levels;

/// The first paragraph's start edge. This does not reorder the guest's glyphs.
pub fn starts_right(text: &str) -> bool {
    #[cfg(feature = "shaping")]
    { unicode_bidi::get_base_direction(text) == unicode_bidi::Direction::Rtl }
    #[cfg(not(feature = "shaping"))]
    { plain_starts_right(text) }
}

#[cfg(any(not(feature = "shaping"), test))]
fn plain_starts_right(text: &str) -> bool {
    enum Class { Left, Right, Break, Isolate, Pop, Other }
    use Class::*;
    static CLASSES: &[(u32, Class)] = include!(concat!(env!("OUT_DIR"), "/direction.rs"));
    let mut depth = 0usize;
    for ch in text.chars() {
        if depth == 0 && ch.is_ascii_alphabetic() { return false; }
        let end = CLASSES.partition_point(|&(start, _)| start <= ch as u32);
        let Some((_, class)) = CLASSES.get(..end).and_then(|prefix| prefix.last()) else { continue };
        match class {
            Break => break,
            Isolate => depth += 1,
            Pop => depth = depth.saturating_sub(1),
            Left if depth == 0 => return false,
            Right if depth == 0 => return true,
            _ => (),
        }
    }
    false
}

#[cfg(target_has_atomic = "64")]
use core::sync::atomic::{AtomicU64, Ordering};
use inuit_core::scratch::{Full, Scratch, ScratchVec};
use inuit_core::tree::{Family, FontAxes, Inline, Style};
use inuit_inaug::{BreakAfter, Shaped};
use ttf_parser::gpos::{PairAdjustment, PositioningSubtable, ValueRecord};
use ttf_parser::opentype_layout::{LanguageSystem, LayoutTable};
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

/// The scripts whose positioning is read, in order of preference.
const SCRIPTS: [ttf_parser::Tag; 2] = [
    ttf_parser::Tag(u32::from_be_bytes(*b"latn")),
    ttf_parser::Tag(u32::from_be_bytes(*b"DFLT")),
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

/// A reader must see the same eviction for both the pair and its adjustment.
/// Targets without atomic 64-bit loads read the font directly.
struct Remembered {
    #[cfg(target_has_atomic = "64")]
    slots: [AtomicU64; REMEMBERED_PAIRS],
}

impl Remembered {
    /// Nothing remembered.
    const fn new() -> Self {
        Self {
            #[cfg(target_has_atomic = "64")]
            slots: [const { AtomicU64::new(0) }; REMEMBERED_PAIRS],
        }
    }

    /// The first slot of the set a pair belongs to. The top seven bits of the
    /// pair's number, multiplied by an odd constant, mix its two glyph numbers.
    #[cfg(any(test, target_has_atomic = "64"))]
    fn set(key: u32) -> usize {
        (key.wrapping_mul(0x9E37_79B9) as usize >> 25) * WAYS
    }

    #[cfg(target_has_atomic = "64")]
    fn get(&self, key: u32) -> Option<i32> {
        let set = Self::set(key);
        (0..WAYS).find_map(|way| {
            let entry = self.slots.get(set + way)?.load(Ordering::Relaxed);
            (entry as u32 == key).then_some((entry >> 32) as i32)
        })
    }

    /// Keeps the adjustment of a pair in its set, in an empty slot or else in
    /// the first of the set.
    #[cfg(target_has_atomic = "64")]
    fn keep(&self, key: u32, adjustment: i32) {
        let set = Self::set(key);
        let free = (0..WAYS).find(|way| self.slots.get(set + way).is_some_and(|slot| slot.load(Ordering::Relaxed) == 0)).unwrap_or(0);
        if let Some(slot) = self.slots.get(set + free) {
            slot.store((adjustment as u64) << 32 | u64::from(key), Ordering::Relaxed);
        }
    }

    #[cfg(not(target_has_atomic = "64"))]
    fn get(&self, _: u32) -> Option<i32> { None }

    #[cfg(not(target_has_atomic = "64"))]
    fn keep(&self, _: u32, _: i32) {}
}

/// The pair kerning of a face, in font units.
///
/// `GPOS` is read through the pair subtables
/// that the `kern` feature names for the default language of the first of
/// [`SCRIPTS`] that the font has, or of its first script. The `kern` table is
/// read only when `GPOS` names no pair subtable, as a font with both tables
/// keeps the same pairs in each. Variable pairs use this face's coordinates.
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
    fn adjustment(&self, face: &ttf_parser::Face<'_>, left: GlyphId, right: GlyphId) -> i32 {
        if let Some(gpos) = self.gpos && let Some(total) = gpos_adjustment(face, &gpos, left, right, false) {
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

#[derive(Clone, Copy)]
enum PositioningScript { Latin, Hebrew, Common }

fn positioning_language<'a>(gpos: &LayoutTable<'a>, script: PositioningScript) -> Option<LanguageSystem<'a>> {
    let preferred = match script {
        PositioningScript::Latin => None,
        PositioningScript::Hebrew => Some(ttf_parser::Tag::from_bytes(b"hebr")),
        PositioningScript::Common => Some(ttf_parser::Tag::from_bytes(b"DFLT")),
    };
    let script = preferred.into_iter().chain(SCRIPTS).find_map(|tag| gpos.scripts.find(tag))
        .or_else(|| gpos.scripts.get(0))?;
    script.default_language.or_else(|| script.languages.get(0))
}

/// The pair adjustments that the `kern` feature of `GPOS` holds for a pair,
/// added together over its lookups. The result is None when the feature
/// names no pair subtable, so that the `kern` table is read instead.
fn gpos_adjustment(face: &ttf_parser::Face<'_>, gpos: &LayoutTable<'_>, left: GlyphId, right: GlyphId, across_marks: bool) -> Option<i32> {
    let langsys = positioning_language(gpos, PositioningScript::Latin)?;
    let mut total = 0i32;
    let mut found = false;
    for feature_index in langsys.feature_indices {
        let Some(feature) = gpos.features.get(feature_index) else { continue };
        if feature.tag != KERN {
            continue;
        }
        for lookup_index in feature.lookup_indices {
            let Some(lookup) = gpos.lookups.get(lookup_index) else { continue };
            if across_marks && !lookup.flags.ignore_marks() { continue; }
            for at in 0..lookup.subtables.len() {
                let Some(PositioningSubtable::Pair(pair)) = lookup.subtables.get::<PositioningSubtable>(at) else {
                    continue;
                };
                found = true;
                // The advance of the first glyph is the one that moves the
                // second glyph.
                if let Some((first, _)) = pair_adjustment(&pair, left, right) {
                    total += i32::from(first.x_advance);
                    if face.has_non_default_variation_coordinates() && let Some(gdef) = face.tables().gdef
                        && let Some((outer, inner)) = (match pair {
                            PairAdjustment::Format1 { coverage, .. } => lookup.subtables.get::<PairBytes>(at)
                                .and_then(|raw| raw.variation(coverage.get(left)?, right)),
                            PairAdjustment::Format2 { .. } => match first.x_advance_device {
                                Some(ttf_parser::gpos::Device::Variation(v)) => Some((v.outer_index, v.inner_index)),
                                _ => None,
                            },
                        })
                        && let Some(delta) = gdef.glyph_variation_delta(outer, inner, face.variation_coordinates())
                    {
                        total += inuit_core::math::round(delta) as i32;
                    }
                    // An explicit pair can override a later class in the
                    // same lookup, even when its adjustment is zero.
                    break;
                }
            }
        }
    }
    found.then_some(total)
}

// Format 1 device offsets start at the PairSet, including its count. The
// PairSet reader in ttf-parser 0.25.1 retains only the records, so offsets
// to variation indices beyond them cannot resolve through ValueRecord.
struct PairBytes<'a>(&'a [u8]);

impl<'a> ttf_parser::opentype_layout::LookupSubtable<'a> for PairBytes<'a> {
    fn parse(data: &'a [u8], kind: u16) -> Option<Self> {
        let data = match kind {
            2 => data,
            9 if data.get(..4)? == [0, 1, 0, 2] => data.get(u32::from_be_bytes(data.get(4..8)?.try_into().ok()?) as usize..)?,
            _ => return None,
        };
        (data.get(..2)? == [0, 1]).then_some(Self(data))
    }
}

impl PairBytes<'_> {
    fn variation(&self, index: u16, right: GlyphId) -> Option<(u16, u16)> {
        fn word(bytes: &[u8], at: usize) -> Option<u16> {
            Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
        }
        let first = word(self.0, 4)?;
        if first & 0x40 == 0 || index >= word(self.0, 8)? { return None; }
        let second = word(self.0, 6)?;
        let stride = 2 * (1 + first.count_ones() + second.count_ones()) as usize;
        let set = self.0.get(usize::from(word(self.0, 10 + 2 * usize::from(index))?)..)?;
        let count = usize::from(word(set, 0)?);
        let records = set.get(2..2 + count * stride)?;
        let mut low = 0;
        let mut high = count;
        while low < high {
            let mid = (low + high) / 2;
            let at = mid * stride;
            match word(records, at)?.cmp(&right.0) {
                core::cmp::Ordering::Less => low = mid + 1,
                core::cmp::Ordering::Greater => high = mid,
                core::cmp::Ordering::Equal => {
                    let offset = word(records, at + 2 + 2 * (first & 0x3f).count_ones() as usize)?;
                    if offset == 0 { return None; }
                    let device = set.get(usize::from(offset)..)?;
                    if word(device, 4)? != 0x8000 { return None; }
                    return Some((word(device, 0)?, word(device, 2)?));
                }
            }
        }
        None
    }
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
    index: u32,
    weight: u16,
    axes: FontAxes,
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
    // One bit per scalar from U+00C0 to U+017F. Slot counting and shaping
    // both ask whether the font leaves each precomposed accent intact.
    #[cfg(target_has_atomic = "64")]
    intact: [AtomicU64; 3],
}

#[derive(PartialEq)]
enum AccentSplit { Canonical(char, char), Other }

impl<'a> Face<'a> {
    /// Reads face number `index` of a font file.
    pub fn new(data: &'a [u8], index: u32, weight: u16) -> Result<Self, FontError> {
        Self::with_axes(data, index, weight, FontAxes::default())
    }

    fn set_axes(face: &mut ttf_parser::Face<'_>, old: FontAxes, axes: FontAxes) {
        for (tag, before, after) in [(b"wdth", old.width, axes.width), (b"slnt", old.slant, axes.slant),
                                     (b"opsz", old.optical_size, axes.optical_size), (b"ital", old.italic, axes.italic)] {
            if before == after { continue; }
            let tag = ttf_parser::Tag::from_bytes(tag);
            let value = match after {
                Some(value) => value as f32 / 65536.,
                None => {
                    let Some(axis) = face.variation_axes().into_iter().find(|axis| axis.tag == tag) else { continue };
                    axis.def_value
                }
            };
            let _ = face.set_variation(tag, value);
        }
    }

    /// Sets supported design axes before reading metrics, outlines or shaping data.
    pub fn with_axes(data: &'a [u8], index: u32, weight: u16, axes: FontAxes) -> Result<Self, FontError> {
        let face = ttf_parser::Face::parse(data, index).map_err(|_| FontError::BadFont)?;
        Self::instance(face, index, weight, FontAxes::default(), axes).ok_or(FontError::BadFont)
    }

    fn instance(mut face: ttf_parser::Face<'a>, index: u32, weight: u16, old: FontAxes, axes: FontAxes) -> Option<Self> {
        if face.is_variable() {
            let _ = face.set_variation(WEIGHT, f32::from(weight));
            Self::set_axes(&mut face, old, axes);
        }
        let per_unit = 1.0 / f32::from(face.units_per_em().max(1));
        let ascent = f32::from(face.ascender()) * per_unit;
        let descent = f32::from(face.descender()) * per_unit;
        let line_gap = f32::from(face.line_gap()) * per_unit;
        let kerning = Kerning::new(&face);
        Some(Self {
            index,
            weight,
            axes,
            #[cfg(feature = "shaping")]
            font: shaping::Font::new(face.raw_face().data, index, face.variation_coordinates()).ok()?,
            face,
            per_unit,
            ascent,
            descent,
            line_gap,
            kerning,
            remembered: Remembered::new(),
            #[cfg(target_has_atomic = "64")]
            intact: [const { AtomicU64::new(0) }; 3],
        })
    }

    /// A different instance of this face, or `None` when the caller can use this one.
    pub fn varied(&self, weight: u16, axes: FontAxes) -> Option<Self> {
        if !self.is_variable() || (weight == self.weight && axes == self.axes) { return None; }
        // Reuse parsed tables: parsing again at a deep text leaf can exhaust the guest stack.
        Self::instance(self.face.clone(), self.index, weight, self.axes, axes)
    }

    /// Lay out a single style with signed device pixels between clusters.
    pub fn layout_spaced<'s>(&self, fallbacks: &[Face<'_>], text: &str, px: f32, letter_spacing: f32,
                             max_width: f32, scratch: &mut Scratch<'s>) -> Result<TextLayout<'s>, Full> {
        layout_lines(self, fallbacks, text, px, letter_spacing, max_width, None, 0, scratch)
    }

    /// The glyph for a character. Glyph 0 means the font has none.
    pub fn glyph(&self, ch: char) -> u16 {
        self.face.glyph_index(ch).map(|glyph| glyph.0).unwrap_or(0)
    }

    // A font can undo canonical composition in Latin ccmp. Keep the two
    // source slots only for an exact reversal, including a later ligature
    // that joins them again (FreeSerif does this for accented i).
    #[doc(hidden)]
    pub fn composed_pair(&self, base: char, mark: char) -> Option<char> {
        let pair = latin_pair(base, mark)?;
        let glyph = self.glyph(pair);
        (glyph != 0 && self.expansion(pair, GlyphId(glyph)) != Some(AccentSplit::Canonical(base, mark))).then_some(pair)
    }

    #[doc(hidden)]
    pub fn expanded_accent(&self, ch: char) -> Option<(char, char)> {
        if !matches!(ch, 'À'..='ÿ' | 'Ā'..='ſ') { return None; }
        #[cfg(target_has_atomic = "64")]
        let (word, bit) = {
            let index = ch as usize - 'À' as usize;
            let word = &self.intact[index / 64];
            let bit = 1u64 << (index % 64);
            if word.load(Ordering::Relaxed) & bit != 0 { return None; }
            (word, bit)
        };
        let glyph = self.glyph(ch);
        if glyph != 0 && let Some(AccentSplit::Canonical(base, mark)) = self.expansion(ch, GlyphId(glyph)) {
            return Some((base, mark));
        }
        #[cfg(target_has_atomic = "64")]
        word.fetch_or(bit, Ordering::Relaxed);
        None
    }

    #[inline(never)]
    fn expansion(&self, ch: char, glyph: GlyphId) -> Option<AccentSplit> {
        use ttf_parser::gsub::SubstitutionSubtable;
        let table = self.face.tables().gsub.as_ref()?;
        let script = table.scripts.find(ttf_parser::Tag::from_bytes(b"latn"))?;
        let mut split = None;
        for i in script.default_language?.feature_indices {
            let feature = table.features.get(i)?;
            if feature.tag != ttf_parser::Tag::from_bytes(b"ccmp") { continue; }
            for index in feature.lookup_indices {
                let lookup = table.lookups.get(index)?;
                if lookup.flags.0 != 0 { continue; }
                for sub in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                    match (split, sub) {
                        (None, SubstitutionSubtable::Multiple(m)) if let Some(at) = m.coverage.get(glyph) => {
                            let seq = m.sequences.get(at)?.substitutes;
                            let Some((base, mark)) = ('\u{300}'..='\u{30c}').chain(['\u{327}', '\u{328}']).find_map(|mark| {
                                let (prefix, _) = latin_pairs(mark)?.split_once(ch)?;
                                Some((prefix.chars().next_back()?, mark))
                            }) else { return Some(AccentSplit::Other) };
                            let (a, b) = (GlyphId(self.glyph(base)), GlyphId(self.glyph(mark)));
                            if a.0 == 0 || b.0 == 0 || seq.len() != 2 || seq.get(0) != Some(a) || seq.get(1) != Some(b) {
                                return Some(AccentSplit::Other);
                            }
                            split = Some((a, b, base, mark));
                            break;
                        }
                        (Some((a, b, _, _)), SubstitutionSubtable::Ligature(l)) if let Some(at) = l.coverage.get(a) => {
                            if l.ligature_sets.get(at)?.into_iter().any(|r| r.components.len() == 1 && r.components.get(0) == Some(b) && r.glyph == glyph) {
                                return None;
                            }
                        }
                        _ => (),
                    }
                }
            }
        }
        split.map(|(_, _, base, mark)| AccentSplit::Canonical(base, mark))
    }

    /// How far the pen moves after a glyph, in ems.
    pub fn advance(&self, glyph: u16) -> f32 {
        self.face.glyph_hor_advance(GlyphId(glyph)).map_or(0.0, |advance| f32::from(advance) * self.per_unit)
    }

    // A monospaced face can give even combining marks a full cell in
    // hmtx. Shaping zeros their advances, without changing raw metrics.
    #[doc(hidden)]
    pub fn is_mark(&self, glyph: u16) -> bool {
        self.face.tables().gdef.and_then(|g| g.glyph_class(GlyphId(glyph))) == Some(ttf_parser::gdef::GlyphClass::Mark)
    }

    #[doc(hidden)]
    pub fn field_mark_supported(&self, ch: char) -> bool {
        let glyph = self.glyph(ch);
        if glyph == 0 { self.face.tables().gdef.is_some_and(|g| g.has_glyph_classes()) }
        else { self.advance(glyph) == 0. }
    }

    fn keeps_marked_base(&self, base: char, mark: char) -> bool {
        use ttf_parser::{gsub::SubstitutionSubtable, opentype_layout::ChainedContextLookup};
        let (base, mark) = (GlyphId(self.glyph(base)), GlyphId(self.glyph(mark)));
        if mark.0 == 0 { return true; }
        let Some(table) = self.face.tables().gsub.as_ref() else { return true };
        let Some(lang) = table.scripts.find(ttf_parser::Tag::from_bytes(b"latn")).and_then(|s| s.default_language) else { return true };
        // contextual_glyph handles class-based rules, not coverage-based
        // ones. A matching lookahead can replace the base with a dotless glyph.
        for feature in lang.feature_indices.into_iter().filter_map(|i| table.features.get(i)) {
            if feature.tag != ttf_parser::Tag::from_bytes(b"ccmp") { continue; }
            for lookup in feature.lookup_indices.into_iter().filter_map(|i| table.lookups.get(i)) {
                if let Some(set) = lookup.mark_filtering_set && self.is_mark(mark.0)
                    && !self.face.tables().gdef.is_some_and(|g| g.is_mark_glyph(mark, Some(set))) { continue; }
                for sub in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                    let SubstitutionSubtable::ChainContext(ChainedContextLookup::Format3 {
                        coverage, lookahead_coverages, input_coverages, backtrack_coverages, lookups,
                    }) = sub else { continue };
                    if !coverage.contains(base) || !input_coverages.is_empty() || !backtrack_coverages.is_empty()
                        || lookahead_coverages.len() != 1 || !lookahead_coverages.get(0).is_some_and(|c| c.contains(mark)) { continue; }
                    for record in lookups {
                        if record.sequence_index == 0 && let Some(target) = table.lookups.get(record.lookup_list_index)
                            && target.subtables.into_iter::<SubstitutionSubtable>().any(|s| s.coverage().contains(base)) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    // Keep the parser copy off the stack of ordinary labels. Only the
    // coordinates change; the parent's remembered pairs must stay untouched.
    fn span_reader(&self, span: &Inline<'_>) -> ttf_parser::Face<'a> {
        let mut face = self.face.clone();
        if span.font_weight != self.weight { let _ = face.set_variation(WEIGHT, f32::from(span.font_weight)); }
        if span.axes != self.axes { Self::set_axes(&mut face, self.axes, span.axes); }
        face
    }

    #[inline(never)]
    fn varied_metric(&self, span: &Inline<'_>, glyph: u16, next: Option<u16>) -> f32 {
        let face = self.span_reader(span);
        let units = match next {
            Some(right) => self.kerning.adjustment(&face, GlyphId(glyph), GlyphId(right)),
            None => i32::from(face.glyph_hor_advance(GlyphId(glyph)).unwrap_or_default()),
        };
        units as f32 * self.per_unit
    }

    fn overrides(&self, span: &Inline<'_>) -> bool {
        (span.font_weight != self.weight || span.axes != self.axes) && self.is_variable()
    }

    #[doc(hidden)]
    pub fn inline_advance(&self, span: Option<&Inline<'_>>, glyph: u16) -> f32 {
        let Some(s) = span.filter(|s| self.overrides(s)) else { return self.advance(glyph) };
        self.varied_metric(s, glyph, None)
    }

    #[doc(hidden)]
    pub fn inline_kerning(&self, span: Option<&Inline<'_>>, left: u16, right: u16) -> f32 {
        let Some(s) = span.filter(|s| self.overrides(s)) else { return self.kerning(left, right) };
        self.varied_metric(s, left, Some(right))
    }

    // HarfRust's Hebrew shaper disables GPOS when the selected script
    // isn't hebr. A legacy kern table can still supply pair adjustments.
    #[doc(hidden)]
    pub fn hebrew_kerning(&self) -> bool {
        self.kerning.table.is_some() || self.kerning.gpos.is_some_and(|gpos|
            gpos.scripts.find(ttf_parser::Tag::from_bytes(b"hebr")).is_some())
    }

    #[doc(hidden)]
    pub fn cluster_kerning(&self, ink: &[Placed], next: u16) -> f32 {
        self.inline_cluster_kerning(None, ink, next)
    }

    #[doc(hidden)]
    #[inline(never)]
    pub fn inline_cluster_kerning(&self, span: Option<&Inline<'_>>, ink: &[Placed], next: u16) -> f32 {
        let Some((base, marks)) = ink.split_first() else { return 0. };
        if marks.is_empty() { return self.inline_kerning(span, base.glyph, next); }
        if !marks.iter().all(|m| self.is_mark(m.glyph)) { return 0.; }
        let Some(gpos) = &self.kerning.gpos else { return 0. };
        let units = if let Some(s) = span.filter(|s| self.overrides(s)) {
            self.varied_cluster(s, gpos, base.glyph, next)
        } else { gpos_adjustment(&self.face, gpos, GlyphId(base.glyph), GlyphId(next), true) };
        units.unwrap_or(0) as f32 * self.per_unit
    }

    #[inline(never)]
    fn varied_cluster(&self, span: &Inline<'_>, gpos: &LayoutTable<'_>, base: u16, next: u16) -> Option<i32> {
        gpos_adjustment(&self.span_reader(span), gpos, GlyphId(base), GlyphId(next), true)
    }

    /// How far a glyph moves from where the advance of the glyph before it
    /// ends, in ems. A positive value moves the glyphs apart and a negative
    /// one brings them closer, as the kerning of `To` does.
    pub fn kerning(&self, left: u16, right: u16) -> f32 {
        let key = u32::from(left) << 16 | u32::from(right);
        let adjustment = match self.remembered.get(key) {
            Some(adjustment) => adjustment,
            None => {
                let adjustment = self.kerning.adjustment(&self.face, GlyphId(left), GlyphId(right));
                self.remembered.keep(key, adjustment);
                adjustment
            }
        };
        adjustment as f32 * self.per_unit
    }

    // Without GPOS, HarfRust centers ordinary above/below accents on the
    // advance and stacks marks of the same combining class in font units.
    #[inline(never)]
    fn fallback_mark(&self, span: Option<&Inline<'_>>, base: Placed, mark: &mut Placed, ch: char, px: f32,
                     stack: Option<(bool, i32)>) -> Option<(bool, i32)> {
        let above = match ch {
            '\u{300}'..='\u{314}' | '\u{33d}'..='\u{344}' | '\u{346}' | '\u{34a}'..='\u{34c}'
            | '\u{350}'..='\u{352}' | '\u{357}' | '\u{35b}' | '\u{363}'..='\u{36f}' => true,
            '\u{316}'..='\u{319}' | '\u{31c}'..='\u{320}' | '\u{323}'..='\u{326}' | '\u{329}'..='\u{333}'
            | '\u{339}'..='\u{33c}' | '\u{347}'..='\u{349}' | '\u{34d}'..='\u{34e}' | '\u{353}'..='\u{356}' | '\u{359}'..='\u{35a}' => false,
            _ => return None,
        };
        let mut reader = self.face.clone();
        if let Some(s) = span {
            let _ = reader.set_variation(WEIGHT, f32::from(s.font_weight));
            Self::set_axes(&mut reader, self.axes, s.axes);
        }
        let advance = reader.glyph_hor_advance(GlyphId(base.glyph))?;
        let bounds = reader.glyph_bounding_box(GlyphId(mark.glyph))?;
        let edge = if let Some((_, edge)) = stack.filter(|&(up, _)| up == above) { edge } else {
            let b = reader.glyph_bounding_box(GlyphId(base.glyph))?;
            i32::from(if above { b.y_max } else { b.y_min })
        };
        let near = if above { bounds.y_min } else { bounds.y_max };
        let (x, y) = inuit_inaug::free_mark_of(advance, (bounds.x_min, bounds.x_max), edge, near, reader.units_per_em(), above);
        mark.x = base.x + x as f32 * self.per_unit * px;
        mark.baseline = base.baseline - y as f32 * self.per_unit * px;
        Some((above, y + i32::from(if above { bounds.y_max } else { bounds.y_min })))
    }

    #[inline(never)]
    fn varied_mark(&self, span: &Inline<'_>, parent: Placed, mark: u16, px: f32, stacked: bool) -> Option<(u16, (f32, f32))> {
        let mut reader = self.face.clone();
        let _ = reader.set_variation(WEIGHT, f32::from(span.font_weight));
        Face::set_axes(&mut reader, self.axes, span.axes);
        self.mark_origin(&reader, parent, mark, px, stacked, PositioningScript::Latin)
    }

    fn mark_origin(&self, reader: &ttf_parser::Face<'_>, parent: Placed, mark: u16, px: f32, stacked: bool, script: PositioningScript) -> Option<(u16, (f32, f32))> {
        let (index, offset) = self.mark_offset(reader, parent.glyph, mark, stacked, script)?;
        Some((index, inuit_inaug::mark_origin_of((parent.x, parent.baseline), offset, (0., 0.), self.scale(px))))
    }

    // Some fonts draw an overline back from the advanced pen, selecting
    // its width with Latin locl rather than positioning it with an anchor.
    #[doc(hidden)]
    pub fn field_overline(&self, base: u16, mark: u16) -> Option<u16> {
        if base == 0 || mark == 0 || self.is_variable() || self.kerning.gpos.is_none()
            || self.advance(mark) != 0. { return None; }
        let cluster = [Shaped { glyph: base, ..Default::default() }];
        let id = contextual_glyph(self, &cluster, GlyphId(mark), None, b"locl")?;
        (id != 0 && id < self.face.number_of_glyphs() && self.advance(id) == 0.
            && self.mark_offset(&self.face, base, id, false, PositioningScript::Latin).is_none()).then_some(id)
    }

    // HarfRust positions the mark relative to the pen after the base. Moving
    // an already rounded logical position can change the raster column.
    #[doc(hidden)]
    pub fn field_mark_x(&self, base: u16, mark: u16, x: f32, px: f32) -> f32 {
        let units = f32::from(self.face.glyph_hor_advance(GlyphId(base)).unwrap_or(0));
        let pen = x + units * self.per_unit * px;
        if mark == 0 { return pen; }
        let Some((_, (dx, _))) = self.mark_offset(&self.face, base, mark, false, PositioningScript::Latin) else { return pen };
        inuit_inaug::mark_origin_of((pen, 0.), (dx, 0.), (units, 0.), self.scale(px)).0
    }

    fn mark_offset(&self, reader: &ttf_parser::Face<'_>, parent: u16, mark: u16, stacked: bool, script: PositioningScript) -> Option<(u16, (f32, f32))> {
        let gpos = self.kerning.gpos.as_ref()?;
        let tag = ttf_parser::Tag::from_bytes(if stacked { b"mkmk" } else { b"mark" });
        // The first matching subtable wins within a lookup, but a later
        // lookup can replace that attachment even in the same feature.
        let mut result = None;
        for index in positioning_language(gpos, script)?.feature_indices {
            let Some(feature) = gpos.features.get(index) else { continue };
            if feature.tag != tag { continue; }
            for i in (0..feature.lookup_indices.len()).rev() {
                let Some(index) = feature.lookup_indices.get(i) else { continue };
                if result.is_some_and(|(previous, _)| previous >= index) { continue; }
                let Some(lookup) = gpos.lookups.get(index) else { continue };
                for table in lookup.subtables.into_iter::<PositioningSubtable>() {
                    let (children, parents, marks, anchors) = match table {
                        PositioningSubtable::MarkToMark(pair) if stacked =>
                            (pair.mark1_coverage, pair.mark2_coverage, pair.marks, pair.mark2_matrix),
                        PositioningSubtable::MarkToBase(pair) if !stacked =>
                            (pair.mark_coverage, pair.base_coverage, pair.marks, pair.anchors),
                        _ => continue,
                    };
                    let Some(m) = children.get(GlyphId(mark)) else { continue };
                    let Some(b) = parents.get(GlyphId(parent)) else { continue };
                    let Some((class, from)) = marks.get(m) else { continue };
                    let Some(to) = anchors.get(b, class) else { continue };
                    let coordinate = |value: i16, device| {
                        let mut value = f32::from(value);
                        if let Some(ttf_parser::gpos::Device::Variation(v)) = device
                            && let Some(gdef) = reader.tables().gdef
                            && let Some(delta) = gdef.glyph_variation_delta(v.outer_index, v.inner_index, reader.variation_coordinates()) {
                            value += delta;
                        }
                        value
                    };
                    // Keep both variation deltas fractional until subtraction.
                    result = Some((index, (
                        inuit_core::math::round(coordinate(to.x, to.x_device) - coordinate(from.x, from.x_device)),
                        inuit_core::math::round(coordinate(to.y, to.y_device) - coordinate(from.y, from.y_device)),
                    )));
                    break;
                }
            }
        }
        result
    }

    /// Position a single Hebrew field cluster in visual order. Keep the plain
    /// run in source order for inline colours, wrapping and hit testing.
    #[doc(hidden)]
    pub fn position_hebrew(&self, text: &str, cluster: &mut [Placed], px: f32) {
        let Some((letter, marks)) = cluster.split_first_mut() else { return };
        let letter = *letter;
        if letter.glyph == 0 || marks.is_empty()
            || marks.iter().any(|m| m.glyph == 0 || self.advance(m.glyph) != 0.) { return; }
        let mut chars = text.chars();
        if !matches!(chars.next(), Some('א'..='ת')) { return; }
        let mut order = [0u8; 32];
        let Some(order) = order.get_mut(..marks.len()) else { return };
        for (slot, ch) in order.iter_mut().zip(chars) {
            *slot = inuit_inaug::hebrew_class_of(ch);
        }
        // Stable insertion sort with a fixed scratch bound, as in host shaping.
        for i in 1..marks.len() {
            let (head, tail) = order.split_at(i);
            let key = tail.first().expect("at most 32 marks");
            let at = head.partition_point(|v| v <= key);
            order.get_mut(at..=i).expect("mark order").rotate_right(1);
            marks.get_mut(at..=i).expect("mark range").rotate_right(1);
        }
        // Meteg or a below accent separates patah/qamats from sheva/hiriq.
        if let Some(i) = order.windows(3).position(|w| matches!(w, [20 | 21, 22 | 23, 25 | 220])) {
            marks.swap(i + 1, i + 2);
        }
        let mut base = letter;
        let mut previous: Option<Placed> = None;
        for mark in marks {
            mark.x = letter.x;
            mark.baseline = letter.baseline;
            for (parent, stacked) in [(previous, true), (Some(base), false)] {
                if let Some(parent) = parent
                    && let Some((_, origin)) = self.mark_origin(&self.face, parent, mark.glyph, px, stacked, PositioningScript::Hebrew) {
                    (mark.x, mark.baseline) = origin;
                    break;
                }
            }
            // Some fonts classify the shin dot as a base for later marks.
            if self.face.tables().gdef.and_then(|t| t.glyph_class(GlyphId(mark.glyph))) == Some(ttf_parser::gdef::GlyphClass::Base) {
                base = *mark;
                previous = None;
            } else {
                previous = Some(*mark);
            }
        }
        cluster.reverse();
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

pub use inuit_inaug::Cell;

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
    /// before whitespace or a directional control, and at the end of the text. `at`
    /// must be the first byte of a character.
    pub fn pen_before(&self, text: &str, at: usize) -> Option<f32> {
        // A host with shaping enabled also replays plain guest layouts.
        // Shaped runs carry their own cells and can reorder glyphs.
        if !self.cells().is_empty() {
            if !text.is_ascii() || self.glyphs.len() != text.bytes().filter(|c| !matches!(c, b' ' | b'\t' | b'\n')).count() {
                return None;
            }
        } else if (!text.is_ascii() || has_latin_pair(text))
            && self.glyphs.len() != text.chars().filter(|&c| plain_ink(c)).count() {
            return None;
        }
        let mut glyphs = self.glyphs.iter();
        let mut rest = at;
        for ch in text.chars() {
            if rest == 0 {
                return if plain_ink(ch) { glyphs.next().map(|glyph| glyph.x) } else { None };
            }
            rest = rest.saturating_sub(ch.len_utf8());
            if plain_ink(ch) {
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
    layout_lines(face, fallbacks, text, px, 0., max_width, None, 0, scratch)
}

/// Measures a node with the resolved line height and visible line limit.
pub fn layout_styled<'a>(
    face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, style: &Style,
    max_width: f32, scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    layout_lines(face, fallbacks, text, style.font_size, style.letter_spacing, max_width, style.line_height, style.line_clamp, scratch)
}

/// Shapes `text` as [`layout_with_fallbacks`] does before it breaks lines, in
/// a font of `px` device pixels per em.
///
/// A host that measures the same text again, in another frame or at another
/// width, keeps the shaping and gives it to [`shaping::layout_runs`], which
/// then only breaks the lines and places the glyphs. The shaping is right only
/// for the same faces, so it must not outlive a change of the font or of its
/// fallbacks.
#[cfg(feature = "shaping")]
pub fn shape(face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, px: f32) -> shaping::Runs {
    let mut runs = shaping::Runs::default();
    shaping::shape(face, fallbacks, text, px, &mut runs);
    runs
}

#[cfg(feature = "shaping")]
use shaping::layout_lines;
#[cfg(not(feature = "shaping"))]
use plain_lines as layout_lines;

// Plain shaping covers Latin-1 and Extended-A, plus every acute, cedilla
// and ogonek. Fields also need to detect compositions outside that subset.
#[doc(hidden)]
pub fn latin_pair(base: char, mark: char) -> Option<char> {
    canonical_latin_pair(base, mark).filter(|&c| plain_pair(c, mark))
}

#[doc(hidden)]
pub fn canonical_latin_pair(base: char, mark: char) -> Option<char> {
    if !base.is_ascii_alphabetic() { return None; }
    latin_pairs(mark)?.split_once(base)?.1.chars().next()
}

fn plain_pair(composed: char, mark: char) -> bool {
    composed <= '\u{17f}' || matches!(mark, '\u{301}' | '\u{327}' | '\u{328}')
}

// The plain cache can supply both glyphs for one source scalar only when
// Latin ccmp reverses its composition. Hit testing already has those cells.
#[doc(hidden)]
pub fn terminal_expansion_supported(face: Option<&Face<'_>>, preceding: Option<char>, ch: char) -> bool {
    if !matches!(ch, 'À'..='Ö' | 'Ø'..='ö' | 'ø'..='ſ') { return false; }
    let Some(face) = face else { return true };
    terminal_accent_supported(face, preceding, ch)
}

fn terminal_accent_supported(face: &Face<'_>, preceding: Option<char>, ch: char) -> bool {
    if face.is_variable() {
        // Admission runs before the field selects its axes. Only replay an
        // intact glyph, never an axis-dependent split or attachment.
        let glyph = GlyphId(face.glyph(ch));
        if glyph.0 == 0 || preceding.is_some_and(|left| latin_ligature(face, left, ch, None).is_some()) { return false; }
        let Some(table) = face.face.tables().gsub.as_ref() else { return true };
        if table.variations.is_some() { return false; }
        let Some(lang) = table.scripts.find(ttf_parser::Tag::from_bytes(b"latn")).and_then(|s| s.default_language) else { return false };
        for index in lang.feature_indices {
            let Some(feature) = table.features.get(index) else { return false };
            if feature.tag != ttf_parser::Tag::from_bytes(b"ccmp") { continue; }
            for index in feature.lookup_indices {
                let Some(lookup) = table.lookups.get(index) else { return false };
                if lookup.subtables.into_iter::<ttf_parser::gsub::SubstitutionSubtable>().any(|s| s.coverage().contains(glyph)) { return false; }
            }
        }
        return true;
    }
    let Some((base, mark)) = face.expanded_accent(ch) else { return false };
    face.field_mark_supported(mark) && preceding.is_none_or(|left| latin_ligature(face, left, base, None).is_none())
}

// Both the pair and the triple must leave the mark at the advanced pen.
// An earlier ff can leave just the pair.
fn unanchored_mark(face: &Face<'_>, glyph: u16, mark: char) -> bool {
    let id = face.glyph(mark);
    let Some(gpos) = face.kerning.gpos.as_ref() else { return false };
    if glyph == 0 || glyph >= face.face.number_of_glyphs() { return false; }
    // FreeSerif classifies its overline as a base. Require the default
    // width for the ligature, not the narrow form selected after i alone.
    if mark == '\u{305}' {
        if face.field_overline(glyph, id) != Some(id) { return false; }
    } else if id == 0 || face.advance(id) != 0. || !face.is_mark(id)
        || face.mark_offset(&face.face, glyph, id, false, PositioningScript::Latin).is_some() { return false; }
    !gpos.lookups.into_iter().any(|lookup| lookup.subtables.into_iter::<PositioningSubtable>().any(|table| {
        matches!(table, PositioningSubtable::MarkToLigature(pair) if pair.ligature_coverage.contains(GlyphId(glyph))
            && pair.mark_coverage.contains(GlyphId(id)))
    }))
}

#[doc(hidden)]
pub fn terminal_pair_supported(face: Option<&Face<'_>>, preceding: Option<char>, base: char, mark: char) -> bool {
    let pair = canonical_latin_pair(base, mark);
    let Some(face) = face else { return field_pair_supported(None, base, mark) };
    let mapped = pair.map(|c| (c, face.glyph(c)));
    let Some((pair, glyph)) = mapped.filter(|&(_, id)| id != 0) else {
        // Eligibility is checked before the style selects its axes. A
        // variation can move an anchor but must not change the lookup set.
        if face.is_variable() && ((!matches!(mark, '\u{300}'..='\u{36f}') && face.glyph(mark) != 0)
            || face.kerning.gpos.as_ref().is_none_or(|t| t.variations.is_some())
            || face.face.tables().gsub.as_ref().is_some_and(|t| t.variations.is_some())) { return false; }
        if preceding == Some('f') && matches!((base, mark), ('j', '\u{323}') | ('i', '\u{305}'))
            && let Some((id, _)) = latin_ligature(face, 'f', base, None) {
            if mark == '\u{305}' && face.glyph(mark) == 0 { return face.field_mark_supported(mark); }
            return !face.is_variable() && face.keeps_marked_base(base, mark)
                && contextual_glyph(face, &[], GlyphId(face.glyph(base)), Some(GlyphId(face.glyph(mark))), b"ccmp").is_none()
                && unanchored_mark(face, id, mark)
                && matches!(latin_ligature(face, 'f', 'f', Some(base)), Some((id, 3)) if unanchored_mark(face, id, mark));
        }
        return field_pair_supported(Some(face), base, mark)
            && preceding.is_none_or(|ch| latin_ligature(face, ch, base, None).is_none());
    };
    if face.is_variable() && (!plain_pair(pair, mark)
        || preceding.is_some_and(|ch| latin_ligature(face, ch, base, None).is_some())) {
        return terminal_accent_supported(face, preceding, pair);
    }
    match face.expansion(pair, GlyphId(glyph)) {
        None => face.is_variable() || preceding.is_none_or(|ch| latin_ligature(face, ch, pair, None).is_none()),
        Some(AccentSplit::Canonical(a, b)) => (a, b) == (base, mark) && face.field_mark_supported(mark),
        Some(AccentSplit::Other) => false,
    }
}

// Return the glyph that replaces the base during field replay. A static
// font can undo composition in ccmp, leaving both logical slots intact.
#[doc(hidden)]
pub fn terminal_pair_glyph(face: &Face<'_>, base: char, mark: char) -> Option<u16> {
    let pair = canonical_latin_pair(base, mark)?;
    if face.is_variable() && plain_pair(pair, mark) && !terminal_accent_supported(face, None, pair) { return None; }
    let glyph = face.glyph(pair);
    (glyph != 0 && (face.is_variable() || face.expansion(pair, GlyphId(glyph)).is_none())).then_some(glyph)
}

// Hit testing has cells but no face. Check the same repertoire there;
// only layout needs to check the font's composition and substitutions.
#[doc(hidden)]
pub fn field_pair_supported(face: Option<&Face<'_>>, base: char, mark: char) -> bool {
    if !base.is_ascii_alphabetic() { return false; }
    if matches!(mark, '\u{300}'..='\u{36f}') {
        // A known accent can also attach without composing (q + grave).
        let Some(pairs) = latin_pairs(mark) else {
            // A missing mark needs no anchor. Stop before U+0340, whose
            // canonical replacement may have ink even when it does not.
            if mark > '\u{33f}' { return false; }
            let Some(face) = face else { return true };
            let glyph = face.glyph(mark);
            if glyph == 0 { return true; }
            if mark != '\u{305}' || !face.keeps_marked_base(base, mark) { return false; }
            let id = face.glyph(base);
            let cluster = [Shaped { glyph: id, ..Default::default() }];
            return face.field_overline(id, glyph).is_some()
                && contextual_glyph(face, &cluster, GlyphId(glyph), None, b"ccmp").is_none()
                && contextual_glyph(face, &[], GlyphId(id), Some(GlyphId(glyph)), b"ccmp").is_none();
        };
        if let Some(face) = face
            && let Some(c) = pairs.split_once(base).and_then(|(_, tail)| tail.chars().next())
            && face.glyph(c) != 0 {
            return plain_pair(c, mark);
        }
    }
    face.is_none_or(|f| f.keeps_marked_base(base, mark))
}

// Unicode 18 canonical pairs: for each ASCII letter and U+0300..U+036F,
// append the letter and c when NFD(c) is that pair and NFC(pair) = c.
fn latin_pairs(mark: char) -> Option<&'static str> {
    Some(match mark {
        '\u{300}' => "AÀEÈIÌNǸOÒUÙWẀYỲaàeèiìnǹoòuùwẁyỳ",
        '\u{301}' => "AÁaáCĆcćEÉeéGǴgǵIÍiíKḰkḱLĹlĺMḾmḿNŃnńOÓoóPṔpṕRŔrŕSŚsśUÚuúWẂwẃYÝyýZŹzź",
        '\u{302}' => "AÂCĈEÊGĜHĤIÎJĴOÔSŜUÛWŴYŶZẐaâcĉeêgĝhĥiîjĵoôsŝuûwŵyŷzẑ",
        '\u{303}' => "AÃEẼIĨNÑOÕUŨVṼYỸaãeẽiĩnñoõuũvṽyỹ",
        '\u{304}' => "AĀEĒGḠIĪOŌUŪYȲaāeēgḡiīoōuūyȳ",
        '\u{306}' => "AĂaăEĔeĕGĞgğIĬiĭOŎoŏUŬuŭ",
        '\u{307}' => "AȦBḂCĊDḊEĖFḞGĠHḢIİMṀNṄOȮPṖRṘSṠTṪWẆXẊYẎZŻaȧbḃcċdḋeėfḟgġhḣmṁnṅoȯpṗrṙsṡtṫwẇxẋyẏzż",
        '\u{308}' => "AÄEËHḦIÏOÖUÜWẄXẌYŸaäeëhḧiïoötẗuüwẅxẍyÿ",
        '\u{309}' => "AẢEẺIỈOỎUỦYỶaảeẻiỉoỏuủyỷ",
        '\u{30a}' => "AÅUŮaåuůwẘyẙ",
        '\u{30b}' => "OŐoőUŰuű",
        '\u{30c}' => "AǍCČDĎEĚGǦHȞIǏKǨLĽNŇOǑRŘSŠTŤUǓZŽaǎcčdďeěgǧhȟiǐjǰkǩlľnňoǒrřsštťuǔzž",
        '\u{30f}' => "AȀEȄIȈOȌRȐUȔaȁeȅiȉoȍrȑuȕ",
        '\u{311}' => "AȂEȆIȊOȎRȒUȖaȃeȇiȋoȏrȓuȗ",
        '\u{31b}' => "OƠUƯoơuư",
        '\u{323}' => "AẠBḄDḌEẸHḤIỊKḲLḶMṂNṆOỌRṚSṢTṬUỤVṾWẈYỴZẒaạbḅdḍeẹhḥiịkḳlḷmṃnṇoọrṛsṣtṭuụvṿwẉyỵzẓ",
        '\u{324}' => "UṲuṳ",
        '\u{325}' => "AḀaḁ",
        '\u{326}' => "SȘTȚsștț",
        '\u{327}' => "CÇcçDḐdḑEȨeȩGĢgģHḨhḩKĶkķLĻlļNŅnņRŖrŗSŞsşTŢtţ",
        '\u{328}' => "AĄaąEĘeęIĮiįOǪoǫUŲuų",
        '\u{32d}' => "DḒEḘLḼNṊTṰUṶdḓeḙlḽnṋtṱuṷ",
        '\u{32e}' => "HḪhḫ",
        '\u{330}' => "EḚIḬUṴeḛiḭuṵ",
        '\u{331}' => "BḆDḎKḴLḺNṈRṞTṮZẔbḇdḏhẖkḵlḻnṉrṟtṯzẕ",
        _ => return None,
    })
}

// Latin ccmp can replace the accent over a capital or remove the dot
// from i/j. For locl require a width rule with just one preceding base.
#[inline(never)]
fn contextual_glyph(face: &Face<'_>, cluster: &[Shaped], mark: GlyphId, next: Option<GlyphId>, tag: &[u8; 4]) -> Option<u16> {
    use ttf_parser::{gsub::{SingleSubstitution, SubstitutionSubtable}, opentype_layout::ChainedContextLookup};
    let table = face.face.tables().gsub.as_ref()?;
    let localized = tag == b"locl";
    let script = table.scripts.find(ttf_parser::Tag::from_bytes(b"latn"))?;
    for index in script.default_language?.feature_indices {
        let feature = table.features.get(index)?;
        if feature.tag != ttf_parser::Tag::from_bytes(tag) { continue; }
        for index in feature.lookup_indices {
            let lookup = table.lookups.get(index)?;
            if lookup.flags.0 != 0 { continue; }
            for sub in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                let SubstitutionSubtable::ChainContext(ChainedContextLookup::Format2 {
                    coverage, backtrack_classes, input_classes, lookahead_classes, sets, ..
                }) = sub else { continue };
                if !coverage.contains(mark) { continue; }
                let Some(rules) = sets.get(input_classes.get(mark)) else { continue };
                if localized && rules.is_empty() { return None; }
                for rule in rules {
                    if localized && (!rule.input.is_empty() || rule.lookups.len() != 1
                        || rule.backtrack.len() != 1 || !rule.lookahead.is_empty()
                        || rule.lookups.get(0)?.sequence_index != 0) { return None; }
                    if !rule.input.is_empty() || rule.lookups.len() != 1 { continue; }
                    if let Some(next) = next {
                        if !rule.backtrack.is_empty() || rule.lookahead.len() != 1
                            || rule.lookahead.get(0) != Some(lookahead_classes.get(next)) { continue; }
                    } else if rule.backtrack.is_empty() || !rule.lookahead.is_empty()
                        || usize::from(rule.backtrack.len()) > cluster.len()
                        || !rule.backtrack.into_iter().zip(cluster.iter().rev()).all(|(class, g)| {
                            g.fallback == 0 && backtrack_classes.get(GlyphId(g.glyph)) == class
                        }) { continue; }
                    let record = rule.lookups.get(0)?;
                    if record.sequence_index != 0 { continue; }
                    let single = table.lookups.get(record.lookup_list_index)?;
                    if single.flags.0 != 0 {
                        if localized { return None; }
                        continue;
                    }
                    for sub in single.subtables.into_iter::<SubstitutionSubtable>() {
                        match sub {
                            SubstitutionSubtable::Single(SingleSubstitution::Format1 { coverage, delta }) if coverage.contains(mark) =>
                                return Some(mark.0.wrapping_add_signed(delta)),
                            SubstitutionSubtable::Single(SingleSubstitution::Format2 { coverage, substitutes })
                                if let Some(at) = coverage.get(mark) => return Some(substitutes.get(at)?.0),
                            _ => (),
                        }
                    }
                    if localized { return None; }
                }
                // FreeSerif's overline has a default width for unlisted base classes.
                if localized { return Some(mark.0); }
            }
        }
    }
    None
}

/// Whether the plain shaper may join letters and need their source stops rebuilt.
pub fn has_latin_pair(text: &str) -> bool {
    text.contains("ff") || text.contains("fi") || text.contains("fl") || text.contains("tt")
        || (text.match_indices('\u{200d}').any(|(at, _)| {
            let next = || text[at..].trim_start_matches('\u{200d}').as_bytes().first();
            match text.as_bytes()[..at].last() {
                Some(b'f') => matches!(next(), Some(b'f' | b'i' | b'j' | b'l')),
                Some(b't') => next() == Some(&b't'),
                _ => false,
            }
        }) && joined_word(text))
}

fn joined_word(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_alphabetic() || c == '\u{200d}')
}

/// Mixed rows can replay a Hebrew prefix and a Latin word at two levels.
/// Keep the kerning and visual replay decisions on the same clusters.
#[doc(hidden)]
pub fn joined_accent(text: &str, face: &Face<'_>) -> bool {
    let word = text.trim_start_matches(|c| matches!(c, 'א'..='ת'));
    if word.len() == text.len() { return false; }
    let Some((before, after)) = word.split_once('\u{200d}') else { return false };
    let tail = after.trim_start_matches(|c| matches!(c, '\u{300}'..='\u{36f}'));
    let marks = &after[..after.len() - tail.len()];
    if before.is_empty() || marks.is_empty() { return false; }
    let mapped = |c| face.is_mark(face.glyph(c));
    if let Some(valid) = inuit_inaug::joined_accent_of(before, marks, tail, mapped) { return valid; }
    before.bytes().all(|b| b.is_ascii_alphabetic())
        && tail.bytes().all(|b| b.is_ascii_alphabetic()) && !has_latin_pair(word)
        && !(before.ends_with('f') && tail.starts_with(['f', 'i', 'j', 'l']))
        && !(before.ends_with('t') && tail.starts_with('t'))
        && marks.chars().all(mapped)
}

// Cached ink lacks source lengths. Reuse the plain shaper's substitution
// order without measuring another variable font run on the guest stack.
#[doc(hidden)]
pub fn triple_at<'a>(face: &'a Face<'_>, text: &'a str) -> impl FnMut(usize, u16) -> bool + 'a {
    let mut ff = None;
    move |start, glyph| {
        matches!(text.get(start..start + 3), Some("ffi" | "ffl"))
            && glyph != *ff.get_or_insert_with(|| latin_ligature(face, 'f', 'f', None)
                .map_or_else(|| face.glyph('f'), |(id, _)| id))
    }
}

// Keep the table's choice of pair or triple, including failed lookups.
#[doc(hidden)]
pub fn latin_ligatures<'a>(face: &'a Face<'_>) -> impl FnMut(char, char, Option<char>) -> Option<(u16, u8)> + 'a {
    let (mut ff, mut fi, mut fl, mut ffi, mut ffl, mut tt) = (None, None, None, None, None, None);
    move |first, second, third| {
        let cached = match (first, second, third) {
            ('f', 'j', _) | ('f', 'f', Some('j')) => return latin_ligature(face, first, second, third),
            ('f', 'f', Some('i')) => &mut ffi, ('f', 'f', Some('l')) => &mut ffl,
            ('f', 'f', _) => &mut ff, ('f', 'i', _) => &mut fi, ('f', 'l', _) => &mut fl, ('t', 't', _) => &mut tt,
            _ => return None,
        };
        *cached.get_or_insert_with(|| latin_ligature(face, first, second, third))
    }
}

fn latin_ligature(face: &Face<'_>, leading: char, second: char, third: Option<char>) -> Option<(u16, u8)> {
    use ttf_parser::gsub::SubstitutionSubtable;
    let table = face.face.tables().gsub.as_ref()?;
    let script = table.scripts.find(ttf_parser::Tag::from_bytes(b"latn"))
        .or_else(|| table.scripts.find(ttf_parser::Tag::from_bytes(b"DFLT")))?;
    let first = GlyphId(face.glyph(leading));
    let next = GlyphId(face.glyph(second));
    let last = third.map(|ch| GlyphId(face.glyph(ch))).filter(|id| id.0 != 0);
    if first.0 == 0 || next.0 == 0 { return None; }
    for index in script.default_language?.feature_indices {
        let feature = table.features.get(index)?;
        if feature.tag != ttf_parser::Tag::from_bytes(b"liga") { continue; }
        for lookup in feature.lookup_indices {
            let subtables = table.lookups.get(lookup)?.subtables;
            for at in 0..subtables.len() {
                let Some(SubstitutionSubtable::Ligature(sub)) = subtables.get(at) else { continue };
                let Some(index) = sub.coverage.get(first) else { continue };
                // The table orders competing substitutions, including ff before or after ffi.
                for rule in sub.ligature_sets.get(index)? {
                    if rule.components.get(0) != Some(next) { continue; }
                    match rule.components.len() {
                        1 => return Some((rule.glyph.0, 2)),
                        2 if last.is_some() && rule.components.get(1) == last => return Some((rule.glyph.0, 3)),
                        _ => {}
                    }
                }
            }
        }
    }
    None
}

fn plain_slots(face: &Face<'_>, text: &str) -> usize {
    if text.is_ascii() { return text.len(); }
    text.chars().map(|ch| 1 + usize::from(face.expanded_accent(ch).is_some())).sum()
}

// Match host composition without changing source byte ranges. Remaining
// marks still go through GPOS, including mark-to-mark attachment.
fn plain_chars(face: &Face<'_>, text: &str, spans: &[Inline<'_>], join_pairs: bool) -> impl Iterator<Item = (usize, usize, char, Option<(u16, u8)>)> {
    let mut chars = text.char_indices();
    let mut deferred = None;
    let mut expanded = None;
    let mut last_pair = None;
    let mut ligature = latin_ligatures(face);
    let mut latin_word = None;
    core::iter::from_fn(move || {
        if let Some((start, mark)) = expanded.take() { return Some((start, chars.offset(), mark, None)); }
        let (start, mut ch) = chars.next()?;
        if let Some(above) = deferred.take() { return Some((start, chars.offset(), above, None)); }
        // Only the last glyph consumes the source scalar and its tracking.
        if let Some((base, mark)) = face.expanded_accent(ch) {
            expanded = Some((start, mark));
            return Some((start, start, base, None));
        }
        // Uncomposed lower marks precede upper accents, even when a font
        // substitutes its missing glyph. Both source slots occupy two bytes.
        if matches!(ch, '\u{300}'..='\u{314}')
            && let Some(below @ ('\u{316}'..='\u{319}' | '\u{31c}'..='\u{333}')) = chars.as_str().chars().next()
        {
            deferred = Some(ch);
            return Some((start, chars.offset(), below, None));
        }
        // Look through joiners without consuming the next glyph. A font
        // can choose ff even when a third letter is available.
        if join_pairs && spans.is_empty() && matches!(ch, 'f' | 't')
            && *latin_word.get_or_insert_with(|| !text.is_ascii() && joined_word(text))
        {
            let mut look = chars.clone();
            if let Some((_, next)) = look.find(|&(_, c)| c != '\u{200d}') {
                let mut pair = look.clone();
                let third = look.find(|&(_, c)| c != '\u{200d}').map(|(_, c)| c);
                if let Some((glyph, len)) = ligature(ch, next, third) {
                    if len == 3 { pair = look; }
                    let end = pair.offset();
                    while pair.as_str().starts_with('\u{200d}') { pair.next(); }
                    // Repeated blanks after an ordinary pair can still affect
                    // its line break. Keep those slots on the ordinary path.
                    if end > start + usize::from(len) || pair.offset() - end == '\u{200d}'.len_utf8()
                        || (pair.offset() > end && pair.as_str().is_empty()) {
                        chars = pair;
                        return Some((start, chars.offset(), ch, Some((glyph, len))));
                    }
                }
            }
        }
        if join_pairs && matches!(ch, 'f' | 't') && let Some(next) = chars.as_str().chars().next()
            && matches!((ch, next), ('f', 'f' | 'i' | 'l') | ('t', 't'))
            && spans.binary_search_by_key(&(start + 1), |span| span.end).is_err()
            && !chars.as_str().chars().nth(1).is_some_and(|c| matches!(c, '\u{300}'..='\u{36f}'))
        {
            let third = if next == 'f' && let Some(last @ ('i' | 'l')) = chars.as_str().chars().nth(1)
                && spans.binary_search_by_key(&(start + 2), |span| span.end).is_err()
                && !chars.as_str().chars().nth(2).is_some_and(|c| matches!(c, '\u{300}'..='\u{36f}'))
            { Some(last) } else { None };
            if let Some((glyph, len)) = ligature(ch, next, third) {
                chars.nth(usize::from(len - 2));
                return Some((start, chars.offset(), ch, Some((glyph, len))));
            }
        }
        if ch.is_ascii_alphabetic() && let Some(mark) = chars.as_str().chars().next() {
            // Class 202 precedes class 230 in canonical order. Both marks
            // occupy two bytes, so replay the upper mark in the second slot.
            if matches!(mark, '\u{300}'..='\u{314}')
                && let Some(below @ ('\u{327}' | '\u{328}')) = chars.as_str().chars().nth(1)
                && let Some(pair) = face.composed_pair(ch, below)
            {
                deferred = Some(mark);
                chars.next();
                ch = pair;
            } else if matches!(mark, '\u{300}'..='\u{36f}') {
                let pair = match last_pair {
                    Some((key, pair)) if key == (ch, mark) => pair,
                    _ => face.composed_pair(ch, mark),
                };
                last_pair = Some(((ch, mark), pair));
                if let Some(pair) = pair {
                    chars.next();
                    ch = pair;
                }
            }
        }
        Some((start, chars.offset(), ch, None))
    })
}

// A cached fi may have to split when a preceding f joins across a control.
// Preserve every other cached glyph, including expanded accents.
#[doc(hidden)]
#[inline(never)]
pub fn unjoined_ink<'a>(face: &Face<'_>, text: &str, glyphs: &'a [Placed], scratch: &mut Scratch<'a>) -> Result<&'a [Placed], Full> {
    let slots = plain_slots(face, text) - text.chars().filter(|&c| !plain_ink(c)).count();
    if slots == glyphs.len() { return Ok(glyphs); }
    let mut ink = ScratchVec::with_capacity(scratch, slots)?;
    let mut source = glyphs.iter();
    for (start, end, ch, pair) in plain_chars(face, text, &[], true) {
        if !plain_ink(ch) { continue; }
        let Some(&glyph) = source.next() else { return Ok(glyphs) };
        if pair.is_some() {
            for c in text[start..end].chars() { ink.push(scratch, Placed { glyph: face.glyph(c), ..glyph })?; }
        } else { ink.push(scratch, glyph)?; }
    }
    Ok(ink.into_slice())
}

// Count only marks left after the same composition used by plain_run.
#[doc(hidden)]
pub fn attached_marks(face: &Face<'_>, cluster: &str) -> usize {
    plain_chars(face, cluster, &[], false).skip(1).count()
}

// Directional controls and the non-joiner have no ink or advance.
fn directional_control(ch: char) -> bool {
    matches!(ch, '\u{61c}' | '\u{200c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Whether a scalar after plain composition takes a slot in the placed glyphs.
pub fn plain_ink(ch: char) -> bool {
    ch != ' ' && !ch.is_control() && !directional_control(ch)
}

/// A scalar walk cannot recover span colors when a font splits an accent.
#[doc(hidden)]
pub fn accent_cells(text: &str, glyphs: usize) -> bool {
    let mut ink = 0;
    for ch in text.chars() {
        if matches!(ch, '\u{300}'..='\u{36f}') { return true; }
        ink += usize::from(plain_ink(ch));
    }
    glyphs > ink
}

// HarfRust keeps a pictograph after ZWJ in the same shaping cluster even
// when editing sees a new grapheme. Test GB11 with a pictographic prefix
// so we use the editor's Unicode tables without copying them into the guest.
fn joined_picture(rest: &str) -> bool {
    let Some(ch) = rest.chars().next() else { return false };
    if ch.is_ascii() { return false; }
    const PREFIX: &str = "👩\u{200d}";
    let mut probe = [0; PREFIX.len() + 4];
    probe[..PREFIX.len()].copy_from_slice(PREFIX.as_bytes());
    let len = PREFIX.len() + ch.encode_utf8(&mut probe[PREFIX.len()..]).len();
    core::str::from_utf8(&probe[..len]).is_ok_and(|s| !inuit_core::edit::is_grapheme_boundary(s, PREFIX.len()))
}

// Runs of zero-width spaces or joiners can replay letter kerning.
// A ligature needs the host's cluster boundaries instead.
fn plain_blanks(face: &Face<'_>, mut text: &str, control: char) -> bool {
    // plain_chars has already consumed the joiners inside Latin ligatures.
    // An earlier substitution must not turn the final joiner into missing ink.
    if control == '\u{200d}' && text.ends_with(control) && joined_word(text) {
        return true;
    }
    // A hard break ends the cluster. If another row needs visual ordering,
    // only admit joiners that mixed-row replay can keep with their base.
    if control == '\u{200d}' && text.contains("\u{200d}\n") {
        // Mixed rows require one glyph per visible character. A ligature
        // or expansion anywhere in the field makes that replay unavailable.
        if text.as_bytes().contains(&0xd7) {
            return Levels::simple_rows(text) && !text.chars().any(|ch| face.expanded_accent(ch).is_some())
                && !plain_chars(face, text, &[], true).any(|(_, _, _, pair)| pair.is_some());
        }
        if text.char_indices().all(|(at, ch)| {
            let end = at + ch.len_utf8();
            if ch == control { return text[end..].starts_with('\n') || !inuit_core::edit::is_grapheme_boundary(text, end); }
            ch.is_ascii() || !directional_control(ch) && !starts_right(&text[at..end])
        }) { return true; }
    }
    // Mixed-direction replay resolves joiners together with its visual runs.
    if control == '\u{200d}' && text.chars().any(|c| matches!(c, 'א'..='ת') || directional_control(c)) {
        return false;
    }
    let mut ligature = latin_ligatures(face);
    while let Some((before, rest)) = text.split_once(control) {
        let repeated = rest.starts_with(control);
        if control == '\u{200b}' && !before.is_ascii() { return false; }
        text = rest.trim_start_matches(control);
        if control == '\u{200b}' {
            // Marks after a zero-width space do not give the space an advance.
            text = text.trim_start_matches(|c| matches!(c, '\u{300}'..='\u{36f}') && face.is_mark(face.glyph(c)));
        }
        // The separator and its joiners share a grapheme, even at a wrap.
        if control == '\u{200d}' && before.ends_with([' ', '-']) && text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        if control == '\u{200d}' && !repeated {
            // Punctuation can introduce a soft break. A preceding ligature
            // already divides its tracking among several source letters.
            if before.as_bytes().last().is_some_and(|a| a.is_ascii() && !a.is_ascii_alphabetic())
                || text.as_bytes().first().is_some_and(|b| b.is_ascii() && !b.is_ascii_alphabetic())
                || matches!(before.as_bytes(), [.., a, b] if a.is_ascii() && b.is_ascii() && ligature(*a as char, *b as char, None).is_some()) {
                return false;
            }
        }
        if let (Some(&a), Some(&b)) = (before.as_bytes().last(), text.as_bytes().first())
            && a.is_ascii() && b.is_ascii()
            && (ligature(a as char, b as char, text.as_bytes().get(1).copied().map(char::from)).is_some()
                || repeated && !(a.is_ascii_alphabetic() && b.is_ascii_alphabetic())
                    && face.kerning(face.glyph(a as char), face.glyph(b as char)) != 0.) {
            return false;
        }
    }
    control == '\u{200d}' || text.is_ascii()
}

// Only a variable single-face paragraph with overrides needs another reader.
// Keep that copy off the stack of ordinary text and fields.
#[inline(never)]
fn varied_run<'a>(
    face: &Face<'_>, text: &str, px: f32, spacing: f32, spans: &[Inline<'_>], sizes: &mut [f32], advances: &mut [f32], join_pairs: bool, scratch: &mut Scratch<'a>,
) -> Result<(ScratchVec<'a, Shaped>, bool), Full> {
    plain_run(face, &[], text, px, spacing, spans, sizes, advances, join_pairs, scratch, Some(&mut face.face.clone()))
}

fn plain_run<'a>(
    face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, px: f32, spacing: f32, spans: &[Inline<'_>], sizes: &mut [f32], advances: &mut [f32], join_pairs: bool, scratch: &mut Scratch<'a>,
    mut reader: Option<&mut ttf_parser::Face<'_>>,
) -> Result<(ScratchVec<'a, Shaped>, bool), Full> {
    let mut joined_edges = false;
    // A space moves the pen by the width of the space glyph, as every other
    // character does.
    let space_glyph = face.glyph(' ');
    let mut shaped = ScratchVec::<Shaped>::with_capacity(scratch, plain_slots(face, text))?;
    // Wrapping needs cluster boundaries even without tracking or spans.
    let check_boundaries = !text.is_ascii() && !Levels::simple_label(text);
    let mut join = true;
    let mut runs = spans.iter().peekable();
    let mut boundary = true;
    let mut axes = face.axes;
    let mut levels = (!spans.is_empty() && !text.is_ascii() && text.chars().any(|c| matches!(c, 'א'..='ת')))
        .then(|| Levels::new(text, starts_right(text)));
    // The byte classifier distinguishes letters only in the replay alphabet.
    // Other Hebrew characters can share the same UTF-8 lead byte.
    let resolve_script = levels.is_some() && (!check_boundaries || Levels::marked_link(face, text));
    let mut previous = (0, false);
    let mut latin_base = None;
    let mut marked_word = None;
    let mut last_pair = None;
    let mut blank_slots = None;
    let mut joiner_slots = None;
    let mut gap_base = None;
    for (start, end, ch, pair) in plain_chars(face, text, spans, join_pairs) {
        if boundary {
            while runs.next_if(|s| s.end <= start).is_some() { join = false; }
            if (start == 0 || !join) && let Some(font) = reader.as_deref_mut() && let Some(span) = runs.peek() {
                let _ = font.set_variation(WEIGHT, f32::from(span.font_weight));
                if axes != span.axes { Face::set_axes(font, axes, span.axes); }
                axes = span.axes;
            }
        }
        boundary = start != end && (!check_boundaries || inuit_core::edit::is_grapheme_boundary(text, end));
        if directional_control(ch) {
            latin_base = None;
            // An RTL mark splits the host's Latin shaping run without adding ink.
            if !spans.is_empty() && ch == '\u{200f}' { join = false; }
            continue;
        }
        let px = if sizes.is_empty() { px } else {
            let size = runs.peek().map_or(px, |s| s.font_size);
            sizes[shaped.len()] = size;
            size
        };
        let newline = ch == '\n';
        let tab = ch == '\t';
        let space = ch == ' ' || tab;
        let control = ch.is_control() && !newline && !space;
        // A joiner at a cluster boundary still needs a blank glyph slot.
        let joiner = ch == '\u{200d}' && (!boundary || spans.is_empty() && fallbacks.is_empty()
            && *joiner_slots.get_or_insert_with(|| plain_blanks(face, text, ch))) || ch == '\u{fe0f}';
        if boundary && ch == '\u{200d}' && joiner && joined_picture(&text[end..]) { boundary = false; }
        let gap = ch == '\u{200b}' && spans.is_empty()
            && *blank_slots.get_or_insert_with(|| plain_blanks(face, text, ch));
        if gap && text[end..].starts_with(|c| matches!(c, '\u{300}'..='\u{36f}')) { boundary = false; }
        let blank = joiner || gap;
        let mut glyph = if newline || control { 0 } else if space || blank { space_glyph } else { pair.map_or_else(|| face.glyph(ch), |p| p.0) };
        if matches!(ch, 'i' | 'j') && glyph != 0
            && let Some(accent @ '\u{300}'..='\u{36f}') = text[end..].chars().next()
            && let next = face.glyph(accent) && next != 0
            && let Some(id) = contextual_glyph(face, &[], GlyphId(glyph), Some(GlyphId(next)), b"ccmp")
            && id != 0 && id < face.face.number_of_glyphs() {
            glyph = id;
        }
        let previous_base = latin_base;
        if !matches!(ch, '\u{300}'..='\u{36f}') {
            latin_base = (glyph != 0 && (start == end || matches!(ch, '-' | '/') || text.as_bytes().get(start).is_some_and(u8::is_ascii_alphabetic))).then_some(shaped.len());
        } else if glyph == 0 {
            latin_base = None;
        } else if let Some(cluster @ [base, ..]) = latin_base.and_then(|at| shaped.as_slice().get(at..)) {
            // Within one face the first mark depends only on the base and
            // mark IDs. Stacked rules can inspect the whole preceding cluster.
            let key = (base.glyph, glyph);
            if cluster.len() == 1 && let Some((previous, id)) = last_pair && previous == key {
                glyph = id;
            } else {
                if let Some(id) = contextual_glyph(face, cluster, GlyphId(glyph), None, b"ccmp")
                    && id != 0 && id < face.face.number_of_glyphs() && face.advance(id) == 0. {
                    glyph = id;
                }
                if cluster.len() == 1 { last_pair = Some((key, glyph)); }
            }
        }
        let mut source = face;
        let mut fallback = 0;
        if glyph == 0 && !ch.is_control() {
            for (slot, candidate) in (1..=u16::MAX).zip(fallbacks) {
                glyph = candidate.glyph(ch);
                if glyph != 0 {
                    source = candidate;
                    fallback = slot;
                    break;
                }
            }
        }
        // Shaped spans use the font's glyph classes when present. Plain
        // measurements keep missing nonspacing marks at the insertion point.
        static MARKS: &[u32] = include!(concat!(env!("OUT_DIR"), "/marks.rs"));
        let missing_mark = glyph == 0 && !ch.is_ascii() && MARKS.partition_point(|&at| at <= ch as u32) % 2 == 1
            && (spans.is_empty() || !source.face.tables().gdef.is_some_and(|g| g.has_glyph_classes()));
        let advance = if newline || control || missing_mark || blank
            || (matches!(ch, '\u{300}'..='\u{36f}') && glyph != 0 && source.is_mark(glyph)) {
            0.0
        } else {
            let units = reader.as_deref().unwrap_or(&source.face).glyph_hor_advance(GlyphId(glyph)).unwrap_or_default();
            let em = f32::from(units) * source.per_unit;
            if tab { em * 4.0 * px } else { em * px }
        };
        if let Some(slot) = advances.get_mut(shaped.len()) { *slot = advance; }
        // A pair adjustment cannot cross a directional or script boundary.
        if let Some(levels) = &mut levels {
            let current = if resolve_script {
                levels.inline_at(start, runs.peek().map_or(text.len(), |s| s.end))
            } else { (levels.at(start), false) };
            join &= previous == current;
            previous = current;
        }
        // The host shapes a tab as its own control run, not as a kerned space.
        if join && !tab && !blank && let Some(before) = shaped.as_mut_slice().last_mut()
            && before.fallback == fallback && before.glyph != 0 && glyph != 0
        {
            let kerning = if let Some(font) = reader.as_deref() {
                source.kerning.adjustment(font, GlyphId(before.glyph), GlyphId(glyph)) as f32 * source.per_unit
            } else { source.kerning(before.glyph, glyph) };
            if kerning != 0. && (!previous.1 || source.hebrew_kerning()) { before.advance += kerning * px; }
            // Only IgnoreMarks lookups can see the preceding base through a mark.
            // Keep its adjustment out of both the mark advance and the
            // ordinary pair cache, which also includes adjacent-only rules.
            if fallback == 0 && !matches!(ch, '\u{300}'..='\u{36f}')
                && let Some(gpos) = face.kerning.gpos
                // A joiner interrupts mark attachment. Recover the base only
                // for kerning in a plain Latin word, never across a ligature.
                && let Some(at) = previous_base.or_else(|| {
                    if !check_boundaries || !spans.is_empty() || !ch.is_ascii_alphabetic() { return None; }
                    let head = &text[..start];
                    let unmarked = head.trim_end_matches(|c| matches!(c, '\u{300}'..='\u{36f}'));
                    if head.len() == unmarked.len() || !unmarked.ends_with('\u{200d}') { return None; }
                    if !*marked_word.get_or_insert_with(|| text.chars()
                        .all(|c| c.is_ascii_alphabetic() || matches!(c, '\u{200d}' | '\u{300}'..='\u{36f}'))
                        || joined_accent(text, face)) { return None; }
                    let letters = unmarked.trim_end_matches('\u{200d}');
                    let base = letters.chars().next_back()?;
                    if !base.is_ascii_alphabetic() || latin_ligatures(face)(base, ch, text[end..].chars().next()).is_some() { return None; }
                    shaped.len().checked_sub(head[letters.len()..].chars().count() + 1)
                }) && at + 1 < shaped.len()
                && shaped.as_slice()[at + 1..].iter().all(|m| m.fallback == 0 && (m.control || face.is_mark(m.glyph)))
            {
                let font = reader.as_deref().unwrap_or(&face.face);
                let cluster = &mut shaped.as_mut_slice()[at..];
                let units = gpos_adjustment(font, &gpos, GlyphId(cluster[0].glyph), GlyphId(glyph), true).unwrap_or(0);
                if units != 0 {
                    cluster[0].advance += units as f32 * face.per_unit * px;
                    let (last, rest) = cluster.split_last_mut().unwrap();
                    for item in rest { item.after = BreakAfter::InsideCluster; }
                    last.after = BreakAfter::KernedMark;
                }
            }
        }
        if gap || ch == '\u{200d}' && joiner {
            let previous = text.as_bytes()[..start].last();
            let separator = joiner && matches!(previous, Some(b' ' | b'-'));
            joined_edges |= separator;
            if separator || previous.is_some_and(u8::is_ascii_alphabetic) {
                gap_base = Some(shaped.len() - 1);
            }
        } else if !(blank_slots == Some(true) && matches!(ch, '\u{300}'..='\u{36f}'))
            && let Some(at) = gap_base.take() && ch.is_ascii_alphabetic() && fallback == 0
            && let [base, spaces @ .., last] = &mut shaped.as_mut_slice()[at..]
            && base.fallback == 0 && last.after == BreakAfter::Normal
            && (last.control || base.after == BreakAfter::Normal) {
            // Only IgnoreMarks pair lookups see through the accent.
            let marked = last.glyph != space_glyph && !last.control;
            let adjustment = if marked {
                face.kerning.gpos.and_then(|gpos| gpos_adjustment(&face.face, &gpos, GlyphId(base.glyph), GlyphId(glyph), true))
                    .unwrap_or(0) as f32 * face.per_unit
            } else { face.kerning(base.glyph, glyph) };
            // A base attachment also makes breaks through the blanks unsafe,
            // even when the font does not kern across marks.
            if adjustment != 0. || marked && face.mark_offset(&face.face, base.glyph, last.glyph, false, PositioningScript::Latin).is_some() {
                base.advance += adjustment * px;
                if last.control {
                    last.after = BreakAfter::KernedMark;
                } else {
                    // HarfRust's set_glyph_flags leaves spans longer than 255
                    // glyphs safe to break. Count the pair and intervening
                    // blanks; a final mark can flag its own base attachment.
                    let blanks = if marked { spaces.iter().take_while(|g| g.glyph == space_glyph).count() }
                        else { spaces.len() + 1 };
                    let stable = blanks + 2 > 255;
                    let edge = if stable { BreakAfter::StableGap } else { BreakAfter::KernedZeroWidthSpace };
                    if stable { base.after = BreakAfter::StablePair; }
                    for gap in spaces {
                        gap.after = if gap.after.inside() { BreakAfter::InsideKernedGap } else { edge };
                    }
                    last.after = edge;
                }
            }
        }
        join = !tab && !blank;
        // A quote, a comma, a colon, a hyphen or a slash ends a piece of a long
        // word, so a line may break there.
        let after = if !boundary { BreakAfter::InsideCluster }
            else if pair.is_some_and(|(_, len)| end - start > usize::from(len)) {
                joined_edges = true;
                BreakAfter::JoinedLigature
            }
            else if matches!(ch, '"' | ',' | ':' | '-' | '/') { BreakAfter::Soft }
            else { BreakAfter::Normal };
        let spacing = if boundary { runs.peek().map_or(spacing, |s| s.letter_spacing) } else { 0. };
        shaped.push(scratch, Shaped { glyph, fallback, advance, spacing, space, control: control || joiner, after, newline, ..Shaped::default() })?;
    }
    Ok((shaped, joined_edges))
}

/// The guest caches only ink. Replay the same breaks for fields and focused links,
/// including spaces and tabs that have no placed glyph.
pub fn plain_cells<'a>(face: &Face<'_>, text: &str, style: &Style, room: f32, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    plain_inline_cells(face, text, style, &[], room, scratch)
}

/// Replay unclamped mixed rows with one cell per scalar. Only the row and
/// source limits survive: layout supplies the visual positions afterwards.
#[doc(hidden)]
pub fn plain_cell_buffer<'a>(face: &Face<'_>, text: &str, style: &Style, height: f32, room: f32, scratch: &mut Scratch<'a>) -> Result<ScratchVec<'a, Cell>, Full> {
    let count = plain_slots(face, text);
    let storage = scratch.alloc(count.saturating_mul(size_of::<Cell>()), align_of::<Cell>())?;
    // Shaping borrows the cell storage. Keep just the row transitions until
    // we can overwrite it. A 64 KiB frame of cells needs no extra scratch.
    let mut local = [0u8; 256];
    let mut temp = scratch.temporary();
    let breaks = if count <= local.len() * 8 { &mut local[..] } else { temp.filled(count.div_ceil(8), 0u8)? };
    let (pens, _) = plain_pens(face, text, style, &[], room, &mut Scratch::new(storage))?;
    let len = pens.len();
    let mut previous = 0;
    for (i, (_, _, row)) in pens.enumerate() {
        if row != previous && let Some(byte) = breaks.get_mut(i / 8) { *byte |= 1 << (i % 8); }
        previous = row;
    }
    let mut row = 0;
    let pens = breaks.iter().flat_map(|&byte| (0..8).map(move |bit| (byte >> bit) & 1)).take(len).map(|start| {
        row += u32::from(start);
        (0., 0., row)
    });
    replay_cells(face, text, &[], style, height, pens, count, None, &mut Scratch::new(storage))
}

#[doc(hidden)]
pub fn plain_inline_cells<'a>(face: &Face<'_>, text: &str, style: &Style, spans: &[Inline<'_>], room: f32, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    Ok(span_cells(face, text, style, spans, room, scratch, false)?.into_slice())
}

// A synthetic span supplies glyph classes, not a minimum line height.
#[doc(hidden)]
pub fn accent_field_cells<'a>(face: &Face<'_>, text: &str, style: &Style, span: &Inline<'_>, room: f32, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    Ok(span_cells(face, text, style, core::slice::from_ref(span), room, scratch, true)?.into_slice())
}

fn span_cells<'a>(face: &Face<'_>, text: &str, style: &Style, spans: &[Inline<'_>], room: f32, scratch: &mut Scratch<'a>, field: bool) -> Result<ScratchVec<'a, Cell>, Full> {
    let styled = face.varied(style.font_weight, style.axes);
    let face = styled.as_ref().unwrap_or(face);
    let height = row_height(face.line_height() * style.font_size, style.line_height, if field { &[] } else { spans });
    // Clamping can hide nearly the entire paragraph. Reserve only visible cells.
    if style.line_clamp != 0 {
        let (pens, marker) = plain_pens(face, text, style, spans, room, scratch)?;
        let mut visible = 0..pens.len();
        let count = plain_chars(face, text, spans, true)
            .take_while(|&(_, _, ch, _)| directional_control(ch) || visible.next().is_some())
            .map(|(_, _, _, ligature)| ligature.map_or(1, |(_, len)| usize::from(len))).sum();
        return replay_cells(face, text, spans, style, height, pens, count, marker, scratch);
    }

    // The final cells can lend their storage to shaping. Only the two edges
    // and row of each scalar need to survive until we overwrite that storage.
    const { assert!(size_of::<Cell>() >= size_of::<Shaped>() + 2 * size_of::<f32>() && align_of::<Cell>() >= align_of::<Shaped>()); }
    let count = plain_slots(face, text);
    let storage = scratch.alloc(count.saturating_mul(size_of::<Cell>()), align_of::<Cell>())?;
    let mut pens = ScratchVec::with_capacity(scratch, count)?;
    for pen in plain_pens(face, text, style, spans, room, &mut Scratch::new(storage))?.0 {
        pens.push(scratch, pen)?;
    }
    replay_cells(face, text, spans, style, height, pens.as_slice().iter().copied(), count, None, &mut Scratch::new(storage))
}

#[derive(Clone, Copy)]
struct Marker {
    left: f32,
    width: f32,
    glyphs: usize,
    glyph: u16,
    step: f32,
}

impl Marker {
    fn for_clamp(clamp: u32, face: &Face<'_>, px: f32, spacing: f32) -> Option<(u32, Self)> {
        let last_line = clamp.checked_sub(1)?;
        let ellipsis = face.glyph('…');
        let (glyph, glyphs) = if ellipsis == 0 { (face.glyph('.'), 3) } else { (ellipsis, 1) };
        let advance = face.advance(glyph) * px;
        let step = if glyphs == 1 { advance } else { advance + face.kerning(glyph, glyph) * px + spacing };
        Some((last_line, Self { left: 0., width: advance + (glyphs - 1) as f32 * step, glyphs, glyph, step }))
    }
}

// Inline rows treat a requested height as a minimum, even when all spans
// share one size and need no per-cluster size table.
fn row_height(natural: f32, requested: Option<f32>, spans: &[Inline<'_>]) -> f32 {
    if spans.is_empty() { requested.unwrap_or(natural) } else { requested.unwrap_or(0.).max(natural) }
}

fn replay_cells<'a>(face: &Face<'_>, text: &str, spans: &[Inline<'_>], style: &Style, height: f32,
    mut pens: impl Iterator<Item = (f32, f32, u32)>, count: usize, marker: Option<Marker>, scratch: &mut Scratch<'a>,
) -> Result<ScratchVec<'a, Cell>, Full> {
    let mut cells = ScratchVec::<Cell>::with_capacity(scratch, count + usize::from(marker.is_some()))?;
    let mut span = 0;
    let mut glyph_end = 0;
    let mut stop = (0., 0., 0);
    let mut joined = false;
    let mut joiner_slots = None;
    let mut picture_start = None;
    let mut control_marks = None;
    let mut blank_slots = None;
    for (start, end, ch, pair) in plain_chars(face, text, spans, true) {
        // Restore the original byte range without consuming ink or a tracking gap.
        let (left, right, line) = if directional_control(ch) {
            if ch == '\u{200f}' && spans.is_empty() && text.as_bytes()[..start].last().is_some_and(u8::is_ascii_alphabetic) {
                let rest = text[end..].trim_start_matches(|c| matches!(c, '\u{300}'..='\u{36f}'));
                let limit = text.len() - rest.len();
                if limit > end && rest.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                    && text[end..limit].chars().all(|c| face.glyph(c) != 0) {
                    control_marks = Some((start, end, limit, Some(glyph_end)));
                    continue;
                }
            }
            stop
        } else {
            let Some(pen) = pens.next() else { break };
            pen
        };
        stop = if ch == '\n' { (0., 0., line + 1) } else { (right, right, line) };
        if plain_ink(ch) { glyph_end += 1; }
        if ch == '\u{200b}' && spans.is_empty() && text[end..].starts_with(|c| matches!(c, '\u{300}'..='\u{36f}'))
            && *blank_slots.get_or_insert_with(|| plain_blanks(face, text, ch)) {
            let rest = text[end..].trim_start_matches(|c| matches!(c, '\u{300}'..='\u{36f}'));
            control_marks = Some((start, end, text.len() - rest.len(), None));
            continue;
        }
        if let Some((control, accents, limit, rtl_end)) = control_marks {
            // The control and accent share one tracking interval, reversed
            // for an RTL mark. Only the final accent carries the spacing.
            if end < limit { continue; }
            control_marks = None;
            let top = line as f32 * height;
            let (from, to) = if rtl_end.is_some() { (right, left) } else { (left, right) };
            let middle = left + (right - left) * 0.5;
            let mark = Cell { start: control, end: accents, top, bottom: top + height,
                left: from, right: middle, level: 0, span, glyph_end: rtl_end.unwrap_or(glyph_end) };
            cells.push(scratch, mark)?;
            cells.push(scratch, Cell { start: accents, end, left: middle, right: to, glyph_end, ..mark })?;
            continue;
        }
        // An internal joiner and its continuation share the preceding insertion point.
        let continuation = joined;
        joined = ch == '\u{200d}' && !inuit_core::edit::is_grapheme_boundary(text, end);
        let blank_joiner = ch == '\u{200d}' && !joined && spans.is_empty()
            && *joiner_slots.get_or_insert_with(|| plain_blanks(face, text, ch));
        // A final non-joiner or one carrying mapped marks has no separate
        // insertion point. A missing accent may still need its own advance.
        let non_joiner = ch == '\u{200c}' && spans.is_empty() && (end == text.len() || {
            let mut marks = text[end..].chars().take_while(|c| matches!(c, '\u{300}'..='\u{36f}')).peekable();
            marks.peek().is_some() && marks.all(|c| face.is_mark(face.glyph(c)))
        });
        if let Some(base) = cells.as_mut_slice().last_mut()
            && (continuation || ((joined || blank_joiner || non_joiner
                || matches!(ch, '\u{fe0f}' | '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f3fb}'..='\u{1f3ff}'))
                && !inuit_core::edit::is_grapheme_boundary(text, start))
                || (matches!(ch, '\u{300}'..='\u{36f}') && (base.start == start
                    || (!spans.is_empty() && !inuit_core::edit::is_grapheme_boundary(text, start))))) {
            base.end = end;
            base.glyph_end = glyph_end;
            base.right = right;
        } else {
            let top = line as f32 * height;
            while spans.get(span).is_some_and(|s| s.end <= start) { span += 1; }
            let cell = Cell { start, end, top, bottom: top + height, left, right, level: 0, span, glyph_end };
            if let Some((_, letters)) = pair {
                // The host divides the cluster, including its tracking gap, among its letters.
                let edge = |i| left + (right - left) * i as f32 / letters as f32;
                let mut at = start;
                for i in 0..letters {
                    let next = end - text[at + 1..end].trim_start_matches('\u{200d}').len();
                    cells.push(scratch, Cell { start: at, end: next, left: edge(i), right: edge(i + 1), ..cell })?;
                    at = next;
                }
            } else {
                cells.push(scratch, cell)?;
            }
        }
        if blank_joiner && joined_picture(&text[end..]) {
            picture_start.get_or_insert(cells.len() - 1);
        } else if let Some(first) = picture_start && inuit_core::edit::is_grapheme_boundary(text, end) {
            let cluster = &mut cells.as_mut_slice()[first..];
            let origin = cluster[0].left;
            let count = cluster.len() as f32;
            for (i, cell) in cluster.iter_mut().enumerate() {
                cell.left = origin + (right - origin) * i as f32 / count;
                cell.right = origin + (right - origin) * (i + 1) as f32 / count;
                cell.glyph_end = glyph_end;
            }
            picture_start = None;
        }
    }
    if let Some(Marker { left, width, glyphs, .. }) = marker {
        // The marker takes the paragraph colour and belongs to no link.
        let top = (style.line_clamp - 1) as f32 * height;
        stop_links_at_marker(cells.as_mut_slice(), top, left);
        cells.push(scratch, Cell { start: text.len(), end: text.len(), top, bottom: top + height,
            left, right: left + width, level: 0, span: spans.len(), glyph_end: glyph_end + glyphs })?;
    }
    inline_rows(face, style, spans, cells.as_mut_slice());
    Ok(cells)
}

// Negative tracking on zero-width controls can pull the marker back over
// earlier links. Clip the hit and focus bounds without moving the ink.
#[doc(hidden)]
pub fn stop_links_at_marker(cells: &mut [Cell], top: f32, left: f32) {
    for cell in cells.iter_mut().rev().take_while(|cell| cell.top == top) {
        cell.left = cell.left.min(left);
        cell.right = cell.right.min(left);
    }
}

#[doc(hidden)]
pub fn inline_rows(face: &Face<'_>, style: &Style, spans: &[Inline<'_>], cells: &mut [Cell]) {
    if spans.iter().all(|s| s.font_size == style.font_size) { return; }
    let mut top = 0.;
    for row in cells.chunk_by_mut(|a, b| a.top == b.top) {
        let em = row.iter().filter_map(|c| spans.get(c.span)).map(|s| s.font_size).reduce(f32::max)
            .unwrap_or(style.font_size);
        let (_, bottom) = inuit_inaug::inline_row_of(top, em, face.line_height(), face.ascent(), style.line_height.unwrap_or(0.));
        for cell in row {
            cell.top = top;
            cell.bottom = bottom;
        }
        top = bottom;
    }
}

fn plain_pens<'a, 'f>(face: &'f Face<'f>, text: &str, style: &Style, spans: &[Inline<'_>], room: f32, scratch: &mut Scratch<'a>)
    -> Result<(impl ExactSizeIterator<Item = (f32, f32, u32)> + use<'a, 'f>, Option<Marker>), Full> {
    let px = style.font_size;
    let sizes = if spans.iter().any(|s| s.font_size != px) { scratch.filled(plain_slots(face, text), px)? } else { &mut [][..] };
    let varied = spans.iter().any(|s| face.overrides(s));
    let advances = if varied { scratch.filled(plain_slots(face, text), 0.)? } else { &mut [][..] };
    let (mut shaped, joined_edges) = if varied {
        varied_run(face, text, px, style.letter_spacing, spans, sizes, advances, true, scratch)?
    } else {
        plain_run(face, &[], text, px, style.letter_spacing, spans, sizes, &mut [], true, scratch, None)?
    };
    let clamp = Marker::for_clamp(style.line_clamp, face, px, style.letter_spacing);
    let broken = break_lines(room, clamp, &mut shaped,
        &mut |i, item| unkerned(face, px, item, i, sizes, advances));
    let restore_edges = !spans.is_empty() || (broken.line > 0 && joined_edges);
    // When even the marker cannot fit, the host replays leading spaces
    // from the empty field's origin, including their tracking.
    let mut count = broken.visible;
    if spans.is_empty() && style.line_clamp == 1 && count == 0 && broken.suffix.is_none() && text.starts_with(' ') {
        count = text.bytes().take_while(|&b| b == b' ').count();
        let step = face.advance(face.glyph(' ')) * px + style.letter_spacing;
        let mut x = 0.;
        for item in &mut shaped.as_mut_slice()[..count] {
            item.x = x;
            item.advance = step;
            x += step;
        }
    }
    let visible = &shaped.into_slice()[..count];
    let pens = visible.iter().enumerate().map(move |(i, item)| {
        let right = visible.get(i + 1).filter(|next| next.line == item.line)
            .map_or_else(|| match broken.suffix {
                Some(marker) if item.line == broken.line => marker.left,
                // The nominal blank width only decides whether the pair fits.
                // After a wrap the gap ends at the restored pen, even if the
                // next row contains only the ellipsis.
                _ if item.after == BreakAfter::KernedZeroWidthSpace => item.x,
                _ if (restore_edges || i + 1 == visible.len()) && item.line < broken.line && !item.space && !item.newline =>
                    item.x + unkerned(face, px, item, i, sizes, advances),
                _ => item.x + item.advance,
            }, |next| next.x);
        (item.x, right, item.line)
    });
    // The field stops at the marker's edge, but only inline replay needs
    // a cell for the marker itself.
    Ok((pens, broken.suffix.filter(|_| !spans.is_empty())))
}

fn unkerned(face: &Face<'_>, px: f32, last: &Shaped, i: usize, sizes: &[f32], advances: &[f32]) -> f32 {
    advances.get(i).copied().unwrap_or_else(|| {
        // At an unsafe break the host checks the blank's nominal width
        // before reshaping the row without the pair adjustment.
        if last.after == BreakAfter::StablePair { last.advance }
        else if last.advance == 0. && last.after != BreakAfter::KernedZeroWidthSpace { 0. }
        else { face.advance(last.glyph) * sizes.get(i).copied().unwrap_or(px) }
    })
}

fn plain_lines<'a>(
    face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, px: f32, spacing: f32, max_width: f32,
    height: Option<f32>, clamp: u32, scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    plain_spans(face, fallbacks, text, px, spacing, max_width, height, clamp, &[], scratch, false)
}

fn plain_spans<'a>(
    face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, px: f32, spacing: f32, max_width: f32,
    height: Option<f32>, clamp: u32, spans: &[Inline<'_>], scratch: &mut Scratch<'a>, field: bool,
) -> Result<TextLayout<'a>, Full> {
    let rtl_inline = !spans.is_empty() && starts_right(text);
    let rtl_pairs = rtl_inline && has_latin_pair(text)
        && (Levels::simple_label(text) || Levels::marked_link(face, text));
    // The host shapes each span before wrapping, even when separate letters
    // would fit on one line and the ligature needs another.
    // Only mixed-size labels need a size per cluster after wrapping. Keep
    // ordinary text and fields at their existing scratch cost.
    let sizes = if spans.iter().any(|s| s.font_size != px) {
        scratch.filled(plain_slots(face, text), px)?
    } else { &mut [][..] };
    // A wrap or ellipsis drops the last pair adjustment. Keep the original
    // advances only when the parent face cannot reproduce them.
    let advances = if spans.iter().any(|s| face.overrides(s)) {
        scratch.filled(plain_slots(face, text), 0.)?
    } else { &mut [][..] };
    let join_pairs = !rtl_inline || rtl_pairs;
    let (mut shaped, _) = if advances.is_empty() {
        plain_run(face, fallbacks, text, px, spacing, spans, sizes, advances, join_pairs, scratch, None)?
    } else {
        varied_run(face, text, px, spacing, spans, sizes, advances, join_pairs, scratch)?
    };
    let clamp = Marker::for_clamp(clamp, face, px, spacing);
    let broken = break_lines(max_width, clamp, &mut shaped, &mut |i, item| {
        if item.fallback == 0 { unkerned(face, px, item, i, sizes, advances) }
        else if item.advance == 0. { 0. }
        else { fallbacks[usize::from(item.fallback - 1)].advance(item.glyph) * px }
    });
    let Broken { mut widest, min_width, line, visible, suffix } = broken;
    let natural = face.line_height() * px;
    let line_height = row_height(natural, height, if field { &[] } else { spans });
    let ascent = face.ascent() * px + (line_height - natural) * 0.5;
    let mut glyphs = ScratchVec::<Placed>::with_capacity(scratch, visible + suffix.map_or(0, |s| s.glyphs))?;
    let mut base: Option<Placed> = None;
    let mut mark: Option<Placed> = None;
    let mut blank_glyph = None;
    let mut gap_script = None;
    let mut gap_span = (0, None, None);
    let mut stack = None;
    let mut run = None;
    let kept = &shaped.as_slice()[..visible];
    // A wrapped pair no longer kerns across the break. Measure the last
    // ink on each line without its old neighbour or any trailing spaces.
    if line != 0 && !spans.is_empty() && suffix.is_none() {
        widest = 0.;
        let mut first = 0;
        for row in kept.chunk_by(|a, b| a.line == b.line) {
            if let Some(i) = row.iter().rposition(|g| !g.space && !g.newline) {
                let last = row[i];
                let advance = unkerned(face, px, &last, first + i, sizes, advances);
                widest = widest.max(last.x + advance);
            }
            first += row.len();
        }
    }
    let mut total = (line + 1) as f32 * line_height;
    let mut baseline = line as f32 * line_height + ascent;
    let mut row_end = 0;
    let mut sources = plain_chars(face, text, spans, join_pairs).filter(|&(_, _, ch, _)| !directional_control(ch)).enumerate();
    for (i, item) in kept.iter().enumerate() {
        let px = if sizes.is_empty() {
            baseline = item.line as f32 * line_height + ascent;
            px
        } else {
            if i == row_end {
                if i == 0 { total = 0.; }
                while row_end < visible && kept[row_end].line == item.line { row_end += 1; }
                let em = sizes[i..row_end].iter().copied().fold(0., f32::max);
                (baseline, total) = inuit_inaug::inline_row_of(total, em, face.line_height(), face.ascent(), height.unwrap_or(0.));
            }
            sizes[i]
        };
        if run != Some((item.line, item.fallback)) || item.space || item.newline || item.glyph == 0 {
            base = None;
            mark = None;
            gap_script = None;
        }
        if item.space || item.newline || (item.control && item.glyph == 0) { continue; }
        run = Some((item.line, item.fallback));
        let mut placed = Placed { glyph: item.glyph, fallback: item.fallback, x: item.x, baseline };
        // Move only the ink after wrapping. Cells keep their insertion points.
        if item.advance == 0. && item.glyph == *blank_glyph.get_or_insert_with(|| face.glyph(' ')) && !item.control {
            // Attachment crosses the invisible space, but its cluster starts
            // after the previous tracking interval.
            if let Some(parent) = &mut base {
                parent.x += kept[i - 1].spacing;
            } else if mark.is_some() {
                // Replay only an isolated stack. A neighbouring neutral can
                // inherit a script across a safe break or lose it at an unsafe one.
                let script = gap_script.get_or_insert_with(|| {
                    // Find the neighbours once per stack, not once per row.
                    // Only the following letter's line test depends on the wrap.
                    if i >= gap_span.0 {
                        let (_, (start, end, ..)) = sources.find(|&(index, _)| index == i)?;
                        let accent = |c| matches!(c, '\u{200b}' | '\u{300}'..='\u{36f}');
                        let before = text[..start].trim_end_matches(accent).as_bytes().last();
                        // Each gap and mark occupies one slot; stop before any ligature.
                        let after = text[end..].chars().enumerate().find(|&(_, c)| !accent(c));
                        gap_span = (after.map_or(visible, |(n, _)| i + 1 + n), before, after.map(|(_, c)| c));
                    }
                    let (next, before, after) = gap_span;
                    use inuit_inaug::GapScript;
                    let same_row = kept.get(next).is_some_and(|g| g.line == item.line);
                    match inuit_inaug::gap_script_of(before, after, same_row) {
                        GapScript::Latin => Some(PositioningScript::Latin),
                        GapScript::Common => Some(PositioningScript::Common),
                        GapScript::CheckFeatures if item.fallback == 0 => {
                            let gpos = face.kerning.gpos.as_ref()?;
                            let common = positioning_language(gpos, PositioningScript::Common)?;
                            let latin = positioning_language(gpos, PositioningScript::Latin)?;
                            common.feature_indices.into_iter().eq(latin.feature_indices).then_some(PositioningScript::Common)
                        }
                        GapScript::CheckFeatures | GapScript::Blocked => None,
                    }
                });
                if script.is_none() { mark = None; }
            }
            if let Some(previous) = &mut mark { previous.x += kept[i - 1].spacing; }
            glyphs.push(scratch, placed)?;
            continue;
        }
        if item.control {
            // A joiner blocks attachment. A zero-width space can still
            // carry an accent anchored to the preceding letter.
            base = None;
            mark = None;
            gap_script = None;
        } else if item.advance == 0. && item.glyph != 0
            && let Some(source) = core::iter::once(face).chain(fallbacks).nth(usize::from(item.fallback))
        {
            // HarfRust accepts the ten-byte GPOS header even if a lookup
            // is unreadable. Only a missing header enables fallback placement.
            let fallback = source.kerning.gpos.is_none() && source.face.raw_face()
                .table(ttf_parser::Tag::from_bytes(b"GPOS")).is_none_or(|data| data.len() < 10);
            let offset = if advances.is_empty() && !fallback { None } else {
                sources.find(|&(index, _)| index == i).map(|(_, item)| item)
            };
            let span = if advances.is_empty() { None } else {
                offset.and_then(|(start, ..)| {
                    let base = inuit_core::edit::grapheme_boundary(text, start);
                    spans.get(spans.partition_point(|s| s.end <= base)).filter(|s| source.overrides(s))
                })
            };
            // GPOS applies lookups in index order. A later base anchor can
            // replace an earlier mark-to-mark attachment, or vice versa.
            let origin = [(mark, true), (base, false)].into_iter().filter_map(|(parent, stacked)| {
                let parent = parent?;
                match span {
                    Some(s) => source.varied_mark(s, parent, item.glyph, px, stacked),
                    None => source.mark_origin(&source.face, parent, item.glyph, px, stacked, gap_script.flatten().unwrap_or(PositioningScript::Latin)),
                }
            }).max_by_key(|&(index, _)| index);
            if let Some((_, origin)) = origin {
                (placed.x, placed.baseline) = origin;
            } else if fallback && let Some(parent) = base && let Some((_, _, ch, _)) = offset {
                stack = source.fallback_mark(span, parent, &mut placed, ch, px, mark.and(stack));
            }
            mark = Some(placed);
        } else if item.glyph != 0 {
            base = Some(placed);
            mark = None;
            gap_script = None;
        }
        glyphs.push(scratch, placed)?;
    }
    if kept.last().is_some_and(|g| g.line < line) {
        if !sizes.is_empty() { total += line_height; }
        baseline = total - line_height + ascent;
    }
    if let Some(marker) = suffix {
        for i in 0..marker.glyphs {
            glyphs.push(scratch, Placed { glyph: marker.glyph, fallback: 0, x: marker.left + i as f32 * marker.step, baseline })?;
        }
    }
    Ok(TextLayout { width: widest, min_width, height: total, lines: line + 1, glyphs: glyphs.into_slice(),
        #[cfg(not(target_os = "none"))]
        cells: &[],
    })
}

struct Broken {
    widest: f32,
    min_width: f32,
    line: u32,
    visible: usize,
    suffix: Option<Marker>,
}

// After a break the host reshapes the last cluster without its neighbour.
// A mark without an anchor sits at the base's restored pen.
fn restore_mark_pen(row: &mut [Shaped], start: usize, line_end: &mut dyn FnMut(usize, &Shaped) -> f32) -> Option<f32> {
    if row.last()?.after == BreakAfter::KernedZeroWidthSpace {
        if let Some(at) = row.iter().rposition(|item| !item.after.kerned_gap()) {
            let base = row[at];
            let mut x = base.x + line_end(start + at, &base) + base.spacing;
            for space in &mut row[at + 1..] {
                space.x = x;
                x += space.spacing;
            }
        }
        return Some(row.last()?.x);
    }
    if row.last()?.after != BreakAfter::KernedMark { return None; }
    let mut at = row.len() - 1;
    while at > 0 && row[at - 1].after == BreakAfter::InsideCluster { at -= 1; }
    let edge = row[at].x + line_end(start + at, &row[at]);
    for mark in &mut row[at + 1..] { mark.x = edge; }
    Some(edge)
}

// When only gaps fit, each retry would rescan the remaining run. Count
// identical rows before overwriting their pens: repeated additions of
// fractional tracking need not round like a multiplication.
fn repeat_gap_rows(row: &mut [Shaped], count: usize, room: f32, line: &mut u32, last: u32,
                   mut nominal: impl FnMut(usize, &Shaped) -> f32) -> usize {
    // A gap carrying an accent can finish a row at its current pen, even
    // when the next letter needs another row. Stop before that cluster.
    let Some(end) = row.iter().position(|g| !g.after.kerned_gap() || g.after.inside()) else { return 0; };
    if end <= count * 2 || *line == last { return 0; }
    let left = end - count;
    let letter = row[end];
    // A narrow letter can fit only with its next kern. If it cannot end
    // the row, neither the following gap nor the next letter may fit either.
    let alone = nominal(end, &letter);
    let tail = &row[end + 1..];
    let mut next = tail.iter().find(|g| !g.after.kerned_gap()).map_or(0., |g| g.advance);
    if let Some(gap) = tail.first() && gap.after == BreakAfter::KernedZeroWidthSpace {
        next = next.min(nominal(end + 1, gap));
    }
    // Positive tracking gives a prefix of fitting pens. Otherwise none
    // fit. Leave the final partial or complete row to the ordinary breaker.
    let pens = &row[count + 1..=left];
    let copies = inuit_inaug::gap_rows(pens, count, last - *line, [letter.advance, alone, row[0].spacing, next, room]);
    *line += copies as u32;
    let (first, rest) = row[..count * (1 + copies)].split_at_mut(count);
    for (i, copy) in rest.chunks_exact_mut(count).enumerate() {
        for (gap, original) in copy.iter_mut().zip(first.iter()) {
            gap.x = original.x;
            gap.line = original.line + 1 + i as u32;
        }
    }
    rest.len()
}

fn break_lines(max_width: f32, clamp: Option<(u32, Marker)>, shaped: &mut ScratchVec<'_, Shaped>,
               line_end: &mut dyn FnMut(usize, &Shaped) -> f32) -> Broken {

    // The widest run the text cannot break inside, measured before any line
    // is broken: a word, or a piece of a word between two of its marks.
    let mut min_width = 0.0f32;
    let mut piece = 0.0f32;
    let mut gap = 0.;
    for item in shaped.as_slice() {
        if item.newline || item.separator() {
            min_width = min_width.max(piece);
            piece = 0.0;
            gap = 0.;
            continue;
        }
        piece += gap + item.advance;
        gap = item.spacing;
        if item.after == BreakAfter::Soft {
            min_width = min_width.max(piece);
            piece = 0.0;
            gap = 0.;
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
    // A long word can break after its last punctuation mark.
    let mut cut = None;
    let mut widest = 0.0f32;
    let last_line = clamp.map_or(u32::MAX, |(last, _)| last);
    let mut retry_end = 0;
    let mut index = 0;
    while index < shaped.len() {
        let item = shaped.as_slice()[index];
        if item.newline {
            if line == last_line { break; }
            shaped.as_mut_slice()[index].x = if index == line_start { 0. } else { pen - shaped.as_slice()[index - 1].spacing };
            shaped.as_mut_slice()[index].line = line;
            widest = widest.max(ink);
            ink = 0.0;
            line += 1;
            pen = 0.0;
            line_start = index + 1;
            word_start = index + 1;
            cut = None;
            index += 1;
            continue;
        }
        // A line that exceeds its room by less than [`FITS`] still fits: the
        // room is often the text's own width come back through the layout
        // engine, a rounding step smaller.
        // A missing accent can have a positive advance. Fit the grapheme
        // once, even when it is wider than an empty line.
        let inside = index > line_start && shaped.as_slice()[index - 1].after == BreakAfter::InsideCluster;
        let mut advance = item.advance;
        if !inside && item.after == BreakAfter::InsideCluster {
            for next in &shaped.as_slice()[index + 1..] {
                advance += next.advance;
                if next.after != BreakAfter::InsideCluster { break; }
            }
        }
        if !inside && index > line_start && pen + advance > max_width + FITS
            && (advance > 0. || index < retry_end && !shaped.as_slice()[index - 1].after.inside()) {
            if line == last_line { break; }
            if item.separator() && ink > 0. && shaped.as_slice().get(index + 1).is_some_and(|next| !next.newline) {
                // Break after the separator, not before it. Its advance is
                // trailing whitespace and must not indent the next line.
                let separator = &mut shaped.as_mut_slice()[index];
                separator.x = pen;
                separator.line = line;
                index += 1;
            } else if word_start > line_start {
                // The word moves to the next line whole, and the space before
                // it stays behind on the line above.
                index = word_start;
                ink = ink_before_space;
            } else {
                let overflow = index;
                index = cut.unwrap_or(index);
                // Removing the next letter can undo negative kerning. Move
                // the last letter too if it no longer fits by itself.
                loop {
                    let last = &shaped.as_slice()[index - 1];
                    let advance = line_end(index - 1, last);
                    let (edge, fits) = inuit_inaug::line_end_of(last.x, advance, 0., 0., max_width + FITS);
                    let mut base = index - 1;
                    while base > line_start && shaped.as_slice()[base - 1].after.inside() { base -= 1; }
                    // The host fits a multi-glyph cluster with its kern intact,
                    // then restores the nominal edge when reshaping the row.
                    if fits || base == line_start || last.after == BreakAfter::JoinedLigature { ink = edge; break; }
                    index = base;
                }
                // On replay, once the pen is outside the row, no later
                // zero-width cluster can fit before the same overflowing
                // letter. A separator or soft break would change the cut.
                if overflow > retry_end && index < overflow && cut.is_none() && !item.separator()
                    && shaped.as_slice()[index..overflow].iter().all(|g| g.advance == 0. && g.spacing >= 0.) {
                    retry_end = overflow;
                }
            }
            // Replay from the new origin: even on an empty row the moved
            // word and the letter that triggered the break may not fit.
            if shaped.as_slice().get(index).is_some_and(|gap| gap.after.kerned_gap())
                && !shaped.as_slice()[index - 1].after.kerned_gap() {
                let base = &mut shaped.as_mut_slice()[index - 1];
                base.advance = line_end(index - 1, base);
            }
            if let Some(edge) = restore_mark_pen(&mut shaped.as_mut_slice()[line_start..index], line_start, line_end) {
                ink = edge;
            }
            widest = widest.max(ink);
            line += 1;
            // An early retry has not written the later pens used by gap_rows.
            if advance > 0. && shaped.as_slice()[index].after.kerned_gap() {
                index += repeat_gap_rows(&mut shaped.as_mut_slice()[line_start..], index - line_start,
                    max_width + FITS, &mut line, last_line, |i, item| line_end(line_start + i, item));
            }
            pen = 0.0;
            ink = 0.0;
            line_start = index;
            word_start = index;
            cut = None;
            continue;
        }
        let item = &mut shaped.as_mut_slice()[index];
        item.x = pen;
        item.line = line;
        if item.separator() {
            // The shaper advances blanks in one step. Rounding twice can
            // assign an exact link boundary to the preceding span.
            pen += item.advance + item.spacing;
            word_start = index + 1;
            ink_before_space = ink;
            cut = None;
        } else {
            ink = pen + item.advance;
            pen = ink + item.spacing;
            if item.after == BreakAfter::Soft {
                cut = Some(index + 1);
            }
        }
        index += 1;
    }
    widest = widest.max(ink);

    let mut visible = shaped.len();
    let mut suffix = None;
    if let Some((_, mut marker)) = clamp
        && line == last_line && (index < shaped.len() || ink > max_width + FITS) {
        visible = line_start;
        let (before, last) = shaped.as_mut_slice().split_at_mut(visible);
        widest = 0.;
        let mut first = 0;
        for row in before.chunk_by(|a, b| a.line == b.line) {
            if let Some((i, item)) = row.iter().enumerate().rfind(|(_, g)| !g.space && !g.newline) {
                widest = widest.max(item.x + line_end(first + i, item));
            }
            first += row.len();
        }
        let width = marker.width;
        // Fill the last line up to the marker, even if wrapping moved the
        // next word whole. Replace the last kept glyph's old pair adjustment.
        let mut x = 0.0;
        let mut inside = false;
        for (i, item) in last.iter_mut().enumerate() {
            // The final mark carries the cluster's tracking, which can pull
            // the marker back into the available width.
            if item.newline || (!inside && x + width > max_width + FITS) { break; }
            item.line = line;
            item.x = x;
            inside = item.after.inside();
            if !item.space && !inside {
                let next = x + item.advance + item.spacing;
                if next + width > max_width + FITS { break; }
                visible = before.len() + i + 1;
            }
            x += item.advance + item.spacing;
        }
        if width <= max_width + FITS {
            while let Some(item) = last.get(..visible - before.len()).and_then(|row| row.last()) {
                if !item.space && !item.after.inside() {
                    let advance = line_end(visible - 1, item);
                    let (end, fits) = inuit_inaug::line_end_of(item.x, advance, item.spacing, width, max_width + FITS);
                    if fits {
                        marker.left = end;
                        break;
                    }
                }
                visible -= 1;
            }
            if let Some(edge) = restore_mark_pen(&mut last[..visible - before.len()], before.len(), line_end) {
                marker.left = edge + last[visible - before.len() - 1].spacing;
            }
            suffix = Some(marker);
            widest = widest.max(marker.left + width);
        }
    }
    Broken { widest, min_width, line, visible, suffix }
}

/// Something that measures text for the layout engine.
pub trait TextMeasurer {
    /// A plain measurer can replay the pens omitted from its glyph cache.
    fn plain_face(&self) -> Option<&Face<'_>> { None }

    /// Hosts with per-node metrics can measure before the plain device-size shortcut.
    fn measure_at<'a>(&mut self, _index: u32, _node: &inuit_core::Node<'_>, _room: f32, _scratch: &mut Scratch<'a>)
        -> Option<Result<TextLayout<'a>, Full>> { None }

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
    /// A `path:` source with an unspecified dimension can supply its natural
    /// size here. Treat the source as drawing commands, never a file name.
    fn image_size(&mut self, _name: &str) -> Option<(f32, f32)> {
        None
    }
}

/// The guest's simple, single-face measurer, also used to replay guest layouts on a host.
pub struct SingleFace<'a, 'f>(pub &'f Face<'a>);

#[inline(never)]
fn varied_inline<'a>(face: &Face<'_>, node: &inuit_core::Node<'_>, spans: &[Inline<'_>], room: f32,
                     scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
    let style = &node.style;
    let styled = face.varied(style.font_weight, style.axes);
    plain_spans(styled.as_ref().unwrap_or(face), &[], node.text, style.font_size, style.letter_spacing,
        room, style.line_height, style.line_clamp, spans, scratch, node.kind == inuit_core::tree::Kind::Input)
}

impl TextMeasurer for SingleFace<'_, '_> {
    fn plain_face(&self) -> Option<&Face<'_>> { Some(self.0) }

    fn measure_inline<'a>(&mut self, node: &inuit_core::Node<'_>, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        let style = &node.style;
        if node.inline.is_empty() && node.kind != inuit_core::tree::Kind::Text {
            return self.measure_styled(node.text, style, room, scratch);
        }
        // A label with missing marks uses the same .notdef advances as a
        // styled span. Fields that need those advances already supply a span.
        let single;
        let spans = if node.inline.is_empty() {
            single = [Inline { end: node.text.len(), family: style.family, font_weight: style.font_weight,
                font_size: style.font_size, axes: style.axes, letter_spacing: style.letter_spacing,
                color: style.color, link: None, focused: false }];
            &single[..]
        } else { node.inline };
        if (self.0.weight != style.font_weight || self.0.axes != style.axes) && self.0.is_variable() {
            return varied_inline(self.0, node, spans, room, scratch);
        }
        plain_spans(self.0, &[], node.text, style.font_size, style.letter_spacing,
            room, style.line_height, style.line_clamp, spans, scratch, node.kind == inuit_core::tree::Kind::Input)
    }

    #[inline(never)]
    fn measure_styled<'a>(&mut self, text: &str, style: &Style, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        let styled = self.0.varied(style.font_weight, style.axes);
        plain_lines(styled.as_ref().unwrap_or(self.0), &[], text, style.font_size, style.letter_spacing, room, style.line_height, style.line_clamp, scratch)
    }

    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        weight: u16,
        _family: Family,
        max_width: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        let styled = self.0.varied(weight, FontAxes::default());
        plain_lines(styled.as_ref().unwrap_or(self.0), &[], text, px, 0., max_width, None, 0, scratch)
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
    /// Colour strikes use picture pages and keep a whole-pixel pen.
    pub const PICTURE: u32 = 1 << 31;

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

/// Supplies coverage pages for glyphs and paths.
pub trait MaskSource<'a> {
    /// True if `variable_mask` includes the horizontal phase of the pen.
    fn quarter_pixels(&self) -> bool { false }

    /// For pixel-aligned text blocks, the line gap in ems to exclude when
    /// centering the ascent and descent. None keeps the measured pen.
    fn aligned_line_gap(&mut self, _family: Family, _weight: u16, _axes: FontAxes) -> Option<f32> { None }

    /// Keep a path mask for this frame and return its coverage page number.
    /// Glyph-only sources report that they cannot store the page.
    fn install_path(&mut self, page: MaskPage<'a>, _scratch: &mut Scratch<'a>) -> Result<u32, Full> {
        Err(Full { needed: page.pixels.len() })
    }

    /// Sources with variable faces can select the same instance used for measurement.
    fn variable_mask(&mut self, placed: &Placed, px: f32, weight: u16, family: Family, _axes: FontAxes, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.placed_mask(placed, px, weight, family, scratch)
    }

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
/// One page of glyph masks or a single path mask.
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
mod tests;

/// Glyph masks kept in the caller's arena, one page for each mask.
///
/// An [`Atlas`] needs `alloc`. This source needs none, so a guest with no
/// allocator uses it. A glyph is drawn once for each size it is asked for. The
/// masks are found by a linear search, which suits a screen's few hundred
/// glyphs. The face is one face: a font that is not variable gives every weight
/// the same glyphs.
pub struct ScratchMasks<'a, 'f> {
    face: &'f Face<'f>,
    segments: Option<ScratchVec<'a, raster::Segment>>,
    pages: ScratchVec<'a, MaskPage<'a>>,
    keys: ScratchVec<'a, ((u16, u16, u16, FontAxes), GlyphMask)>,
}

impl<'a, 'f> ScratchMasks<'a, 'f> {
    /// An empty source for one face. Its lists live in the arena.
    pub fn new(face: &'f Face<'f>, scratch: &mut Scratch<'a>) -> Result<Self, Full> {
        Ok(Self { face, segments: None, pages: ScratchVec::new(scratch)?, keys: ScratchVec::new(scratch)? })
    }

    /// The pages drawn so far. Each mask has a page of its own.
    pub fn pages(&self) -> &[MaskPage<'_>] {
        self.pages.as_slice()
    }

    fn instance_mask(&mut self, glyph: u16, px: f32, weight: u16, axes: FontAxes, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        // The size is kept to a sixteenth of a pixel, so a glyph drawn twice
        // gives one mask.
        let (weight, axes) = if self.face.is_variable() { (weight, axes) } else { (0, FontAxes::default()) };
        let key = (glyph, (px * 16.0 + 0.5) as u16, weight, axes);
        if let Some((_, held)) = self.keys.as_slice().iter().find(|(held, _)| *held == key) {
            return Ok(*held);
        }
        let segments = match &mut self.segments {
            Some(segments) => segments,
            None => self.segments.insert(ScratchVec::with_capacity(scratch, 32)?),
        };
        let bounds = raster::instance_segments(self.face, glyph, px, weight, axes, segments, scratch)?;
        let outline = bounds.outline(segments.as_slice());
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

impl<'a, 'f> MaskSource<'a> for ScratchMasks<'a, 'f> {
    fn install_path(&mut self, page: MaskPage<'a>, scratch: &mut Scratch<'a>) -> Result<u32, Full> {
        let index = self.pages.len() as u32;
        self.pages.push(scratch, page)?;
        Ok(index)
    }

    fn mask(&mut self, glyph: u16, px: f32, weight: u16, _family: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.instance_mask(glyph, px, weight, FontAxes::default(), scratch)
    }

    fn variable_mask(&mut self, placed: &Placed, px: f32, weight: u16, _family: Family, axes: FontAxes, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        if placed.fallback != 0 { return Ok(GlyphMask::EMPTY); }
        self.instance_mask(placed.glyph, px, weight, axes, scratch)
    }
}

#[test]
fn scratch_masks_keep_pixels_but_reuse_outline_storage() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let mut storage = vec![0; 32 * 1024];
    let mut scratch = Scratch::new(&mut storage);
    let mut masks = ScratchMasks::new(&face, &mut scratch).unwrap();
    let mut expected = Vec::new();
    for ch in 'a'..='z' {
        let glyph = face.glyph(ch);
        let mut reference = vec![0; 32 * 1024];
        let mut arena = Scratch::new(&mut reference);
        let outline = raster::outline(&face, glyph, 18., &mut arena).unwrap();
        expected.push(raster::rasterize(&outline, &mut arena).unwrap().pixels.to_vec());
        masks.mask(glyph, 18., 400, Family::Sans, &mut scratch).unwrap();
    }
    assert_eq!(masks.pages().len(), expected.len());
    for (page, pixels) in masks.pages().iter().zip(expected) {
        assert_eq!(page.pixels, pixels);
    }
}

#[test]
fn scratch_paths_share_page_numbers_but_not_glyph_cache_entries() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let mut storage = vec![0; 64 * 1024];
    let mut scratch = Scratch::new(&mut storage);
    let mut masks = ScratchMasks::new(&face, &mut scratch).unwrap();
    let path = MaskPage { width: 2, height: 1, pixels: &[42, 84] };
    assert_eq!(masks.install_path(path, &mut scratch), Ok(0));
    let glyph = masks.mask(face.glyph('A'), 16., 400, Family::Sans, &mut scratch).unwrap();
    assert_eq!(glyph.page, 1);
    assert_eq!(masks.install_path(path, &mut scratch), Ok(2));
    assert_eq!(masks.mask(face.glyph('A'), 16., 400, Family::Sans, &mut scratch), Ok(glyph));
    assert_eq!(masks.pages()[0].pixels, path.pixels);
    assert_eq!(masks.pages().len(), 3);
}
