//! The binding of `inaug/layout/decimal.in`, the reader of a decimal number of 32
//! bits.
//!
//! [`decimal`] gives its function when the library is linked into the program,
//! and `None` when it is not, so a test can say so and pass on every machine.

/// Reads `len` bytes at `text` as `parse::<f32>()` reads a decimal in the
/// Rust, and gives the 32 bits of the nearest number of 32 bits, halfway
/// between two to the one whose last bit is 0.
///
/// Returns -1 when the Rust does not read the text. Returns -2 less than the
/// room needed when fewer words than the reading needs are lent at `work`;
/// 40 words are always enough.
///
/// # Safety
///
/// Lend `len` readable bytes at `text` and `room` writable words of eight
/// bytes at `work`. A byte is read from the word of eight bytes that holds it,
/// so that word must be readable as a whole: the text lies in a block that
/// begins at a multiple of eight bytes and is not shorter than its last word.
pub type ReadDecimal =
    unsafe extern "C" fn(text: *const u8, len: usize, work: *mut usize, room: usize) -> isize;

/// The function of `inaug/layout/decimal.in`, with the C calling convention.
pub struct DecimalReader {
    /// Reads a decimal and gives the 32 bits of the number.
    pub read: ReadDecimal,
}

// The functions of `inaug/layout/decimal.in`, which only a build that has linked
// their library declares.
#[cfg(inauguration_decimal)]
unsafe extern "C" {
    #[link_name = "inuit-decimal-read"]
    pub(crate) fn read(text: *const u8, len: usize, work: *mut usize, room: usize) -> isize;
}

/// The functions of `inaug/layout/decimal.in`.
#[cfg(inauguration_decimal)]
pub(crate) static DECIMAL: DecimalReader = DecimalReader { read };

/// The function of `inaug/layout/decimal.in`, or `None` without the library.
#[cfg(inauguration_decimal)]
pub fn decimal() -> Option<&'static DecimalReader> {
    crate::given(&DECIMAL)
}

#[cfg(not(inauguration_decimal))]
pub fn decimal() -> Option<&'static DecimalReader> {
    None
}
