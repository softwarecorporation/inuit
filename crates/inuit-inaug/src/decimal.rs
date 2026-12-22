//! The binding of `inaug/decimal.in`, the reader of a decimal number of 32
//! bits.
//!
//! [`decimal`] gives its function when the library is linked into the program,
//! and `None` when it is not, so a test can say so and pass on every machine.

/// The number of functions `inaug/decimal.in` declares. A function added to the
/// file must be named by [`DecimalReader`] too, as [`DecimalReader::called`] says.
const FUNCTIONS: usize = 12;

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

/// The function of `inaug/decimal.in`, with the C calling convention.
pub struct DecimalReader {
    /// Reads a decimal and gives the 32 bits of the number.
    pub read: ReadDecimal,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); FUNCTIONS - 1],
}

impl DecimalReader {
    /// How many functions of `inaug/decimal.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        1 + self.called.len()
    }
}

// The functions of `inaug/decimal.in`, which only a build that has linked
// their library declares.
#[cfg(inauguration_decimal)]
unsafe extern "C" {
    #[link_name = "inuit-decimal-read"]
    pub(crate) fn read(text: *const u8, len: usize, work: *mut usize, room: usize) -> isize;
    #[link_name = "decimal-byte"]
    pub(crate) fn byte();
    #[link_name = "decimal-digit"]
    pub(crate) fn digit();
    #[link_name = "decimal-ten"]
    pub(crate) fn ten();
    #[link_name = "decimal-zero"]
    pub(crate) fn zero();
    #[link_name = "decimal-step"]
    pub(crate) fn step();
    #[link_name = "decimal-raise"]
    pub(crate) fn raise();
    #[link_name = "decimal-divide"]
    pub(crate) fn divide();
    #[link_name = "decimal-bits"]
    pub(crate) fn bits();
    #[link_name = "decimal-drop"]
    pub(crate) fn drop();
    #[link_name = "decimal-special"]
    pub(crate) fn special();
    #[link_name = "decimal-round"]
    pub(crate) fn round();
}

/// The functions of `inaug/decimal.in`.
#[cfg(inauguration_decimal)]
pub(crate) static DECIMAL: DecimalReader = DecimalReader {
    read,
    called: [
        byte, digit, ten, zero, step, raise, divide, bits, drop, special, round,
    ],
};

/// The function of `inaug/decimal.in`, or `None` without the library.
#[cfg(inauguration_decimal)]
pub fn decimal() -> Option<&'static DecimalReader> {
    crate::given(&DECIMAL)
}

#[cfg(not(inauguration_decimal))]
pub fn decimal() -> Option<&'static DecimalReader> {
    None
}
