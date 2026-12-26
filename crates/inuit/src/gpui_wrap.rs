//! GPUI 0.2.2 wraps the shaped paragraph, keeping kerning within each span.
//! Use Inuit's clusters as the smallest movable unit, including for a word
//! wider than the box. A break must not separate a mark from its base.

use super::{Face, Full, Runs, SHAPINGS, Scratch, Shapings, Style, TextLayout};
use inuit_core::scratch::ScratchVec;
use inuit_text::{Placed, shaping::Cluster};

// GPUI on Linux shapes at Unicode line-break opportunities before it wraps.
// These are the common Latin punctuation classes, not a Unicode line breaker.
fn separates(left: char, right: char) -> bool {
    let dash = right == '—';
    if left.is_ascii_alphanumeric() {
        return dash;
    }
    // Backslash is a numeric prefix, unlike the forward slash.
    let affix = |ch: char| "$+\\£¤¥€±−%¢°".contains(ch);
    let letter = |ch: char| ch.is_alphabetic() || "#&*<=>@^_`~©®×÷≠·•™".contains(ch);
    let open = matches!(right, '(' | '[' | '{' | '¡' | '¿');
    match left {
        ')' | ']' => open || dash,
        '.' | ',' | ':' | ';' => open || dash || affix(right),
        '/' | '-' | '‐' | '‒' | '–' | '—' | '|' | '…' | '!' | '?' | '}' => {
            letter(right) || open || (dash && left != '—') || (left != '}' && affix(right))
                // Keep a fraction or negative sign with the next digit.
                || (!matches!(left, '/' | '-') && right.is_ascii_digit())
        }
        _ => (affix(left) && (affix(right) || dash)) || (dash && letter(left)),
    }
}

#[derive(Default)]
pub(super) struct State {
    pub points: Box<[(u32, f32)]>,
    pub recent: Option<Box<[u32; SHAPINGS]>>,
}

// Keep a span only after seeing it again, so a changing suffix does not
// displace a whole label on every edit. A hit still checks the full key.
fn repeated(cache: &mut Shapings, span: &str, style: &Style) -> bool {
    let Some(state) = &mut cache.gpui else { return false };
    if state.recent.is_none() {
        state.recent = Some(Box::new([0; SHAPINGS]));
        cache.grew(size_of::<[u32; SHAPINGS]>() as isize);
    }
    let Some(recent) = cache.gpui.as_mut().and_then(|s| s.recent.as_mut()) else {
        return false;
    };
    let hash = Shapings::hash(span, style.font_size, style.font_weight, style.family);
    std::mem::replace(&mut recent[hash as usize % SHAPINGS], hash as u32) == hash as u32
}

pub(super) fn spans(text: &str) -> Option<impl Iterator<Item = &str>> {
    if !text.is_ascii() && inuit_text::shaping::reordered_bytes(text).is_some() {
        return None;
    }
    let mut chars = text.char_indices();
    let mut previous = chars.next()?.1;
    let mut cuts = chars.filter_map(move |(at, right)| {
        let left = std::mem::replace(&mut previous, right);
        // CRLF is the only unbreakable ASCII pair and never a separator.
        (separates(left, right)
            && ((left.is_ascii() && right.is_ascii())
                || inuit_core::edit::is_grapheme_boundary(text, at)))
        .then_some(at)
    });
    let first = cuts.next()?;
    let mut start = 0;
    Some(
        [first].into_iter().chain(cuts).chain([text.len()]).map(move |end| {
            let span = &text[start..end];
            start = end;
            span
        }),
    )
}

// Shape each span once. Merely removing the last glyph's kerning would
// leave cross-boundary ligatures such as Geist's arrow for "->" intact.
pub(super) fn shape(
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    text: &str,
    style: &Style,
    points: f32,
    mut cache: Option<&mut Shapings>,
) -> Runs {
    if text.contains('\t') {
        // A tab depends on all earlier spans in the paragraph, so its
        // advance cannot be shared through the independent span cache.
        let mut append = inuit_text::shaping::logical_span_shaper(face, fallbacks, 1.);
        let mut runs = Runs::default();
        if let Some(parts) = spans(text) {
            let mut start = 0;
            for part in parts {
                append(part, start, &mut runs);
                start += part.len();
            }
        } else {
            append(text, 0, &mut runs);
        }
        // cosmic-text finds the distance to the next stop in em units,
        // then scales each advance separately, including that distance.
        let mut pen = 0f32;
        for c in &mut runs.clusters {
            let part = &text[c.bytes.clone()];
            if part.ends_with('\n') {
                pen = 0.;
            } else if part == "\t" && c.advance > 0. {
                c.advance = ((pen / c.advance).floor() + 1.) * c.advance - pen;
                pen += c.advance;
                c.advance *= points;
            } else {
                c.advance = 0.;
                for g in &mut runs.glyphs[c.glyphs.clone()] {
                    pen += g.advance;
                    g.advance *= points;
                    g.dx *= points;
                    g.dy *= points;
                    c.advance += g.advance;
                }
            }
        }
        return runs;
    }
    let mut append = inuit_text::shaping::logical_span_shaper(face, fallbacks, points);
    let Some(parts) = spans(text) else {
        let mut runs = Runs::default();
        append(text, 0, &mut runs);
        return runs;
    };
    let count = text.chars().count();
    let mut runs = Runs {
        glyphs: Vec::with_capacity(count),
        clusters: Vec::with_capacity(count),
    };
    let mut start = 0;
    let mut shared = false;
    for span in parts {
        let cached = if let Some(cache) = cache.as_deref_mut()
            && repeated(cache, span, style)
        {
            cache.kept(span, style, points, |_| {
                let mut runs = Runs::default();
                append(span, 0, &mut runs);
                runs
            })
        } else {
            append(span, start, &mut runs);
            start += span.len();
            continue;
        };
        // A cached span numbers bytes and glyphs from zero.
        let shaped = match &cached {
            Ok(entry) => {
                shared = true;
                &entry.runs
            }
            Err(large) => large,
        };
        let offset = runs.glyphs.len();
        runs.glyphs.extend_from_slice(&shaped.glyphs);
        runs.clusters.extend(shaped.clusters.iter().cloned().map(|mut c| {
            c.bytes.start += start;
            c.bytes.end += start;
            c.glyphs.start += offset;
            c.glyphs.end += offset;
            c
        }));
        start += span.len();
    }
    if shared && let Some(cache) = cache {
        cache.has_spans = true;
    }
    runs
}

// The binding treats identifiers, contractions and decimal numbers as words.
fn word(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(ch, '\u{c0}'..='\u{24f}' | '\u{400}'..='\u{4ff}'
            | '-' | '_' | '.' | '\'' | '$' | '%' | '@' | '#' | '^' | '~' | ',' | '=' | ':' | '⋯')
}

pub(super) fn layout<'a>(
    face: &Face<'_>,
    text: &str,
    style: &Style,
    room: f32,
    scale: f32,
    runs: &Runs,
    scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    let natural = face.line_height() * style.font_size;
    let height = style.line_height.unwrap_or(natural);
    let ascent = face.ascent() * style.font_size + (height - natural) * 0.5;
    let mut glyphs = ScratchVec::with_capacity(scratch, runs.glyphs.len())?;
    let mut lines = 0;
    let mut width = 0f32;
    let mut min_width = 0f32;
    // Accumulate paragraph pens in logical points. Adding device pixels first
    // can change an exact fit on later rows. Tabs keep their paragraph stops.
    let mut place = |row: &[Cluster], origin: f32| -> Result<(), Full> {
        let baseline = lines as f32 * height + ascent;
        let mut pen = origin;
        for cluster in row {
            let mut x = pen - origin;
            pen += cluster.advance;
            if &text[cluster.bytes.clone()] == " " {
                continue;
            }
            for g in &runs.glyphs[cluster.glyphs.clone()] {
                glyphs.push(
                    scratch,
                    Placed {
                        glyph: g.id,
                        fallback: g.fallback,
                        x: (x + g.dx) * scale,
                        baseline: baseline - g.dy * scale,
                    },
                )?;
                x += g.advance;
            }
        }
        lines += 1;
        Ok(())
    };

    let limit = room / scale;
    for paragraph in runs.clusters.split(|c| text[c.bytes.clone()].ends_with('\n')) {
        let (mut start, mut origin) = (0, 0.);
        let mut candidate = None;
        let (mut seen, mut space) = (false, false);
        let (mut x, mut piece) = (0., 0.);
        let (mut total, mut span, mut previous) = (0., 0., ' ');
        for (i, c) in paragraph.iter().enumerate() {
            let ch = text[c.bytes.clone()].chars().next().unwrap();
            // A separate zero-width CR before LF must not add a blank line
            // when the last cluster already overflows an empty row.
            if ch == '\r' {
                continue;
            }
            if ch != ' ' && seen && (space || !word(ch)) {
                candidate = Some((i, x));
                min_width = min_width.max(piece);
                piece = 0.;
            }
            // Interior boundaries use the next glyph's pen. For the final
            // boundary GPUI uses cosmic-text's line width, a sum of word
            // widths with each blank counted as its own word.
            if ch.is_whitespace() || previous.is_whitespace() || separates(previous, ch) {
                total += span;
                span = 0.;
            }
            previous = ch;
            span += c.advance;
            let next = if i + 1 == paragraph.len() { total + span } else { x + c.advance };
            space = ch == ' ';
            if !space {
                seen = true;
                piece += (next - x) * scale;
            }

            // Test the next pen even for a space. An overflowing space can
            // move the preceding word; the next word is not a candidate yet.
            if next - origin > limit && i > start {
                let (cut, pen) = candidate.take().unwrap_or((i, x));
                place(&paragraph[start..cut], origin)?;
                start = cut;
                origin = pen;
            }
            x = next;
        }
        place(&paragraph[start..], origin)?;
        min_width = min_width.max(piece);
        width = width.max((x * scale).min(room));
    }
    Ok(TextLayout {
        width,
        min_width,
        height: lines as f32 * height,
        lines,
        glyphs: glyphs.into_slice(),
        cells: &[],
    })
}
