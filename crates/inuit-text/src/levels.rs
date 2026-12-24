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
}

impl<'a> Levels<'a> {
    // Mixed link replay assumes one grapheme per character. Keep combining
    // marks and other cluster continuations on the full boundary path.
    #[doc(hidden)]
    pub fn simple_label(text: &str) -> bool {
        text.chars().all(Self::simple_char)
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
            in_neutrals: false, symbols_end: 0, numeric_symbols: false }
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
