//! Direction for inline labels and plain single-line fields. Fields keep one
//! visual cell per grapheme so a selection can cut through a number.

use inuit_core::{edit::grapheme_boundary, scratch::{Full, Scratch, ScratchVec}, tree::Node};
use inuit_text::{Cell, Face, Placed, TextLayout};

#[derive(PartialEq, Eq)]
pub(super) enum FieldRun { Simple, Mixed, Unsupported }

// Layout and hit testing must agree on the alphabet handled by Levels.
pub(super) fn field_run(text: &str) -> FieldRun {
    let (mut latin_or_separator, mut hebrew) = (false, false);
    for ch in text.chars() {
        match ch {
            ' ' | '0'..='9' => (),
            ',' | '.' | '+' | '-' | '$' | '%' | '#' | '₪' | '€' | '£' | '−' | 'a'..='z' | 'A'..='Z'
                | '\u{fb00}'..='\u{fb06}' => latin_or_separator = true,
            'א'..='ת' => hebrew = true,
            _ => return FieldRun::Unsupported,
        }
    }
    if latin_or_separator && hebrew { FieldRun::Mixed } else { FieldRun::Simple }
}

// For Hebrew, Latin and decimal digits, a number after Hebrew belongs to
// the RTL run but reads left to right (level 2). Spaces see that number as
// right-facing context, not as a change of the last strong letter.
pub(super) struct Levels<'a> {
    bytes: &'a [u8],
    base: bool,
    strong: bool,
    right: bool,
    in_neutrals: bool,
    symbols_end: usize,
    numeric_symbols: bool,
}

impl<'a> Levels<'a> {
    pub(super) fn new(text: &'a str, base: bool) -> Self {
        Self { bytes: text.as_bytes(), base, strong: base, right: base,
            in_neutrals: false, symbols_end: 0, numeric_symbols: false }
    }

    // Share one direction walker between both label passes and field replay.
    #[inline(never)]
    pub(super) fn at(&mut self, at: usize) -> u8 {
        let bytes = self.bytes;
        // Only Hebrew letters start with this byte in the accepted alphabet.
        let hebrew = |byte: u8| byte == "א".as_bytes()[0];
        // Only £, ₪, € and − have these leads in the accepted alphabet.
        let punctuation = |b| matches!(b, b',' | b'.' | b'+' | b'-' | b'$' | b'%' | b'#' | 0xc2 | 0xe2);
        let neutral = |b| b == b' ' || punctuation(b) || matches!(b, 0x80..=0xbf);
        let byte = bytes[at];
        let number = if punctuation(byte) {
            if at >= self.symbols_end {
                let (len, joins) = inuit_inaug::number_run_of(bytes, at);
                self.symbols_end = at + len;
                self.numeric_symbols = joins;
            }
            self.numeric_symbols
        } else { byte.is_ascii_digit() };
        if !number && neutral(byte) {
            if self.right != self.base && !self.in_neutrals {
                let next = bytes[at..].iter().find(|&&b| !neutral(b));
                self.right = next.map_or(self.base, |b| if b.is_ascii_digit() { self.strong } else { hebrew(*b) });
            }
            self.in_neutrals = true;
        } else {
            self.in_neutrals = false;
            if !number { self.strong = hebrew(byte); }
            self.right = self.strong;
            if self.right && number { return 2; }
        }
        if self.right { 1 } else { 2 * u8::from(self.base) }
    }
}

// Trailing spaces are selectable to the left of an RTL line's origin.
fn rtl_origin(node: &Node<'_>, space: f32) -> f32 {
    let trailing = node.text.len() - node.text.trim_end_matches(' ').len();
    -(trailing as f32 * (space + node.style.letter_spacing))
}

pub(super) fn reorder<'a>(node: &Node<'_>, laid: &mut TextLayout<'a>, cells: &mut [Cell], space: f32, scratch: &mut Scratch<'a>) -> Result<(), Full> {
    let text = node.text.as_bytes();
    let base = u8::from(inuit_text::starts_right(node.text));
    let mut levels = Levels::new(node.text, base == 1);
    for c in cells.iter_mut() {
        c.level = levels.at(c.start);
    }
    // Reverse nested level-2 runs first so the enclosing RTL reversal
    // restores the reading order of digits and Latin ligatures.
    for group in cells.chunk_by_mut(|a, b| (a.level == 0) == (b.level == 0)) {
        if group[0].level == 0 { continue; }
        for run in group.chunk_by_mut(|a, b| a.level == b.level) {
            if run[0].level == 2 { run.reverse(); }
        }
        group.reverse();
    }

    let mut ink = ScratchVec::with_capacity(scratch, laid.glyphs.len())?;
    let mut x = if base == 1 { rtl_origin(node, space) } else { 0. };
    // Divide a ligature at its visual origin. Moving already rounded thirds
    // separately can put a midpoint click on the wrong side of a stop.
    for cluster in cells.chunk_by_mut(|a, b| a.glyph_end == b.glyph_end && text[a.start] != b' ' && text[b.start] != b' ') {
        let c = cluster[0];
        let count = cluster.len();
        let width = c.right - c.left;
        if text[c.start] != b' ' {
            let mut glyph = laid.glyphs[c.glyph_end - 1];
            glyph.x = x;
            if c.level == 1 && c.end < text.len() { glyph.x += node.style.letter_spacing; }
            ink.push(scratch, glyph)?;
        }
        let mut left = x;
        for (i, cell) in cluster.iter_mut().enumerate() {
            cell.glyph_end = ink.len();
            cell.left = left;
            left = if i + 1 == count { x + width } else { x + width * (i + 1) as f32 / count as f32 };
            cell.right = left;
        }
        x = left;
    }
    laid.glyphs = ink.into_slice();
    Ok(())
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
    let mut x = rtl_origin(node, space);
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
    cells.chunk_by(|a, b| (a.level == 0) == (b.level == 0)).flat_map(move |group| {
        let last = group[group.len() - 1].start;
        group.chunk_by(|a, b| a.level == b.level).flat_map(move |run| {
            run.iter().enumerate().map(move |(i, c)| {
                let x = match c.level {
                    2 if i == 0 => run[run.len() - 1].right,
                    1 if ltr && c.start == last => group[0].left,
                    1 => c.right,
                    _ => c.left,
                };
                (c, x)
            })
        })
    })
}

pub(super) fn pen(cells: &[Cell], byte: usize) -> f32 {
    if let Some((_, x)) = stops(cells).find(|(c, _)| c.start <= byte && byte < c.end) { return x; }
    end_pen(cells)
}

pub(super) fn end_pen(cells: &[Cell]) -> f32 {
    let ltr = cells.first().is_some_and(|c| c.level == 0);
    if ltr { cells.last().map_or(0., |c| c.right) } else { cells.first().map_or(0., |c| c.left) }
}
