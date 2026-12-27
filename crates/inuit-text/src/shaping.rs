//! Horizontal OpenType shaping. Keep clusters in source order until we know
//! the line breaks. Glyphs *inside* each cluster stay in HarfRust's order.
use super::{Face, FontError, Full, Placed, Scratch, ScratchVec, Shaped, TextLayout, break_lines};
use alloc::{boxed::Box, vec::Vec};
use core::ops::Range;
use harfrust::{Direction, FontRef, NormalizedCoord, ShapeOptions, ShapePlan, ShaperData, ShaperInstance, UnicodeBuffer};
use inuit_core::tree::FontAxes;
use once_cell::race::OnceBox;
use unicode_bidi::{BidiInfo, Level};
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Font<'a> {
    font: FontRef<'a>,
    data: ShaperData,
    instance: ShaperInstance,
    latin_ltr: OnceBox<ShapePlan>,
    secondary: OnceBox<ShapePlan>,
}

impl<'a> Font<'a> {
    pub(super) fn new(bytes: &'a [u8], index: u32, coords: &[ttf_parser::NormalizedCoordinate]) -> Result<Self, FontError> {
        let font = FontRef::from_index(bytes, index).map_err(|_| FontError::BadFont)?;
        let data = ShaperData::new(&font);
        // Use the very same normalized coordinates as metrics and outlines, including avar.
        let instance = ShaperInstance::from_coords(&font, coords.iter().map(|c| NormalizedCoord::from_bits(c.get())));
        Ok(Self { font, data, instance, latin_ltr: OnceBox::new(), secondary: OnceBox::new() })
    }

    fn shaper(&self) -> harfrust::Shaper<'_> {
        self.data.shaper(&self.font).instance(Some(&self.instance)).build()
    }
}

/// Horizontal glyph metrics before adding the pen position. The logical
/// span shaper uses points; ordinary shaping uses device pixels.
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub id: u16,
    pub fallback: u16,
    pub dx: f32,
    /// Positive upwards, as in the font.
    pub dy: f32,
    pub advance: f32,
}

/// All input bytes in this range contributed to this slice of glyphs.
#[derive(Clone, Debug)]
pub struct Cluster {
    pub bytes: Range<usize>,
    pub glyphs: Range<usize>,
    pub advance: f32,
    level: Level,
    base: Level,
    unsafe_before: bool,
}

/// A logical sequence. Glyph ranges may run backwards between clusters.
#[derive(Default)]
pub struct Runs {
    pub glyphs: Vec<Glyph>,
    pub clusters: Vec<Cluster>,
}

#[derive(Clone, Copy, PartialEq)]
struct Run {
    slot: u16,
    script: Script,
    level: Level,
    base: Level,
}

fn face_for(face: &Face<'_>, fallbacks: &[Face<'_>], grapheme: &str) -> u16 {
    let covers = |f: &Face<'_>| {
        grapheme
            .chars()
            .all(|ch| matches!(ch, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}') || f.glyph(ch) != 0)
    };
    if covers(face) {
        return 0;
    }
    (1..=u16::MAX)
        .zip(fallbacks)
        .find(|(_, f)| covers(f))
        .map_or(0, |(slot, _)| slot)
}

/// Shape into reusable host buffers. Clusters and carets use UTF-8 offsets,
/// including when the face is a member of a collection.
pub fn shape(face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, px: f32, out: &mut Runs) {
    out.glyphs.clear();
    out.clusters.clear();
    if let Some(run) = ascii_run(fallbacks, text) {
        out.run::<false>(face, text, 0..text.len(), px, run, None);
        return;
    }
    shape_paragraphs::<false>(face, fallbacks, &BidiInfo::new(text, None), px, out);
}

fn ascii_run(fallbacks: &[Face<'_>], part: &str) -> Option<Run> {
    // Printable ASCII alone forms one left-to-right run. Common characters
    // inherit Latin only if the label contains a letter.
    if fallbacks.is_empty() && !part.is_empty() && part.bytes().all(|b| matches!(b, b' '..=b'~')) {
        let script = if part.bytes().any(|b| b.is_ascii_alphabetic()) { Script::Latin } else { Script::Common };
        Some(Run { slot: 0, script, level: Level::ltr(), base: Level::ltr() })
    } else {
        None
    }
}

/// Append independent spans at their byte offsets in one label. Printable
/// ASCII runs on the primary face can share a shaper and an empty buffer,
/// never the previous span's script or context.
#[doc(hidden)]
pub fn span_shaper(face: &Face<'_>, fallbacks: &[Face<'_>], px: f32) -> impl FnMut(&str, usize, &mut Runs) {
    spans::<false>(face, fallbacks, px)
}

/// Like `span_shaper`, but normalize each adjusted advance in logical points.
#[doc(hidden)]
pub fn logical_span_shaper(face: &Face<'_>, fallbacks: &[Face<'_>], points: f32) -> impl FnMut(&str, usize, &mut Runs) {
    spans::<true>(face, fallbacks, points)
}

fn spans<const LOGICAL: bool>(face: &Face<'_>, fallbacks: &[Face<'_>], size: f32) -> impl FnMut(&str, usize, &mut Runs) {
    let mut shaper = None;
    let mut scratch: Option<UnicodeBuffer> = None;
    move |part, start, out| {
        if let Some(run) = ascii_run(fallbacks, part) {
            let shaper = shaper.get_or_insert_with(|| face.font.shaper());
            let mut buffer = scratch.take().unwrap_or_default();
            buffer.push_str(part);
            let bytes = start..start + part.len();
            scratch = Some(out.emit::<LOGICAL>(face, bytes, size, run, shaper, buffer).clear());
            return;
        }
        let first = out.clusters.len();
        shape_paragraphs::<LOGICAL>(face, fallbacks, &BidiInfo::new(part, None), size, out);
        for c in out.clusters.iter_mut().skip(first) {
            c.bytes.start += start;
            c.bytes.end += start;
        }
    }
}

fn shape_paragraphs<const LOGICAL: bool>(face: &Face<'_>, fallbacks: &[Face<'_>], bidi: &BidiInfo<'_>, px: f32, out: &mut Runs) {
    for para in &bidi.paragraphs {
        shape_range::<LOGICAL>(face, fallbacks, bidi, px, para.range.clone(), para.level, None, out);
    }
}

fn shape_range<const LOGICAL: bool>(
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    bidi: &BidiInfo<'_>,
    px: f32,
    range: Range<usize>,
    base: Level,
    context: Option<Range<usize>>,
    out: &mut Runs,
) {
    let text = bidi.text;
    let levels = &bidi.levels;
    let mut start = range.start;
    let mut pending: Option<Run> = None;
    let mut emit = |run: Run, bytes: Range<usize>| {
        let source = if run.slot == 0 {
            face
        } else {
            &fallbacks[usize::from(run.slot - 1)]
        };
        out.run::<LOGICAL>(source, text, bytes, px, run, context.as_ref());
    };
    for (offset, grapheme) in text[range.clone()].grapheme_indices(true) {
        let at = range.start + offset;
        if grapheme.starts_with(char::is_control) {
            if let Some(run) = pending.take() {
                emit(run, start..at);
            }
            start = at + grapheme.len();
            emit(
                Run {
                    slot: 0,
                    script: Script::Common,
                    level: levels[at],
                    base,
                },
                at..start,
            );
            continue;
        }
        let mut script = grapheme
            .chars()
            .map(|c| c.script())
            .find(|s| !matches!(s, Script::Common | Script::Inherited | Script::Unknown))
            .unwrap_or(Script::Common);
        if let Some(previous) = &mut pending {
            if previous.script == Script::Common {
                previous.script = script;
            }
            if script == Script::Common {
                script = previous.script;
            }
        }
        let next = Run {
            slot: face_for(face, fallbacks, grapheme),
            script,
            level: levels[at],
            base,
        };
        if let Some(run) = pending.replace(next)
            && run != next
        {
            emit(run, start..at);
            start = at;
        }
    }
    if let Some(run) = pending {
        emit(run, start..range.end);
    }
}

impl Runs {
    fn run<const LOGICAL: bool>(
        &mut self,
        face: &Face<'_>,
        text: &str,
        bytes: Range<usize>,
        px: f32,
        run: Run,
        context: Option<&Range<usize>>,
    ) {
        let part = &text[bytes.clone()];
        if part.starts_with(char::is_control) {
            let advance = if LOGICAL && part == "\t" {
                let space = face.face.glyph_hor_advance(ttf_parser::GlyphId(face.glyph(' '))).unwrap_or(0);
                f32::from(space) / f32::from(face.face.units_per_em()) * 4. * px
            } else if part == "\t" {
                face.advance(face.glyph(' ')) * 4.0 * px
            } else {
                0.0
            };
            self.clusters.push(Cluster {
                bytes,
                glyphs: self.glyphs.len()..self.glyphs.len(),
                advance,
                level: run.level,
                base: run.base,
                unsafe_before: false,
            });
            return;
        }
        let mut buffer = UnicodeBuffer::new();
        // Controls are separate runs, so every ASCII byte here starts a grapheme.
        if part.is_ascii() {
            buffer.push_str(part);
        } else {
            for (offset, grapheme) in part.grapheme_indices(true) {
                for ch in grapheme.chars() {
                    buffer.add(ch, offset as u32);
                }
            }
        }
        // A change of colour inside an Arabic word is not a joining break.
        if let Some(line) = context {
            buffer.set_pre_context(&text[line.start..bytes.start]);
            buffer.set_post_context(&text[bytes.end..line.end]);
        }
        self.emit::<LOGICAL>(face, bytes, px, run, &face.font.shaper(), buffer);
    }

    fn emit<const LOGICAL: bool>(
        &mut self,
        face: &Face<'_>,
        bytes: Range<usize>,
        px: f32,
        run: Run,
        shaper: &harfrust::Shaper<'_>,
        mut buffer: UnicodeBuffer,
    ) -> harfrust::GlyphBuffer {
        let font = &face.font;
        buffer.set_direction(if run.level.is_rtl() {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        let script = run.script.short_name().parse().ok();
        if let Some(script) = script {
            buffer.set_script(script);
        }
        let direction = buffer.direction();
        let slot = if script == Some(harfrust::script::LATIN) && direction == Direction::LeftToRight {
            &font.latin_ltr
        } else {
            &font.secondary
        };
        // A different script or direction may already own the second slot.
        let plan = slot.get_or_init(|| Box::new(ShapePlan::new(shaper, direction, script, None, &[])));
        let key = harfrust::ShapePlanKey::new(script, direction).instance(Some(&font.instance));
        let shaped = shaper.shape(buffer, ShapeOptions::default().plan(key.matches(plan).then_some(plan)));
        let scale = face.scale(px);
        let first = self.clusters.len();
        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let at = bytes.start + info.cluster as usize;
            let index = self.glyphs.len();
            if self.clusters.len() == first || self.clusters.last().is_none_or(|c| c.bytes.start != at) {
                self.clusters.push(Cluster {
                    bytes: at..bytes.end,
                    glyphs: index..index,
                    advance: 0.,
                    level: run.level,
                    base: run.base,
                    unsafe_before: info.unsafe_to_break(),
                });
            }
            let advance = if LOGICAL {
                // cosmic-text normalizes the adjusted advance before applying
                // the logical em. A reciprocal multiply can change a line break.
                pos.x_advance as f32 / f32::from(face.face.units_per_em()) * px
            } else {
                // Keep nominal width and adjustment separate as the guest and clamp do.
                let nominal = face.face.glyph_hor_advance(ttf_parser::GlyphId(info.glyph_id as u16)).unwrap_or(0);
                f32::from(nominal) * face.per_unit * px
                    + (pos.x_advance - i32::from(nominal)) as f32 * face.per_unit * px
            };
            self.glyphs.push(Glyph {
                id: info.glyph_id as u16,
                fallback: run.slot,
                advance,
                dx: pos.x_offset as f32 * scale,
                dy: pos.y_offset as f32 * scale,
            });
            if let Some(cluster) = self.clusters.last_mut() {
                cluster.glyphs.end += 1;
                cluster.advance += advance;
            }
        }
        let clusters = &mut self.clusters[first..];
        if run.level.is_rtl() {
            clusters.reverse();
        }
        let mut end = bytes.end;
        for c in clusters.iter_mut().rev() {
            c.bytes.end = end;
            end = c.bytes.start;
        }
        shaped
    }
}

fn visual_order(text: &str, clusters: &[Cluster], mut visit: impl FnMut(&Cluster)) -> Vec<usize> {
    let mut levels: Vec<_> = clusters.iter().map(|c| {
        visit(c);
        c.level
    }).collect();
    // UAX #9 L1: trailing whitespace returns to the paragraph level.
    for (level, c) in levels.iter_mut().zip(clusters).rev() {
        if !text[c.bytes.clone()].chars().all(char::is_whitespace) {
            break;
        }
        *level = c.base;
    }
    BidiInfo::reorder_visual(&levels)
}

/// One logical insertion point in a single-line field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub byte: usize,
    pub x: f32,
}

/// Marks travel with their base. Divide a ligature between its graphemes,
/// never between the bytes of one grapheme. At a direction change use the
/// boundary of the enclosing run, so two stops don't land on the same pixel.
pub fn stops(text: &str, runs: &Runs) -> Vec<Stop> {
    stops_spaced(text, runs, 0.)
}

/// Insertion points for the same tracking used to lay out the field.
pub fn stops_spaced(text: &str, runs: &Runs, spacing: f32) -> Vec<Stop> {
    // The line width excludes trailing spaces. In RTL they sit to the
    // left of the origin, just as in layout_lines.
    let mut pen = if runs.clusters.first().is_some_and(|c| c.base.is_rtl()) {
        -trailing_width(text, &runs.clusters, |_| spacing)
    } else {
        0.
    };
    let mut bytes = visual_bytes(text).into_iter();
    // A face without a space glyph can drop whole runs of default ignorables.
    let mut end = 0;
    let mut contiguous = true;
    let order = visual_order(text, &runs.clusters, |c| {
        contiguous &= c.bytes.start == end;
        end = c.bytes.end;
    });
    let mut result = if contiguous && end == text.len() { Vec::with_capacity(bytes.len()) } else { Vec::new() };
    for index in order {
        let c = &runs.clusters[index];
        let part = &text[c.bytes.clone()];
        let gap = gap_after(text, &runs.clusters, index, spacing, false);
        // A single scalar is already one grapheme, whatever its script.
        let count = match part.chars().next() {
            Some(ch) if ch.len_utf8() == part.len() => 1,
            _ => part.graphemes(true).count(),
        };
        for (i, byte) in bytes.by_ref().take(count).enumerate() {
            result.push(Stop {
                byte,
                x: pen + (c.advance + gap) * i as f32 / count as f32,
            });
        }
        pen += c.advance + gap;
    }
    if let Some(byte) = bytes.next() {
        result.push(Stop { byte, x: pen });
    }
    drop(bytes);
    result.sort_by_key(|s| s.byte);
    result
}

/// Grapheme boundaries in visual order. This also works between an edit and
/// the next frame, when the old glyphs no longer describe the field.
pub fn visual_bytes(text: &str) -> Vec<usize> {
    // CRLF is the only multi-byte grapheme in ASCII. No ASCII run reverses.
    if text.is_ascii() && !text.as_bytes().contains(&b'\r') {
        return (0..=text.len()).collect();
    }
    reordered_bytes(text).unwrap_or_else(|| {
        text.grapheme_indices(true).map(|(at, _)| at).chain(core::iter::once(text.len())).collect()
    })
}

/// Return a visual stop map only when the text may need reordering.
/// Without right-to-left letters, Arabic numbers or directional controls,
/// every grapheme stays in logical order, even across paragraph breaks.
pub fn reordered_bytes(text: &str) -> Option<Vec<usize>> {
    use unicode_bidi::BidiClass::*;
    let may_reorder = text.chars().any(|ch| {
        !ch.is_ascii() && matches!(unicode_bidi::bidi_class(ch),
            R | AL | AN | RLE | RLO | RLI | LRE | LRO | LRI | FSI | PDI | PDF)
    });
    if !may_reorder {
        return None;
    }
    let bidi = BidiInfo::new(text, None);
    let mut bytes = Vec::new();
    let mut levels = Vec::new();
    let base = bidi.paragraphs.first().map_or(Level::ltr(), |p| p.level);
    let mut previous = base;
    for (at, _) in text.grapheme_indices(true) {
        bytes.push(at);
        let level = bidi.levels[at];
        levels.push(previous.min(level));
        previous = level;
    }
    bytes.push(text.len());
    levels.push(base);
    Some(BidiInfo::reorder_visual(&levels)
        .into_iter()
        .map(|i| bytes[i])
        .collect())
}

fn gap_after(text: &str, clusters: &[Cluster], index: usize, spacing: f32, marker: bool) -> f32 {
    match clusters.get(index + 1) {
        Some(next) if !text[next.bytes.clone()].ends_with('\n') => spacing,
        None if marker => spacing,
        _ => 0.,
    }
}

fn trailing_width(text: &str, clusters: &[Cluster], tracking: impl Fn(&Cluster) -> f32) -> f32 {
    clusters
        .iter()
        .enumerate()
        .rev()
        .take_while(|(_, c)| matches!(&text[c.bytes.clone()], " " | "\t" | "\n" | "\r\n"))
        .map(|(i, c)| {
            let gap = if i == 0 || text[c.bytes.clone()].ends_with('\n') { 0. } else { tracking(&clusters[i - 1]) };
            c.advance + gap
        })
        .sum()
}

/// A host can change the active variable font between spans.
pub trait Fonts {
    fn faces(&mut self, text: &str, family: super::Family, weight: u16, axes: FontAxes) -> (&Face<'_>, &[Face<'_>]);
}

impl Fonts for (&Face<'_>, &[Face<'_>]) {
    fn faces(&mut self, _: &str, _: super::Family, _: u16, _: FontAxes) -> (&Face<'_>, &[Face<'_>]) {
        *self
    }
}

struct Span {
    end: usize,
    family: super::Family,
    weight: u16,
    axes: FontAxes,
    spacing: f32,
    px: f32,
    ascent: f32,
    height: f32,
}

#[cfg(not(target_os = "none"))]
pub fn inline<'a>(
    fonts: &mut impl Fonts,
    node: &inuit_core::Node<'_>,
    room: f32,
    scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    let bidi = BidiInfo::new(node.text, None);
    let mut spans = Vec::new();
    let mut runs = Runs::default();
    let mut start = 0;
    // Resolve direction once, even when numbers or neutral characters occupy
    // a span of their own. A grapheme takes the style of its first character.
    let mut boundaries = node.text.grapheme_indices(true).map(|(at, _)| at).peekable();
    for span in node.inline {
        while boundaries.peek().is_some_and(|at| *at < span.end) {
            boundaries.next();
        }
        let end = boundaries.peek().copied().unwrap_or(node.text.len());
        let (face, fallbacks) = fonts.faces(&node.text[start..end], span.family, span.font_weight, span.axes);
        spans.push(Span {
            end,
            family: span.family,
            weight: span.font_weight,
            axes: span.axes,
            spacing: span.letter_spacing,
            px: span.font_size,
            ascent: face.ascent() * span.font_size,
            height: face.line_height() * span.font_size,
        });
        let first = bidi.paragraphs.partition_point(|p| p.range.end <= start);
        for para in bidi.paragraphs[first..].iter().take_while(|p| p.range.start < end) {
            shape_range::<false>(
                face,
                fallbacks,
                &bidi,
                span.font_size,
                start.max(para.range.start)..end.min(para.range.end),
                para.level,
                Some(para.range.clone()),
                &mut runs,
            );
        }
        start = end;
    }
    let style = node.style;
    if spans.is_empty() {
        let (face, fallbacks) = fonts.faces(node.text, style.family, style.font_weight, style.axes);
        shape_paragraphs::<false>(face, fallbacks, &bidi, style.font_size, &mut runs);
    }
    place(
        fonts,
        (style.family, style.font_weight, style.axes),
        node.text,
        style.font_size,
        style.letter_spacing,
        room,
        style.line_height,
        style.line_clamp,
        scratch,
        &runs,
        Some((&spans, bidi)),
    )
}

pub(super) fn layout_lines<'a>(
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    text: &str,
    px: f32,
    spacing: f32,
    max_width: f32,
    height: Option<f32>,
    clamp: u32,
    scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    let runs = super::shape(face, fallbacks, text, px);
    layout_runs_spaced(face, fallbacks, text, px, spacing, max_width, height, clamp, &runs, scratch)
}

/// Lays `text` out from a shaping of it, which [`super::shape`] makes for the
/// same text in the same faces at the same `px`. Only the lines are broken and
/// the glyphs placed, so a host that keeps shapings does not shape a text
/// again.
#[allow(clippy::too_many_arguments)]
pub fn layout_runs<'a>(
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    text: &str,
    px: f32,
    max_width: f32,
    height: Option<f32>,
    clamp: u32,
    runs: &Runs,
    scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    layout_runs_spaced(face, fallbacks, text, px, 0., max_width, height, clamp, runs, scratch)
}

/// Tracking affects line breaks and placement, not the cached OpenType shaping.
#[allow(clippy::too_many_arguments)]
pub fn layout_runs_spaced<'a>(
    face: &Face<'_>, fallbacks: &[Face<'_>], text: &str, px: f32, spacing: f32,
    max_width: f32, height: Option<f32>, clamp: u32, runs: &Runs, scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    place(&mut (face, fallbacks), Default::default(), text, px, spacing, max_width, height, clamp, scratch, runs, None)
}

#[allow(clippy::too_many_arguments)]
fn place<'a, 't>(
    fonts: &mut impl Fonts,
    base: (super::Family, u16, FontAxes),
    text: &'t str,
    px: f32,
    spacing: f32,
    max_width: f32,
    height: Option<f32>,
    clamp: u32,
    scratch: &mut Scratch<'a>,
    runs: &Runs,
    inline: Option<(&[Span], BidiInfo<'t>)>,
) -> Result<TextLayout<'a>, Full> {
    let track = inline.is_some();
    let (spans, mut bidi) = match inline {
        Some((spans, levels)) => (spans, Some(levels)),
        None => (&[][..], None),
    };
    let span_at = |c: &Cluster| spans.partition_point(|s| s.end <= c.bytes.start);
    let tracking = |c: &Cluster| spans.get(span_at(c)).map_or(spacing, |s| s.spacing);
    let mut cells = Vec::<super::Cell>::new();
    let mut items = ScratchVec::with_capacity(scratch, runs.clusters.len())?;
    for c in &runs.clusters {
        let part = &text[c.bytes.clone()];
        items.push(
            scratch,
            Shaped {
                advance: c.advance,
                spacing: tracking(c),
                space: matches!(part, " " | "\t"),
                newline: part.ends_with('\n'),
                after: if matches!(part, "\"" | "," | ":" | "-" | "/") { super::BreakAfter::Soft } else { super::BreakAfter::Normal },
                ..Shaped::default()
            },
        )?;
    }
    let (face, _) = fonts.faces(text, base.0, base.1, base.2);
    let natural = face.line_height() * px;
    let requested = height;
    let height = height.unwrap_or(natural);
    let ascent = face.ascent() * px + (height - natural) * 0.5;
    let clamp = super::Marker::for_clamp(clamp, face, px, spacing);
    let broken = break_lines(max_width, clamp, &mut items, &mut |i, item| {
        let c = &runs.clusters[i];
        if c.level.is_rtl() || c.glyphs.len() != 1 || !runs.clusters.get(i + 1).is_some_and(|next| next.unsafe_before) {
            return item.advance;
        }
        let (family, weight, axes, size) = spans.get(span_at(c))
            .map_or((base.0, base.1, base.2, px), |s| (s.family, s.weight, s.axes, s.px));
        let (face, fallbacks) = fonts.faces(&text[c.bytes.clone()], family, weight, axes);
        let glyph = runs.glyphs[c.glyphs.start];
        let source = core::iter::once(face).chain(fallbacks).nth(usize::from(glyph.fallback));
        source.map_or(item.advance, |font| font.advance(glyph.id) * size)
    });
    let marker = broken.suffix.map_or(0., |m| m.width);
    let capacity = if broken.visible == runs.clusters.len() {
        runs.glyphs.len()
    } else {
        runs.clusters[..broken.visible].iter().map(|c| c.glyphs.len()).sum()
    };
    let mut glyphs = ScratchVec::with_capacity(scratch, capacity + broken.suffix.map_or(0, |s| s.glyphs))?;
    let mut first = 0;
    let mut widest = 0.0f32;
    let mut rtl_lines = Vec::new();
    let mut reshaped = Runs::default();
    let mut top = 0.;
    for line in 0..=broken.line {
        let rest = &items.as_slice()[first..broken.visible];
        let len = rest.partition_point(|c| c.line == line);
        let mut clusters = &runs.clusters[first..first + len];
        let mut source = &runs.glyphs;
        // Breaking a joining pair changes the forms on both sides. Keep the
        // original paragraph levels even when the new line begins in digits.
        if let (Some(head), Some(tail)) = (clusters.first(), clusters.last())
            && (head.unsafe_before
                || runs.clusters.get(first + len).is_some_and(|c| c.unsafe_before)
                || (!spans.is_empty() && (head.level.is_rtl() || tail.level.is_rtl()) && broken.line > 0))
        {
            reshaped.glyphs.clear();
            reshaped.clusters.clear();
            let levels = bidi.get_or_insert_with(|| BidiInfo::new(text, None));
            let bounds = head.bytes.start..tail.bytes.end;
            for group in clusters.chunk_by(|a, b| span_at(a) == span_at(b)) {
                let range = group[0].bytes.start..group[group.len() - 1].bytes.end;
                let (family, weight, axes, size) = spans
                    .get(span_at(&group[0]))
                    .map_or((base.0, base.1, base.2, px), |s| (s.family, s.weight, s.axes, s.px));
                let (face, fallbacks) = fonts.faces(&text[range.clone()], family, weight, axes);
                shape_range::<false>(
                    face,
                    fallbacks,
                    levels,
                    size,
                    range,
                    head.base,
                    (!spans.is_empty()).then(|| bounds.clone()),
                    &mut reshaped,
                );
            }
            clusters = &reshaped.clusters;
            source = &reshaped.glyphs;
        }
        let rtl = clusters.first().is_some_and(|c| c.base.is_rtl());
        let cell_start = cells.len();
        let (line_height, line_ascent) = if spans.is_empty() || clusters.is_empty() {
            (height, ascent)
        } else {
            let mut above = 0f32;
            let mut below = 0f32;
            for c in clusters {
                let span = &spans[span_at(c)];
                above = above.max(span.ascent);
                below = below.max(span.height - span.ascent);
            }
            let line_height = requested.unwrap_or(0.).max(above + below);
            (line_height, above + (line_height - above - below) * 0.5)
        };
        if spans.is_empty() {
            top = line as f32 * height;
        }
        let baseline = top + line_ascent;
        let trailing = trailing_width(text, clusters, tracking);
        let suffix = broken.suffix.filter(|_| line == broken.line);
        let mut x = 0.;
        let line_start = glyphs.len();
        for i in visual_order(text, clusters, |_| {}) {
            let c = &clusters[i];
            let part = &text[c.bytes.clone()];
            let space = matches!(part, " " | "\t");
            let gap = gap_after(text, clusters, i, tracking(c), suffix.is_some());
            let advance = c.advance + gap;
            if track {
                let count = part.graphemes(true).count();
                let from = cells.len();
                for (j, (offset, g)) in part.grapheme_indices(true).enumerate() {
                    let i = if c.level.is_rtl() { count - j - 1 } else { j };
                    let start = c.bytes.start + offset;
                    cells.push(super::Cell {
                        start,
                        end: start + g.len(),
                        span: span_at(c),
                        level: c.level.number(),
                        glyph_end: glyphs.len() + if space { 0 } else { c.glyphs.len() },
                        left: x + advance * i as f32 / count as f32,
                        right: x + advance * (i + 1) as f32 / count as f32,
                        top,
                        bottom: top + line_height,
                    });
                }
                if c.level.is_rtl() {
                    cells[from..].reverse();
                }
            }
            if space {
                x += advance;
                continue;
            }
            // The gap follows the cluster in logical order, on the left for RTL.
            if c.level.is_rtl() { x += gap; }
            for g in &source[c.glyphs.clone()] {
                glyphs.push(
                    scratch,
                    Placed {
                        glyph: g.id,
                        fallback: g.fallback,
                        x: x + g.dx,
                        baseline: baseline - g.dy,
                    },
                )?;
                x += g.advance;
            }
            if !c.level.is_rtl() { x += gap; }
            // Use the actual next pen for the shared edge. Adding the gap
            // before the glyph advance can overlap the next link by one ULP.
            if !spans.is_empty() && let Some(last) = cells.last_mut() {
                last.right = x;
            }
        }
        let mut width = x - trailing;
        if let Some(super::Marker { glyph, glyphs: count, step, .. }) = suffix {
            let start = if rtl { -marker } else { x };
            if !rtl && !spans.is_empty() {
                super::stop_links_at_marker(&mut cells[cell_start..], top, start);
            }
            width += marker;
            for i in 0..count {
                glyphs.push(
                    scratch,
                    Placed {
                        glyph,
                        fallback: 0,
                        x: start + i as f32 * step,
                        baseline,
                    },
                )?;
            }
            if rtl {
                glyphs.as_mut_slice()[line_start..].rotate_right(count);
                for cell in &mut cells[cell_start..] {
                    cell.glyph_end += count;
                }
            }
            // If only the marker fits, an empty cell list would make focus
            // replay it as the first hidden letter of the link.
            if track && (rtl || (cells.is_empty() && !spans.is_empty())) {
                cells.insert(
                    cell_start,
                    super::Cell {
                        start: text.len(),
                        end: text.len(),
                        glyph_end: line_start + count,
                        span: spans.len(),
                        level: u8::from(rtl),
                        left: start,
                        right: start + marker,
                        top,
                        bottom: top + line_height,
                    },
                );
            }
        }
        widest = widest.max(width);
        if rtl {
            rtl_lines.push((line_start..glyphs.len(), cell_start..cells.len(), x));
        }
        top += line_height;
        first += len;
    }
    for (range, bounds, right) in rtl_lines {
        for g in &mut glyphs.as_mut_slice()[range] {
            g.x += widest - right;
        }
        for cell in &mut cells[bounds] {
            cell.left += widest - right;
            cell.right += widest - right;
        }
    }
    Ok(TextLayout {
        #[cfg(not(target_os = "none"))]
        cells: scratch.put_slice(&cells)?,
        glyphs: glyphs.into_slice(),
        width: widest,
        min_width: broken.min_width,
        height: if spans.is_empty() {
            (broken.line + 1) as f32 * height
        } else {
            top
        },
        lines: broken.line + 1,
    })
}
