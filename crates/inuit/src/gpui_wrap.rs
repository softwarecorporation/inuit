//! GPUI 0.2.2 wraps the shaped paragraph, keeping kerning across soft breaks.
//! Use Inuit's clusters as the smallest movable unit, including for a word
//! wider than the box. A break must not separate a mark from its base.

use super::{Face, Full, Runs, Scratch, Style, TextLayout};
use inuit_core::scratch::ScratchVec;
use inuit_text::{Placed, shaping::Cluster};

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
    let next_pen = |x: f32, c: &Cluster| {
        let step = c.advance / scale;
        match &text[c.bytes.clone()] {
            "\t" if step > 0. => ((x / step).floor() + 1.) * step,
            // On Linux, letters after a slash or hyphen start a new shaping
            // segment, so the separator does not kern with the next letter.
            "/" | "-" | "‐"
                if text[c.bytes.end..].starts_with(char::is_alphabetic)
                    && let [g] = &runs.glyphs[c.glyphs.clone()]
                    && g.fallback == 0 =>
            {
                x + face.advance(g.id) * style.font_size / scale
            }
            _ => x + step,
        }
    };
    let mut place = |row: &[Cluster], origin: f32| -> Result<(), Full> {
        let baseline = lines as f32 * height + ascent;
        let mut pen = origin;
        for cluster in row {
            let mut x = (pen - origin) * scale;
            pen = next_pen(pen, cluster);
            if &text[cluster.bytes.clone()] == " " {
                continue;
            }
            for g in &runs.glyphs[cluster.glyphs.clone()] {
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
        lines += 1;
        Ok(())
    };

    let limit = room / scale;
    for paragraph in runs.clusters.split(|c| text[c.bytes.clone()].ends_with('\n')) {
        let (mut start, mut origin) = (0, 0.);
        let mut candidate = None;
        let (mut seen, mut space) = (false, false);
        let (mut x, mut piece) = (0., 0.);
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
            let next = next_pen(x, c);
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
