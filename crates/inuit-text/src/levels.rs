// For Hebrew, Latin and decimal digits, a number after Hebrew belongs to
// the RTL run but reads left to right (level 2). Spaces see that number as
// right-facing context, not as a change of the last strong letter.
#[derive(Clone)]
pub struct Levels<'a> {
    bytes: &'a [u8],
    base: bool,
    strong: bool,
    right: bool,
    in_neutrals: bool,
    symbols_end: usize,
    numeric_symbols: bool,
    script_end: usize,
    hebrew_source: Option<usize>,
}

impl<'a> Levels<'a> {
    // Mixed link replay assumes one grapheme per character. Keep combining
    // marks and other cluster continuations on the full boundary path.
    #[doc(hidden)]
    pub fn simple_label(text: &str) -> bool {
        text.chars().all(Self::simple_char)
    }

    // Only a left-to-right paragraph can fold its final joiners into the
    // preceding cell without changing the order of the visible glyphs.
    #[doc(hidden)]
    pub fn simple_rows(text: &str) -> bool {
        text.split_inclusive('\n').all(|part| {
            let Some(row) = part.strip_suffix('\n') else { return Self::simple_label(part) };
            let body = row.trim_end_matches('\u{200d}');
            Self::simple_label(body) && (body == row || !body.is_empty() && !body.ends_with([' ', '\t'])
                && !body.chars().any(|c| matches!(c, 'א'..='ת')))
        })
    }

    fn simple_char(c: char) -> bool {
        c.is_ascii_alphanumeric()
            || matches!(c, ' ' | '\t' | ',' | '.' | '+' | '-' | '$' | '%' | '#' | '₪' | '€' | '£' | '−' | 'א'..='ת' | 'À'..='Ö' | 'Ø'..='ö' | 'ø'..='ÿ')
    }

    // Fields keep missing marks at the base's insertion point. Inline
    // shaping with glyph classes instead gives .notdef its own advance.
    #[doc(hidden)]
    pub fn marked_label(face: &super::Face<'_>, text: &str) -> bool {
        Self::marked(face, text, false)
    }

    #[doc(hidden)]
    pub fn marked_link(face: &super::Face<'_>, text: &str) -> bool {
        Self::marked(face, text, face.face.tables().gdef.is_some_and(|g| g.has_glyph_classes()))
    }

    fn marked(face: &super::Face<'_>, text: &str, missing: bool) -> bool {
        let mut latin = false;
        let mut hebrew = false;
        for c in text.chars() {
            if matches!(c, '\u{300}'..='\u{36f}') && latin { continue; }
            if !Self::simple_char(c) { return false; }
            latin = c.is_ascii_alphabetic();
            hebrew |= matches!(c, 'א'..='ת');
        }
        hebrew && super::plain_chars(face, text, &[], false).all(|(_, _, c, _)| {
            if !matches!(c, '\u{300}'..='\u{36f}') { return true; }
            let id = face.glyph(c);
            if id == 0 { missing } else { face.advance(id) == 0. || face.is_mark(id) }
        })
    }

    pub fn new(text: &'a str, base: bool) -> Self {
        Self { bytes: text.as_bytes(), base, strong: base, right: base,
            in_neutrals: false, symbols_end: 0, numeric_symbols: false, script_end: 0, hebrew_source: None }
    }

    // Bidi context crosses spans, but the shaping script restarts in each
    // span. Leading digits inherit the next letter's script even when that
    // letter starts a new level. A level change between neutrals ends the
    // pending run first, as in shaping::shape_range.
    #[doc(hidden)]
    pub fn inline_at(&mut self, at: usize, end: usize) -> (u8, bool) {
        let level = self.at(at);
        let strong = |b: u8| matches!(b, 0xd7 | 0xc3..=0xc5) || b.is_ascii_alphabetic();
        let byte = self.bytes[at];
        if byte.is_ascii_control() {
            self.script_end = at + 1;
            self.hebrew_source = None;
        } else if strong(byte) {
            self.hebrew_source = (byte == 0xd7).then_some(at);
            self.script_end = end;
        } else if at >= self.script_end {
            self.script_end = end;
            self.hebrew_source = None;
            let mut ahead = self.clone();
            for i in at + 1..end.min(self.bytes.len()) {
                let next = self.bytes[i];
                if next & 0xc0 == 0x80 { continue; }
                if strong(next) {
                    self.hebrew_source = (next == 0xd7).then_some(i);
                    break;
                }
                if next.is_ascii_control() || ahead.at(i) != level {
                    self.script_end = i;
                    break;
                }
            }
        }
        (level, self.hebrew_source.is_some())
    }

    #[doc(hidden)]
    pub fn hebrew_source(&self) -> Option<usize> {
        self.hebrew_source
    }

    // Reshaping a line restarts its script, but keeps paragraph bidi levels.
    #[doc(hidden)]
    pub fn restart_script(&mut self) {
        self.script_end = 0;
    }

    // Follow source order so each neutral sequence needs only one lookahead.
    #[inline(never)]
    pub fn at(&mut self, at: usize) -> u8 {
        let bytes = self.bytes;
        // Only Hebrew letters start with this byte in the accepted alphabet.
        let hebrew = |byte: u8| byte == 0xd7;
        // Only £, ₪, € and − have these leads in the accepted alphabet.
        let punctuation = |b| matches!(b, b',' | b'.' | b'+' | b'-' | b'$' | b'%' | b'#' | 0xc2 | 0xe2);
        let neutral = |b| matches!(b, b' ' | b'\t') || punctuation(b) || matches!(b, 0x80..=0xbf);
        let Some((&byte, tail)) = bytes.get(at..).and_then(|s| s.split_first()) else {
            return u8::from(self.base);
        };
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
                let next = tail.iter().find(|&&b| !neutral(b));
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
