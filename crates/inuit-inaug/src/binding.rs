//! The binding of `inaug/binding.in`, the steps of a binding. The text a
//! function reads must be UTF-8.

/// Reads one step of a binding from the `len` bytes at `text`.
///
/// Returns 0 when the step is not an address and writes nothing. Returns 1 for
/// a name, 2 for a name with a position in brackets and 3 for a position on its
/// own. For all three it writes the length of the name in bytes to `name_len`;
/// the name starts at the first byte of the step. For 2 and 3 it writes the
/// position to `position`.
///
/// # Safety
///
/// Lend `len` readable bytes at `text` and two writable words.
pub type Parsing = unsafe extern "C" fn(
    text: *const u8,
    len: usize,
    name_len: *mut usize,
    position: *mut usize,
) -> usize;

/// The functions of `inaug/binding.in`, each with the C calling convention.
pub struct Binding {
    /// Reads one step of a binding, as `parse_step` does in the Rust.
    pub parse_step: Parsing,
    /// 1 when the `len` bytes at `text` are a plain path with whitespace
    /// allowed at either end, as `is_path` says in the Rust, and 0 otherwise.
    pub is_path: unsafe extern "C" fn(text: *const u8, len: usize) -> usize,
}

/// The functions of `inaug/binding.in`, or `None` without the library.
#[cfg(inauguration_binding)]
pub fn binding() -> Option<&'static Binding> {
    unsafe extern "C" {
        #[link_name = "inuit-binding-parse-step"]
        fn parse_step(
            text: *const u8,
            len: usize,
            name_len: *mut usize,
            position: *mut usize,
        ) -> usize;
        #[link_name = "inuit-binding-is-path"]
        fn is_path(text: *const u8, len: usize) -> usize;
    }
    static BINDING: Binding = Binding {
        parse_step,
        is_path,
    };
    crate::given(&BINDING)
}

#[cfg(not(inauguration_binding))]
pub fn binding() -> Option<&'static Binding> {
    None
}
