//! The binding of `inaug/data/number.in`, the arithmetic that reads a number of
//! JSON, with numbers of 64 bits.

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
    #[link_name = "inuit-number-read"]
    fn read(source: *const u8, len: usize, out: *mut u64) -> isize;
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
    // SAFETY: the reader borrows only this slice and one writable word.
    let end = unsafe { read(source.as_ptr(), source.len(), &mut bits) };
    Some(if end < 0 { Err(!end as usize) } else { Ok((f64::from_bits(bits), end as usize)) })
}

#[cfg(not(inauguration_number))]
pub fn read_number(_: &[u8]) -> Option<Result<(f64, usize), usize>> {
    None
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
