//! A small reader for JSON, without a standard library.
//!
//! View IR and the context that binds it are JSON. This reader keeps the
//! document in a [`Scratch`] and borrows strings from the input when they have
//! no escapes. A document may not be nested more than [`MAX_DEPTH`] deep.
//! Floating-point numbers keep their first 19 digits. The live model also
//! retains the digits of 64-bit integers too large for a safe `f64` round trip.

use crate::scratch::{Full, Scratch, ScratchVec};
use core::cmp::Ordering;
use inuit_inaug::{IntegerPrefix, ModelNumber};

/// The deepest nesting of arrays and objects that is read.
pub const MAX_DEPTH: u8 = 48;

/// One value of a JSON document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Json<'a> {
    Null,
    Bool(bool),
    Num(f64),
    Str(&'a str),
    Arr(&'a [Json<'a>]),
    Obj(&'a [Field<'a>]),
}

/// One key and value of a JSON object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field<'a> {
    pub key: &'a str,
    pub value: Json<'a>,
}

impl<'a> Json<'a> {
    /// The value of a field of an object. Other kinds have no fields.
    pub fn field(self, key: &str) -> Option<Json<'a>> {
        let Json::Obj(fields) = self else { return None };
        fields.iter().find(|field| field.key == key).map(|field| field.value)
    }

    /// The fields of an object. Other kinds have none.
    pub fn fields(self) -> &'a [Field<'a>] {
        match self {
            Json::Obj(fields) => fields,
            _ => &[],
        }
    }

    /// The text of a string.
    pub fn str(self) -> Option<&'a str> {
        match self {
            Json::Str(text) => Some(text),
            _ => None,
        }
    }

    /// The value of a number.
    pub fn num(self) -> Option<f64> {
        match self {
            Json::Num(value) => Some(value),
            _ => None,
        }
    }

    /// The value of `true` or `false`.
    pub fn bool(self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(value),
            _ => None,
        }
    }

    /// The values of an array. Other kinds are empty.
    pub fn arr(self) -> &'a [Json<'a>] {
        match self {
            Json::Arr(items) => items,
            _ => &[],
        }
    }
}

/// Model data needs an exact integer for binding and comparison. Keep this
/// separate from the public `Json` tree, including the classes in a `Node`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Model<'a> {
    Null,
    Bool(bool),
    Num(f64),
    // Preserve the scanner's rounding for existing bindings and geometry.
    // Progress needs the same decimal conversion as a numeric string.
    Decimal { scanned: f64, precise: f64 },
    Integer(&'a str, IntegerPrefix),
    Str(&'a str),
    Arr(&'a [Self]),
    Obj(&'a [(&'a str, Self)]),
}

const _: () = {
    assert!(size_of::<Model>() == size_of::<Json>());
    assert!(align_of::<Model>() == align_of::<Json>());
    assert!(size_of::<(&str, Model)>() == size_of::<Field>());
    assert!(align_of::<(&str, Model)>() == align_of::<Field>());
};

impl<'a> Model<'a> {
    fn float(raw: &[u8], scanned: f64) -> Self {
        if raw.contains(&b'.')
            && let Ok(text) = core::str::from_utf8(raw)
            && let Ok(precise) = text.parse::<f64>()
            && precise != scanned
        {
            return Self::Decimal { scanned, precise };
        }
        Self::Num(scanned)
    }

    pub(crate) fn field(self, key: &str) -> Option<Self> {
        let Self::Obj(fields) = self else { return None };
        fields.iter().find(|(name, _)| *name == key).map(|(_, value)| *value)
    }

    pub(crate) fn str(self) -> Option<&'a str> {
        if let Self::Str(text) = self { Some(text) } else { None }
    }

    pub(crate) fn arr(self) -> &'a [Self] {
        if let Self::Arr(items) = self { items } else { &[] }
    }

    /// Geometry and positions keep the reader's original rounding, even for a
    /// 20-digit unsigned integer whose last digit the floating reader drops.
    pub(crate) fn num(self) -> Option<f64> {
        match self {
            Self::Num(value) | Self::Decimal { scanned: value, .. } => Some(value),
            Self::Integer(text, _) => Reader { source: text.as_bytes(), pos: 0, escaped: None }.number().ok(),
            _ => None,
        }
    }

    /// Interaction and style flags read scalars like the ones in View IR.
    pub(crate) fn scalar(self) -> Json<'a> {
        match self {
            Self::Str(s) => Json::Str(s),
            Self::Bool(b) => Json::Bool(b),
            _ => self.num().map_or(Json::Null, Json::Num),
        }
    }

    pub(crate) fn compare(self, other: Self) -> Option<Ordering> {
        // Crepus compares null as empty text, before even a negative number.
        match (self, other) {
            (Self::Null, Self::Null) => return Some(Ordering::Equal),
            (Self::Null, Self::Num(_) | Self::Decimal { .. } | Self::Integer(..)) => {
                return Some(Ordering::Less);
            }
            (Self::Num(_) | Self::Decimal { .. } | Self::Integer(..), Self::Null) => {
                return Some(Ordering::Greater);
            }
            _ => {}
        }
        let number = |v| match v {
            Self::Integer(text, prefix) => Some(ModelNumber::Integer(text, prefix)),
            Self::Num(n) | Self::Decimal { scanned: n, .. } => Some(ModelNumber::Float(n)),
            _ => None,
        };
        number(self)?.compare(number(other)?)
    }
}

impl PartialEq for Model<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Arr(a), Self::Arr(b)) => a == b,
            (Self::Obj(a), Self::Obj(b)) => a == b,
            _ => self.compare(*other) == Some(Ordering::Equal),
        }
    }
}

// Both trees use the same scanner, nesting limit and scratch allocation.
trait Value<'a>: Copy + 'a {
    type Entry: Copy + 'a;
    const NULL: Self;
    fn boolean(flag: bool) -> Self;
    fn string(text: &'a str) -> Self;
    fn scan_model(_: &'a [u8]) -> Option<Result<(Self, usize), usize>> { None }
    fn number(raw: &'a [u8], value: f64) -> Self;
    fn array(items: &'a [Self]) -> Self;
    fn entry(key: &'a str, value: Self) -> Self::Entry;
    fn object(fields: &'a [Self::Entry]) -> Self;
}

impl<'a> Value<'a> for Json<'a> {
    type Entry = Field<'a>;
    const NULL: Self = Self::Null;
    fn boolean(flag: bool) -> Self { Self::Bool(flag) }
    fn string(text: &'a str) -> Self { Self::Str(text) }
    fn number(_: &'a [u8], value: f64) -> Self { Self::Num(value) }
    fn array(items: &'a [Self]) -> Self { Self::Arr(items) }
    fn entry(key: &'a str, value: Self) -> Self::Entry { Field { key, value } }
    fn object(fields: &'a [Self::Entry]) -> Self { Self::Obj(fields) }
}

impl<'a> Value<'a> for Model<'a> {
    type Entry = (&'a str, Self);
    const NULL: Self = Self::Null;
    fn boolean(flag: bool) -> Self { Self::Bool(flag) }
    fn string(text: &'a str) -> Self { Self::Str(text) }
    fn scan_model(source: &'a [u8]) -> Option<Result<(Self, usize), usize>> {
        Some(inuit_inaug::read_model_number(source)?.map(|(number, len)| {
            let value = match number {
                ModelNumber::Integer(text, prefix) => Self::Integer(text, prefix),
                ModelNumber::Float(n) => Self::float(&source[..len], n),
            };
            (value, len)
        }))
    }
    fn number(raw: &'a [u8], value: f64) -> Self {
        // Test the original token, not whether the rounded result has a
        // fractional part. This also leaves exponents and -0 on the old path.
        if value.abs() >= 9_007_199_254_740_992.0 && raw.len() <= 20
            && let Ok(text) = core::str::from_utf8(raw)
            && let Ok(n) = text.parse::<i128>()
            && (i64::MIN as i128..=u64::MAX as i128).contains(&n)
        {
            return Self::Integer(text, IntegerPrefix::from_integer(n));
        }
        Self::float(raw, value)
    }
    fn array(items: &'a [Self]) -> Self { Self::Arr(items) }
    fn entry(key: &'a str, value: Self) -> Self::Entry { (key, value) }
    fn object(fields: &'a [Self::Entry]) -> Self { Self::Obj(fields) }
}

/// Why a document could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonError {
    /// The document is not JSON at this byte.
    Syntax(usize),
    /// A string is not UTF-8, or holds a lone half of a surrogate pair.
    BadString(usize),
    /// Arrays or objects are nested deeper than [`MAX_DEPTH`].
    TooDeep,
    /// Text follows the last closing bracket.
    Trailing,
    /// The arena ran out of room.
    Full(Full),
}

impl From<Full> for JsonError {
    fn from(value: Full) -> Self {
        Self::Full(value)
    }
}

/// Reads a JSON document into `scratch`.
pub fn parse<'a>(source: &'a [u8], scratch: &mut Scratch<'a>) -> Result<Json<'a>, JsonError> {
    document(source, scratch, None)
}

pub(crate) fn model<'a>(source: &'a [u8], scratch: &mut Scratch<'a>) -> Result<Model<'a>, JsonError> {
    document(source, scratch, None)
}

pub(crate) fn model_with_source<'a>(source: &'a [u8], scratch: &mut Scratch<'a>,
    escaped: Option<&mut dyn FnMut(&'a str, usize, usize)>) -> Result<Model<'a>, JsonError> {
    document(source, scratch, escaped)
}

fn document<'a, V: Value<'a>>(source: &'a [u8], scratch: &mut Scratch<'a>,
    escaped: Option<&mut dyn FnMut(&'a str, usize, usize)>) -> Result<V, JsonError> {
    let mut reader = Reader { source, pos: 0, escaped };
    let value = reader.value(0, scratch)?;
    reader.space();
    if reader.pos == source.len() {
        Ok(value)
    } else {
        Err(JsonError::Trailing)
    }
}

/// Read a whole comparison operand with the same precision as model data.
/// Live conditions also accept zero-padded unsigned integers.
pub(crate) fn numeric_literal(source: &[u8]) -> Option<Model<'_>> {
    let mut reader = Reader { source, pos: 0, escaped: None };
    if source.starts_with(b"0") && source.iter().all(u8::is_ascii_digit) {
        while reader.pos + 1 < source.len() && reader.peek() == Some(b'0') {
            reader.pos += 1;
        }
    }
    let value = reader.numeric().ok()?;
    (reader.pos == source.len()).then_some(value)
}

struct Reader<'a, 'f> {
    source: &'a [u8],
    pos: usize,
    escaped: Option<&'f mut dyn FnMut(&'a str, usize, usize)>,
}

impl<'a> Reader<'a, '_> {
    fn peek(&self) -> Option<u8> {
        self.source.get(self.pos).copied()
    }

    fn digit(&self) -> Option<u8> {
        self.peek().filter(|byte| byte.is_ascii_digit())
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), JsonError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(JsonError::Syntax(self.pos))
        }
    }

    fn value<V: Value<'a>>(&mut self, depth: u8, scratch: &mut Scratch<'a>) -> Result<V, JsonError> {
        if depth >= MAX_DEPTH {
            return Err(JsonError::TooDeep);
        }
        match self.peek() {
            Some(b'{') => self.object(depth, scratch),
            Some(b'[') => self.array(depth, scratch),
            Some(b'"') => {
                let start = self.pos + 1;
                let text = self.string(scratch)?;
                let len = self.pos - start - 1;
                if text.len() != len && let Some(report) = &mut self.escaped {
                    report(text, start, len);
                }
                Ok(V::string(text))
            }
            Some(b't') => self.word(b"true").map(|_| V::boolean(true)),
            Some(b'f') => self.word(b"false").map(|_| V::boolean(false)),
            Some(b'n') => self.word(b"null").map(|_| V::NULL),
            Some(b'-' | b'0'..=b'9') => self.numeric(),
            _ => Err(JsonError::Syntax(self.pos)),
        }
    }

    fn numeric<V: Value<'a>>(&mut self) -> Result<V, JsonError> {
        let start = self.pos;
        if let Some(result) = V::scan_model(&self.source[start..]) {
            let (value, len) = result.map_err(|offset| JsonError::Syntax(start + offset))?;
            self.pos += len;
            return Ok(value);
        }
        let value = self.number()?;
        Ok(V::number(&self.source[start..self.pos], value))
    }

    fn word(&mut self, word: &[u8]) -> Result<(), JsonError> {
        if self.source.get(self.pos..).is_some_and(|rest| rest.starts_with(word)) {
            self.pos += word.len();
            Ok(())
        } else {
            Err(JsonError::Syntax(self.pos))
        }
    }

    fn object<V: Value<'a>>(&mut self, depth: u8, scratch: &mut Scratch<'a>) -> Result<V, JsonError> {
        self.expect(b'{')?;
        let mut fields = ScratchVec::<V::Entry>::new(scratch)?;
        self.space();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(V::object(fields.into_slice()));
        }
        loop {
            self.space();
            let key = self.string(scratch)?;
            self.space();
            self.expect(b':')?;
            self.space();
            let value = self.value(depth + 1, scratch)?;
            fields.push(scratch, V::entry(key, value))?;
            self.space();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(V::object(fields.into_slice()));
                }
                _ => return Err(JsonError::Syntax(self.pos)),
            }
        }
    }

    fn array<V: Value<'a>>(&mut self, depth: u8, scratch: &mut Scratch<'a>) -> Result<V, JsonError> {
        self.expect(b'[')?;
        let mut items = ScratchVec::<V>::new(scratch)?;
        self.space();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(V::array(items.into_slice()));
        }
        loop {
            self.space();
            let value = self.value(depth + 1, scratch)?;
            items.push(scratch, value)?;
            self.space();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(V::array(items.into_slice()));
                }
                _ => return Err(JsonError::Syntax(self.pos)),
            }
        }
    }

    /// Reads a string. A string with no escape is borrowed from the input.
    fn string(&mut self, scratch: &mut Scratch<'a>) -> Result<&'a str, JsonError> {
        // The strings of the reader are read through Inauguration when the
        // build has linked `inaug/data/json.in`. What follows stays as the measure
        // of that part.
        if let Some(inaug) = inuit_inaug::json() {
            return crate::through::json_string(inaug, self.source, self.pos, scratch)
                .map(|(after, text)| {
                    self.pos = after;
                    text
                });
        }
        self.expect(b'"')?;
        let start = self.pos;
        loop {
            match self.peek() {
                Some(b'"') => break,
                Some(b'\\') => {
                    if self.source.get(self.pos + 1).is_none() {
                        return Err(JsonError::Syntax(self.pos + 1));
                    }
                    self.pos += 2;
                }
                Some(0..=0x1f) => return Err(JsonError::BadString(self.pos)),
                Some(_) => self.pos += 1,
                None => return Err(JsonError::Syntax(self.pos)),
            }
        }
        let raw = &self.source[start..self.pos];
        self.pos += 1;
        if !raw.contains(&b'\\') {
            return core::str::from_utf8(raw).map_err(|_| JsonError::BadString(start));
        }
        let mut out = ScratchVec::<u8>::new(scratch)?;
        let mut pos = 0;
        while pos < raw.len() {
            if raw[pos] != b'\\' {
                out.push(scratch, raw[pos])?;
                pos += 1;
                continue;
            }
            let escaped = raw[pos + 1];
            pos += 2;
            let plain = match escaped {
                b'"' => Some(b'"'),
                b'\\' => Some(b'\\'),
                b'/' => Some(b'/'),
                b'b' => Some(0x08),
                b'f' => Some(0x0c),
                b'n' => Some(b'\n'),
                b'r' => Some(b'\r'),
                b't' => Some(b'\t'),
                _ => None,
            };
            if let Some(byte) = plain {
                out.push(scratch, byte)?;
                continue;
            }
            if escaped != b'u' {
                return Err(JsonError::BadString(start + pos - 1));
            }
            let mut point = hex4(raw, pos, start)?;
            pos += 4;
            if (0xd800..0xdc00).contains(&point) {
                if raw.get(pos..pos + 2) != Some(b"\\u") {
                    return Err(JsonError::BadString(start + pos));
                }
                let low = hex4(raw, pos + 2, start)?;
                pos += 6;
                if !(0xdc00..0xe000).contains(&low) {
                    return Err(JsonError::BadString(start + pos));
                }
                point = 0x1_0000 + ((point - 0xd800) << 10) + (low - 0xdc00);
            } else if (0xdc00..0xe000).contains(&point) {
                return Err(JsonError::BadString(start + pos));
            }
            let character = char::from_u32(point).ok_or(JsonError::BadString(start + pos))?;
            let mut encoded = [0u8; 4];
            for byte in character.encode_utf8(&mut encoded).bytes() {
                out.push(scratch, byte)?;
            }
        }
        core::str::from_utf8(out.into_slice()).map_err(|_| JsonError::BadString(start))
    }

    /// Reads a number.
    ///
    /// The number is a whole number of at most 19 digits, called the mantissa,
    /// and a power of ten that moves its decimal point. Digits beyond the
    /// nineteenth are dropped and only move the point.
    fn number(&mut self) -> Result<f64, JsonError> {
        if let Some(result) = inuit_inaug::read_number(&self.source[self.pos..]) {
            let (value, len) = result.map_err(|offset| JsonError::Syntax(self.pos + offset))?;
            self.pos += len;
            return Ok(value);
        }
        let negative = self.peek() == Some(b'-');
        if negative {
            self.pos += 1;
        }
        let mut parts = Parts::default();
        // A zero may begin the integer part only when no digit follows it there.
        let leading_zero = self.peek() == Some(b'0');
        while let Some(byte) = self.digit() {
            if leading_zero && parts.any {
                return Err(JsonError::Syntax(self.pos));
            }
            parts.keep(u64::from(byte - b'0'), false);
            self.pos += 1;
        }
        if !parts.any {
            return Err(JsonError::Syntax(self.pos));
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let before = self.pos;
            while let Some(byte) = self.digit() {
                parts.keep(u64::from(byte - b'0'), true);
                self.pos += 1;
            }
            if self.pos == before {
                return Err(JsonError::Syntax(self.pos));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            let negative_exponent = self.peek() == Some(b'-');
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let before = self.pos;
            let mut exponent: i32 = 0;
            while let Some(byte) = self.digit() {
                let digit = i32::from(byte - b'0');
                exponent = exponent.saturating_mul(10).saturating_add(digit).min(100_000);
                self.pos += 1;
            }
            if self.pos == before {
                return Err(JsonError::Syntax(self.pos));
            }
            let exponent = if negative_exponent { -exponent } else { exponent };
            parts.scale = parts.scale.saturating_add(exponent);
        }
        let mut value = parts.mantissa as f64;
        for _ in 0..parts.scale.unsigned_abs().min(400) {
            value = if parts.scale > 0 { value * 10.0 } else { value / 10.0 };
        }
        value.is_finite().then_some(if negative { -value } else { value }).ok_or(JsonError::Syntax(self.pos))
    }
}

/// Four hexadecimal digits at `pos` of `raw`.
fn hex4(raw: &[u8], pos: usize, start: usize) -> Result<u32, JsonError> {
    let digits = raw.get(pos..pos + 4).ok_or(JsonError::BadString(start + pos))?;
    let mut value = 0u32;
    for digit in digits {
        let digit = (*digit as char).to_digit(16).ok_or(JsonError::BadString(start + pos))?;
        value = value * 16 + digit;
    }
    Ok(value)
}

/// The digits of a number that is being read.
#[derive(Default)]
struct Parts {
    /// The first digits read, as a whole number.
    mantissa: u64,
    /// How many digits the mantissa holds.
    kept: u32,
    /// Where the decimal point is: the number is the mantissa times ten to
    /// this power.
    scale: i32,
    /// True once a digit has been read.
    any: bool,
}

impl Parts {
    /// Takes one digit. A digit after the decimal point is `fraction`.
    fn keep(&mut self, digit: u64, fraction: bool) {
        self.any = true;
        let leading_zero = self.mantissa == 0 && digit == 0;
        if leading_zero {
            if fraction {
                self.scale -= 1;
            }
        } else if self.kept < 19 {
            self.mantissa = self.mantissa * 10 + digit;
            self.kept += 1;
            if fraction {
                self.scale -= 1;
            }
        } else if !fraction {
            self.scale += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arena(size: usize) -> &'static mut [u8] {
        Box::leak(vec![0u8; size].into_boxed_slice())
    }

    fn read<'a>(source: &str, buffer: &'a mut [u8]) -> Result<Json<'a>, JsonError> {
        // A string with escapes is the arena's only copy, so the document
        // outlives the call through a leaked box.
        let leaked: &'static [u8] = Box::leak(source.to_string().into_bytes().into_boxed_slice());
        parse(leaked, &mut Scratch::new(buffer))
    }

    fn num(source: &str) -> f64 {
        read(source, &mut []).unwrap().num().unwrap()
    }

    fn err(source: &str) -> JsonError {
        read(source, arena(256)).unwrap_err()
    }

    #[test]
    fn numbers_keep_their_value() {
        assert_eq!(num("7"), 7.0);
        assert_eq!(num("-1.0"), -1.0);
        assert_eq!(num("0.5"), 0.5);
        assert_eq!(num("-0.25"), -0.25);
        assert_eq!(num("1e2"), 100.0);
        assert_eq!(num("1.5E-2"), 0.015);
        assert!((num("0.00000000000000000000001") - 1e-23).abs() < 1e-37);
        assert!((num("123456789012345678901234") - 1.234_567_890_123_456_8E23).abs() < 1e8);
    }

    #[test]
    fn bad_documents_are_refused() {
        for source in ["-", "1.", ".5", "1e", "1e+", "tru", "[1,]", "{a:1}", "1 2", "\"\\u\""] {
            assert!(read(source, &mut []).is_err(), "{source}");
        }
        assert!(matches!(err("1 2"), JsonError::Trailing));
        assert_eq!(err("[7, -01]"), JsonError::Syntax(6));
        assert_eq!(err("[7, -1.2E-]"), JsonError::Syntax(10));
        assert_eq!(err("[7, 1e309]"), JsonError::Syntax(9));
        for (source, at) in [
            ("[7, 1234567:]", 11),
            ("[7, 900719925474099/]", 19),
            ("[7, 9007199254740993e+]", 22),
        ] {
            let expected = JsonError::Syntax(at);
            assert_eq!(err(source), expected);
            assert_eq!(model(source.as_bytes(), &mut Scratch::new(&mut [0; 256])).unwrap_err(), expected);
        }
    }

    #[test]
    fn a_zero_starts_the_integer_part_only_on_its_own() {
        for source in ["01", "-00", "00.5", "-01e2"] {
            assert!(matches!(err(source), JsonError::Syntax(_)), "{source}");
        }
        assert_eq!(num("0e2"), 0.0);
        assert_eq!(num("0.5"), 0.5);
    }

    #[test]
    fn a_number_too_large_for_a_float_is_refused() {
        for source in ["1e400", "-1E+400", "1e100000"] {
            assert!(matches!(err(source), JsonError::Syntax(_)), "{source}");
        }
        assert!(num("1e308").is_finite());
    }

    #[test]
    fn spaces_are_allowed_around_colons_and_commas() {
        let mut buffer = [0u8; 1024];
        let value = read(r#"{ "a" : [ 1 , 2 ] , "b" : "x y" }"#, &mut buffer).unwrap();
        assert_eq!(value.field("a").unwrap().arr().len(), 2);
        assert_eq!(value.field("b").unwrap().str(), Some("x y"));
    }

    #[test]
    fn objects_and_arrays_are_read() {
        let mut buffer = [0u8; 1024];
        let Json::Obj(fields) = read(r#"{"a":[1,true,null],"b":"x"}"#, &mut buffer).unwrap()
        else {
            panic!("not an object");
        };
        assert_eq!(fields[0].key, "a");
        assert_eq!(fields[0].value.arr(), &[Json::Num(1.0), Json::Bool(true), Json::Null]);
        assert_eq!(fields[1].value.str(), Some("x"));
    }

    #[test]
    fn escapes_are_read() {
        let mut buffer = [0u8; 1024];
        let Json::Arr(items) =
            read(r#"["a\"b", "\u00e9", "\ud83d\ude00", "\n"]"#, &mut buffer).unwrap()
        else {
            panic!("not an array");
        };
        assert_eq!(items[0].str(), Some("a\"b"));
        assert_eq!(items[1].str(), Some("\u{e9}"));
        assert_eq!(items[2].str(), Some("\u{1f600}"));
        assert_eq!(items[3].str(), Some("\n"));
    }

    #[test]
    fn lone_surrogates_and_deep_nesting_are_refused() {
        assert!(matches!(read(r#"["\ud83d"]"#, arena(256)), Err(JsonError::BadString(_))));
        assert!(matches!(read(r#"["\ud83dA"]"#, arena(256)), Err(JsonError::BadString(_))));
        assert!(read(r#"["\u0041"]"#, arena(256)).is_ok());
        let mut deep = String::new();
        for _ in 0..60 {
            deep.push('[');
        }
        for _ in 0..60 {
            deep.push(']');
        }
        assert!(matches!(read(&deep, arena(64 * 1024)), Err(JsonError::TooDeep)));
    }

    #[test]
    fn a_small_arena_reports_how_much_it_needed() {
        let mut tiny = [0u8; 8];
        assert!(matches!(read(r#"[1,2,3,4,5,6,7,8]"#, &mut tiny), Err(JsonError::Full(_))));
    }
}
