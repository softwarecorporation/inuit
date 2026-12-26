//! The binding of `inaug/data/number.in`, the arithmetic that reads a number of
//! JSON, with numbers of 64 bits.

use core::cmp::Ordering;

/// The functions of `inaug/data/number.in`, each with the C calling convention.
pub struct Number {
    /// Writes to `out[0]` the bits of the number that a mantissa times ten to
    /// the power of a scale names, with a minus when `negative` is not 0.
    /// Returns 1, or 0 when the number is too large for its exponent.
    ///
    /// # Safety
    ///
    /// Lend one writable word at `out`.
    pub make: unsafe extern "C" fn(mantissa: u64, scale: i64, negative: usize, out: *mut u64) -> usize,
    /// Gives the bits of the number of 64 bits nearest to a whole number, as
    /// `as` does in the Rust.
    pub of_word: unsafe extern "C" fn(word: u64) -> u64,
}

impl Number {
    /// The number that `mantissa` times ten to the power of `scale` names,
    /// with a minus when `negative` is set, as the reader of JSON makes it in
    /// the Rust. Gives `None` when the number is too large for its exponent.
    pub fn make_of(&self, mantissa: u64, scale: i32, negative: bool) -> Option<f64> {
        let mut out = [0u64; 1];
        // SAFETY: the function is lent one writable word.
        let made = unsafe { (self.make)(mantissa, i64::from(scale), usize::from(negative), out.as_mut_ptr()) };
        (made == 1).then(|| f64::from_bits(out[0]))
    }

    /// The number of 64 bits nearest to `word`, as `as` does in the Rust.
    pub fn of_word_of(&self, word: u64) -> f64 {
        // SAFETY: the function reads and writes nothing but its argument and its result.
        f64::from_bits(unsafe { (self.of_word)(word) })
    }
}

// The functions of `inaug/data/number.in`, which only a build that has linked their
// library declares.
#[cfg(inauguration_number)]
unsafe extern "C" {
    #[link_name = "inuit-number-scan"]
    fn scan(source: *const u8, len: usize, out: *mut u64, model: usize) -> isize;
    #[link_name = "inuit-number-order"]
    fn order(left: *const [u8; 16], a: i64, right: *const [u8; 16], b: i64) -> i64;
    #[link_name = "inuit-number-order-float"]
    fn order_float(tail: *const [u8; 16], prefix: i64, bits: u64) -> i64;
    #[link_name = "inuit-number-make"]
    fn make(mantissa: u64, scale: i64, negative: usize, out: *mut u64) -> usize;
    #[link_name = "inuit-number-of-word"]
    fn of_word(word: u64) -> u64;
}

/// The functions of `inaug/data/number.in`.
#[cfg(inauguration_number)]
static NUMBER: Number = Number { make, of_word };

/// Scan a JSON number prefix. Offsets count bytes from the start of `source`.
/// Only an unavailable native reader returns `None`.
#[cfg(inauguration_number)]
#[inline]
pub fn read_number(source: &[u8]) -> Option<Result<(f64, usize), usize>> {
    crate::given(&NUMBER)?;
    let mut bits = 0;
    // SAFETY: a non-model scan borrows only this slice and one writable word.
    let end = unsafe { scan(source.as_ptr(), source.len(), &mut bits, 0) };
    Some(if end < 0 { Err(!end as usize) } else { Ok((f64::from_bits(bits), end as usize)) })
}

#[cfg(not(inauguration_number))]
pub fn read_number(_: &[u8]) -> Option<Result<(f64, usize), usize>> {
    None
}

/// The native reader caches the sign and the digits above the last sixteen.
/// With only the Rust reader there is nothing to cache.
#[derive(Clone, Copy, Debug)]
pub struct IntegerPrefix(#[cfg(inauguration_number)] i16);

impl IntegerPrefix {
    /// A test can switch readers between parsing and comparing a live value.
    #[inline]
    pub fn from_integer(value: i128) -> Self {
        #[cfg(inauguration_number)]
        {
            let prefix = 1 + (value.unsigned_abs() as u64 / 10_000_000_000_000_000) as i16;
            Self(if value < 0 { -prefix } else { prefix })
        }
        #[cfg(not(inauguration_number))]
        {
            let _ = value;
            Self()
        }
    }
}

/// A live number keeps the original decimal token for a wide integer.
#[derive(Clone, Copy, Debug)]
pub enum ModelNumber<'a> {
    Integer(&'a str, IntegerPrefix),
    Float(f64),
}

/// Scan and classify the model token in one call, preserving the error offset.
#[cfg(inauguration_number)]
#[inline]
pub fn read_model_number(source: &[u8]) -> Option<Result<(ModelNumber<'_>, usize), usize>> {
    crate::given(&NUMBER)?;
    let mut out = [0; 2];
    // SAFETY: the model scan borrows the slice and two writable words.
    let end = unsafe { scan(source.as_ptr(), source.len(), out.as_mut_ptr(), 1) };
    if end < 0 { return Some(Err(!end as usize)); }
    let len = end as usize;
    let value = if out[1] == 0 {
        ModelNumber::Float(f64::from_bits(out[0]))
    } else {
        let Ok(text) = core::str::from_utf8(&source[..len]) else { return Some(Err(0)) };
        ModelNumber::Integer(text, IntegerPrefix(out[1] as i16))
    };
    Some(Ok((value, len)))
}

#[cfg(not(inauguration_number))]
pub fn read_model_number(_: &[u8]) -> Option<Result<(ModelNumber<'_>, usize), usize>> { None }

impl ModelNumber<'_> {
    /// Compare two numbers from the model scan without projecting IDs to floats.
    #[inline]
    pub fn compare(self, other: Self) -> Option<Ordering> {
        use ModelNumber::{Float, Integer};
        if let (Float(x), Float(y)) = (self, other) { return x.partial_cmp(&y); }
        #[cfg(inauguration_number)]
        if crate::given(&NUMBER).is_some() {
            let mixed = |text: &str, prefix: IntegerPrefix, n: f64| {
                let tail = text.as_bytes().last_chunk()?;
                // SAFETY: tail borrows the last sixteen bytes of the token.
                Some(unsafe { order_float(tail, prefix.0.into(), n.to_bits()) }.cmp(&0))
            };
            return match (self, other) {
                (Integer(x, a), Integer(y, b)) => {
                    let left = x.as_bytes().last_chunk()?;
                    let right = y.as_bytes().last_chunk()?;
                    // SAFETY: both sixteen-byte spans remain live for the call.
                    Some(unsafe { order(left, a.0.into(), right, b.0.into()) }.cmp(&0))
                }
                (Integer(x, a), Float(y)) => mixed(x, a, y),
                (Float(x), Integer(y, b)) => mixed(y, b, x).map(Ordering::reverse),
                _ => None,
            };
        }
        // At least one integer has magnitude >= 2^53. A float that large
        // has no fractional bits. Truncating a smaller float cannot cross
        // that integer, and i128 saturation is outside the whole u64 range.
        let whole = |v| match v {
            Integer(text, _) => text.parse::<i128>().ok(),
            Float(n) => Some(n as i128),
        };
        Some(whole(self)?.cmp(&whole(other)?))
    }
}

/// The functions of `inaug/data/number.in`, or `None` without the library.
#[cfg(inauguration_number)]
pub fn number() -> Option<&'static Number> {
    crate::given(&NUMBER)
}

#[cfg(not(inauguration_number))]
pub fn number() -> Option<&'static Number> {
    None
}
