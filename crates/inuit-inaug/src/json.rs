//! The binding of `inaug/json.in`, the strings of the reader for JSON. The
//! library also holds the functions of `inaug/scratch.in`, which that file
//! imports, and the binding of the arena gives them.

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

/// The functions of `inaug/json.in`, each with the C calling convention.
pub struct Json {
    /// Reads one string of JSON.
    pub string: Reading,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 4],
}

impl Json {
    /// How many functions of `inaug/json.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        1 + self.called.len()
    }
}

/// The functions of `inaug/json.in`, or `None` without the library.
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
        #[link_name = "json-byte-at"]
        fn byte_at();
        #[link_name = "json-utf8"]
        fn utf8();
        #[link_name = "json-hex4"]
        fn hex4();
        #[link_name = "json-grow"]
        fn grow();
    }
    static JSON: Json = Json {
        string,
        called: [byte_at, utf8, hex4, grow],
    };
    crate::given(&JSON)
}

#[cfg(not(inauguration_json))]
pub fn json() -> Option<&'static Json> {
    None
}
