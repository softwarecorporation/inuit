//! The JSON string reader shares one library with [`crate::list`] and
//! [`crate::arena`].

// Skip the native string's eight-byte length. The guest reads str-len(text)
// bytes while the string is live.
#[cfg(feature = "guest-string")]
#[unsafe(no_mangle)]
extern "C" fn inuit_inaug_utf8(text: *const u8) -> *const u8 {
    if text.is_null() { return text; }
    text.wrapping_add(8)
}

/// Reads one string of JSON from the byte at `at` of the `len` bytes at
/// `source`, into an arena that [`crate::arena`] gives.
///
/// Returns 0 with the address of the string in `out[0]`, its length in bytes
/// in `out[1]` and the position after its closing quote in `after[0]`. Returns
/// 1 when the source is not JSON there, and 2 when the string is malformed,
/// with the byte at fault in `after[0]`. Returns 3 when the arena has not the
/// room, with 0 in `out[0]`, the size the arena needed in `out[1]` and the
/// position after the closing quote in `after[0]`.
///
/// # Safety
///
/// Lend `len` readable bytes at `source`, an arena that does not overlap them
/// and is set up by [`crate::Arena::start`], two writable words at `out` and
/// one at `after`.
pub type Reading = unsafe extern "C" fn(
    source: *const u8,
    len: usize,
    at: usize,
    arena: *mut usize,
    after: *mut usize,
    out: *mut usize,
) -> usize;

/// The functions of `inaug/data/json.in`, each with the C calling convention.
pub struct Json {
    /// Reads one string of JSON.
    pub string: Reading,
}

/// The functions of `inaug/data/json.in`, or `None` without the library.
#[cfg(inauguration_json)]
pub fn json() -> Option<&'static Json> {
    unsafe extern "C" {
        #[link_name = "inuit-json-string"]
        fn string(
            source: *const u8,
            len: usize,
            at: usize,
            arena: *mut usize,
            after: *mut usize,
            out: *mut usize,
        ) -> usize;
    }
    static JSON: Json = Json { string };
    crate::given(&JSON)
}

#[cfg(not(inauguration_json))]
pub fn json() -> Option<&'static Json> {
    None
}
