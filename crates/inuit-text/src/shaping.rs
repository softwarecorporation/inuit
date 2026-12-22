//! Horizontal OpenType shaping. Keep clusters in source order until we know
//! the line breaks. Glyphs *inside* each cluster stay in HarfRust's order.
use super::{Face, FontError, Full, Placed, Scratch, ScratchVec, Shaped, TextLayout, break_lines};
use alloc::vec::Vec;
use core::ops::Range;
use harfrust::{Direction, FontRef, ShaperData, ShaperInstance, Tag, UnicodeBuffer, Variation};
use unicode_bidi::{BidiInfo, Level};
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Font<'a> {
    font: FontRef<'a>,
    data: ShaperData,
    instance: ShaperInstance,
}

impl<'a> Font<'a> {
    pub(super) fn new(bytes: &'a [u8], index: u32, weight: u16) -> Result<Self, FontError> {
        let font = FontRef::from_index(bytes, index).map_err(|_| FontError::BadFont)?;
        let data = ShaperData::new(&font);
        let instance = ShaperInstance::from_variations(
            &font,
            [Variation {
                tag: Tag::new(b"wght"),
                value: weight.into(),
            }],
        );
        Ok(Self { font, data, instance })
    }
}

/// Horizontal glyph metrics in device pixels, before adding the pen position.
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
#[derive(Debug)]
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
    shape_paragraphs(face, fallbacks, &BidiInfo::new(text, None), px, out);
}

fn shape_paragraphs(face: &Face<'_>, fallbacks: &[Face<'_>], bidi: &BidiInfo<'_>, px: f32, out: &mut Runs) {
    out.glyphs.clear();
    out.clusters.clear();
    for para in &bidi.paragraphs {
        shape_range(face, fallbacks, bidi, px, para.range.clone(), para.level, out);
    }
}

fn shape_range(
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    bidi: &BidiInfo<'_>,
    px: f32,
    range: Range<usize>,
    base: Level,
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
        out.run(source, text, bytes, px, run);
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
    fn run(&mut self, face: &Face<'_>, text: &str, bytes: Range<usize>, px: f32, run: Run) {
        let part = &text[bytes.clone()];
        if part.starts_with(char::is_control) {
            let advance = if part == "\t" {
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
        let font = &face.font;
        let shaper = font.data.shaper(&font.font).instance(Some(&font.instance)).build();
        let mut buffer = UnicodeBuffer::new();
        for (offset, grapheme) in part.grapheme_indices(true) {
            for ch in grapheme.chars() {
                buffer.add(ch, offset as u32);
            }
        }
        buffer.set_direction(if run.level.is_rtl() {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        if let Ok(script) = run.script.short_name().parse() {
            buffer.set_script(script);
        }
        let shaped = shaper.shape(buffer, Default::default());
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
            // Keep nominal width and adjustment separate when converting to
            // pixels, as the guest and the three-dot clamp marker do.
            let nominal = face
                .face
                .glyph_hor_advance(ttf_parser::GlyphId(info.glyph_id as u16))
                .unwrap_or(0);
            let advance = f32::from(nominal) * face.per_unit * px
                + (pos.x_advance - i32::from(nominal)) as f32 * face.per_unit * px;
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
    }
}

fn visual_order(text: &str, clusters: &[Cluster]) -> Vec<usize> {
    let mut levels: Vec<_> = clusters.iter().map(|c| c.level).collect();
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
    // The line width excludes trailing spaces. In RTL they sit to the
    // left of the origin, just as in layout_lines.
    let mut pen = if runs.clusters.first().is_some_and(|c| c.base.is_rtl()) {
        -trailing_width(text, &runs.clusters)
    } else {
        0.
    };
    let mut result = Vec::new();
    let mut bytes = visual_bytes(text).into_iter();
    for index in visual_order(text, &runs.clusters) {
        let c = &runs.clusters[index];
        let part = &text[c.bytes.clone()];
        let count = part.graphemes(true).count();
        for (i, byte) in bytes.by_ref().take(count).enumerate() {
            result.push(Stop {
                byte,
                x: pen + c.advance * i as f32 / count as f32,
            });
        }
        pen += c.advance;
    }
    if let Some(byte) = bytes.next() {
        result.push(Stop { byte, x: pen });
    }
    result.sort_by_key(|s| s.byte);
    result
}

/// Grapheme boundaries in visual order. This also works between an edit and
/// the next frame, when the old glyphs no longer describe the field.
pub fn visual_bytes(text: &str) -> Vec<usize> {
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
    BidiInfo::reorder_visual(&levels)
        .into_iter()
        .map(|i| bytes[i])
        .collect()
}

fn trailing_width(text: &str, clusters: &[Cluster]) -> f32 {
    clusters
        .iter()
        .rev()
        .take_while(|c| matches!(&text[c.bytes.clone()], " " | "\t" | "\n"))
        .map(|c| c.advance)
        .sum()
}

pub(super) fn layout_lines<'a>(
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    text: &str,
    px: f32,
    max_width: f32,
    height: Option<f32>,
    clamp: u32,
    scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    let mut runs = Runs::default();
    let bidi = BidiInfo::new(text, None);
    shape_paragraphs(face, fallbacks, &bidi, px, &mut runs);
    let mut items = ScratchVec::with_capacity(scratch, runs.clusters.len())?;
    for c in &runs.clusters {
        let part = &text[c.bytes.clone()];
        items.push(
            scratch,
            Shaped {
                advance: c.advance,
                space: matches!(part, " " | "\t"),
                newline: part.ends_with('\n'),
                soft: matches!(part, "\"" | "," | ":" | "-" | "/"),
                ..Shaped::default()
            },
        )?;
    }
    let broken = break_lines(face, fallbacks, px, max_width, clamp, &mut items, true);
    let natural = face.line_height() * px;
    let height = height.unwrap_or(natural);
    let ascent = face.ascent() * px + (height - natural) * 0.5;
    let mut glyphs = ScratchVec::with_capacity(scratch, runs.glyphs.len() + broken.suffix.map_or(0, |s| s.1))?;
    let mut first = 0;
    let mut widest = 0.0f32;
    let mut rtl_lines = Vec::new();
    let mut reshaped = Runs::default();
    for line in 0..=broken.line {
        let rest = &items.as_slice()[first..broken.visible];
        let len = rest.partition_point(|c| c.line == line);
        let mut clusters = &runs.clusters[first..first + len];
        let mut source = &runs.glyphs;
        // Breaking a joining pair changes the forms on both sides. Keep the
        // original paragraph levels even when the new line begins in digits.
        if let (Some(head), Some(tail)) = (clusters.first(), clusters.last())
            && (head.unsafe_before || runs.clusters.get(first + len).is_some_and(|c| c.unsafe_before))
        {
            reshaped.glyphs.clear();
            reshaped.clusters.clear();
            shape_range(
                face,
                fallbacks,
                &bidi,
                px,
                head.bytes.start..tail.bytes.end,
                head.base,
                &mut reshaped,
            );
            clusters = &reshaped.clusters;
            source = &reshaped.glyphs;
        }
        let rtl = clusters.first().is_some_and(|c| c.base.is_rtl());
        let baseline = ascent + line as f32 * height;
        let trailing = trailing_width(text, clusters);
        let mut x = 0.;
        let line_start = glyphs.len();
        for i in visual_order(text, clusters) {
            let c = &clusters[i];
            if matches!(&text[c.bytes.clone()], " " | "\t") {
                x += c.advance;
                continue;
            }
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
        }
        let mut width = x - trailing;
        if let Some((glyph, count, _, step)) = broken.suffix.filter(|_| line == broken.line) {
            let marker = (count - 1) as f32 * step + face.advance(glyph) * px;
            let start = if rtl { -marker } else { x };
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
            }
        }
        widest = widest.max(width);
        if rtl {
            rtl_lines.push((line_start..glyphs.len(), x));
        }
        first += len;
    }
    for (range, right) in rtl_lines {
        for g in &mut glyphs.as_mut_slice()[range] {
            g.x += widest - right;
        }
    }
    Ok(TextLayout {
        glyphs: glyphs.into_slice(),
        width: widest,
        min_width: broken.min_width,
        height: (broken.line + 1) as f32 * height,
        lines: broken.line + 1,
    })
}
