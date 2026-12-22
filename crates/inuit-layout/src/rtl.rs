//! Plain single-line fields only. Keep one visual cell per grapheme so the
//! scene can paint a selection even when it cuts through a number.

use inuit_core::{edit::grapheme_boundary, scratch::{Full, Scratch, ScratchVec}, tree::Node};
use inuit_text::{Cell, Face, Placed, TextLayout};

// With one word of each script, the space takes the paragraph level.
// Both orders put Latin on the left and Hebrew on the right.
pub(super) struct Mixed<'a> {
    latin: &'a str,
    hebrew: &'a str,
    rtl: bool,
}

pub(super) fn mixed(text: &str, rtl: bool) -> Option<Mixed<'_>> {
    let (first, second) = text.split_once(' ')?;
    let (latin, hebrew) = if rtl { (second, first) } else { (first, second) };
    (!latin.is_empty() && !hebrew.is_empty() && latin.bytes().all(|b| b.is_ascii_alphabetic())
        && hebrew.chars().all(|c| matches!(c, 'א'..='ת'))).then_some(Mixed { latin, hebrew, rtl })
}

impl Mixed<'_> {
    pub(super) fn place<'a>(&self, face: &Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
        let style = &node.style;
        let styled = face.varied(style.font_weight, style.axes);
        let face = styled.as_ref().unwrap_or(face);
        let n = self.hebrew.chars().count();
        let glyphs = scratch.put_slice_mut(laid.glyphs)?;
        if self.rtl { glyphs.rotate_left(n); }
        let (latin, hebrew) = glyphs.split_at_mut(glyphs.len() - n);
        hebrew.reverse();
        let origin = latin.first().map_or(0., |g| g.x);
        for g in latin.iter_mut() { g.x -= origin; }
        let mut cells = ScratchVec::with_capacity(scratch, self.latin.len() + 1 + n)?;
        let offset = if self.rtl { self.hebrew.len() + 1 } else { 0 };
        let mut x = 0.;
        // The tracking gap belongs to the preceding cluster, even when
        // its two caret cells divide a ligature at the end of the word.
        let latin_text = if self.rtl { self.latin } else { node.text.split_at(self.latin.len() + 1).0 };
        for &c in inuit_text::plain_cells(face, latin_text, style, f32::INFINITY, scratch)?.iter().take(self.latin.len()) {
            x = c.right;
            cells.push(scratch, Cell { start: offset + c.start, end: offset + c.end,
                level: if self.rtl { 2 } else { 0 }, ..c })?;
        }
        let space = if self.rtl { self.hebrew.len() } else { self.latin.len() };
        let right = x + face.advance(face.glyph(' ')) * style.font_size + style.letter_spacing;
        cells.push(scratch, Cell { start: space, end: space + 1, left: x, right, level: self.rtl as u8,
            top: 0., bottom: laid.height, glyph_end: latin.len(), span: 0 })?;
        x = right;
        let offset = if self.rtl { 0 } else { space + 1 };
        for (i, ((at, ch), g)) in self.hebrew.char_indices().rev().zip(hebrew).enumerate() {
            let start = offset + at;
            let end = start + ch.len_utf8();
            let left = x;
            if end < node.text.len() { x += style.letter_spacing; }
            g.x = x;
            x += face.advance(g.glyph) * style.font_size;
            cells.push(scratch, Cell { start, end, left, right: x, level: 1, top: 0., bottom: laid.height,
                glyph_end: latin.len() + i + 1, span: 0 })?;
        }
        laid.glyphs = glyphs;
        laid.width = x;
        Ok(cells.into_slice())
    }
}

// Hebrew needs no joining. Also allow an isolated RTL letter, but leave
// mixed scripts and explicit embeddings to the ordinary plain path.
pub(super) fn simple_cells(text: &str, glyphs: usize) -> Option<usize> {
    if let Some(latin) = text.strip_prefix(['\u{200f}', '\u{61c}']) {
        return (!latin.is_empty() && latin.bytes().all(|b| b.is_ascii_alphanumeric()) && latin.len() == glyphs)
            .then_some(latin.len() + 1);
    }
    let mut hebrew = false;
    let mut isolated = false;
    let mut attached = false;
    let mut ink = 0;
    let mut cells = 0;
    for ch in text.chars() {
        if ch != ' ' { ink += 1; }
        match ch {
            ' ' | '0'..='9' => attached = false,
            'א'..='ת' if !isolated => { hebrew = true; attached = true; }
            '\u{300}'..='\u{36f}' | '\u{591}'..='\u{5bd}' | '\u{5bf}' | '\u{5c1}' | '\u{5c2}'
                | '\u{5c4}' | '\u{5c5}' | '\u{5c7}' if attached => continue,
            _ if !hebrew && !isolated && ch.is_alphabetic() => isolated = true,
            _ => return None,
        }
        cells += 1;
    }
    ((hebrew || isolated) && ink == glyphs).then_some(cells)
}

pub(super) fn place<'a>(face: &Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, cell_count: usize, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let text = node.text;
    let style = &node.style;
    let mut cells = ScratchVec::with_capacity(scratch, cell_count)?;
    // A leading right-to-left mark moves after the Latin run. The ink and
    // kerning stay in place; only the run's outer insertion points change.
    if let Some(latin) = text.strip_prefix(['\u{200f}', '\u{61c}']) {
        let offset = text.len() - latin.len();
        let mut left = 0.;
        for i in 0..latin.len() {
            let right = laid.glyphs.get(i + 1).map_or(laid.width, |next| next.x);
            cells.push(scratch, Cell { start: offset + i, end: offset + i + 1, left, right,
                top: 0., bottom: laid.height, level: 2, glyph_end: i + 1, span: 0 })?;
            left = right;
        }
        cells.push(scratch, Cell { start: 0, end: offset, left, right: left, top: 0., bottom: laid.height,
            level: 1, glyph_end: latin.len(), span: 0 })?;
        return Ok(cells.into_slice());
    }
    let styled = face.varied(style.font_weight, style.axes);
    let face = styled.as_ref().unwrap_or(face);
    let space = face.advance(face.glyph(' ')) * style.font_size;
    let mut glyphs = ScratchVec::with_capacity(scratch, laid.glyphs.len())?;
    // Trailing spaces are selectable to the left of the line origin.
    let trailing = text.len() - text.trim_end_matches(' ').len();
    let mut x = -(trailing as f32 * (space + style.letter_spacing));
    let mut source = laid.glyphs;
    let mut rest = text;
    let mut word = 0.;
    laid.min_width = 0.;
    while let Some((at, ch)) = rest.char_indices().next_back() {
        let number = ch.is_ascii_digit();
        let start = if number { rest.trim_end_matches(|c: char| c.is_ascii_digit()).len() }
            else { grapheme_boundary(text, at) };
        let end = rest.len();
        let (prefix, part) = rest.split_at(start);
        rest = prefix;
        // Only spaces omit ink in this alphabet. Digits stay in source order.
        let count = if ch == ' ' { 0 } else { part.chars().count() };
        let (before, ink) = source.split_at(source.len() - count);
        source = before;
        for i in 0..if number { count } else { 1 } {
            let start = start + i;
            let end = if number { start + 1 } else { end };
            let gap = if end < text.len() { style.letter_spacing } else { 0. };
            let left = x;
            let cluster = if number { ink.get(i..=i).expect("one glyph per digit") } else { ink };
            if let Some((base, marks)) = cluster.split_first() {
                if !number { x += gap; }
                let first = glyphs.len();
                for &glyph in cluster {
                    glyphs.push(scratch, Placed { x: x + (glyph.x - base.x), ..glyph })?;
                }
                if !marks.is_empty() {
                    let placed = glyphs.as_mut_slice().get_mut(first..).expect("placed cluster");
                    face.position_hebrew(part, placed, style.font_size);
                }
                // Use nominal advances rather than applying Latin pair
                // kerning to a number embedded in the RTL script.
                let advance = face.advance(base.glyph) * style.font_size;
                x += advance;
                word += advance;
                laid.min_width = laid.min_width.max(word);
                word += style.letter_spacing;
                if number { x += gap; }
            } else {
                x += space + gap;
                word = 0.;
            }
            cells.push(scratch, Cell { start, end, left, right: x, top: 0., bottom: laid.height,
                level: if number { 2 } else { 1 }, glyph_end: glyphs.len(), span: 0 })?;
        }
    }
    laid.width = x.max(0.);
    laid.glyphs = glyphs.into_slice();
    Ok(cells.into_slice())
}

// At a run's outer boundaries the paragraph direction wins. Only interior
// stops follow the embedded direction, as in the host's visual_bytes.
pub(super) fn stops(cells: &[Cell]) -> impl Iterator<Item = (&Cell, f32)> {
    let ltr = cells.first().is_some_and(|c| c.level == 0);
    cells.chunk_by(|a, b| a.level == b.level).flat_map(move |run| {
        run.iter().enumerate().map(move |(i, c)| {
            let x = match c.level {
                2 if i == 0 => run.last().map_or(c.right, |last| last.right),
                1 if ltr && i + 1 == run.len() => run.first().map_or(c.left, |first| first.left),
                1 => c.right,
                _ => c.left,
            };
            (c, x)
        })
    })
}

pub(super) fn pen(cells: &[Cell], byte: usize) -> f32 {
    if let Some((_, x)) = stops(cells).find(|(c, _)| c.start <= byte && byte < c.end) { return x; }
    let ltr = cells.first().is_some_and(|c| c.level == 0);
    if ltr { cells.last().map_or(0., |c| c.right) } else { cells.first().map_or(0., |c| c.left) }
}
