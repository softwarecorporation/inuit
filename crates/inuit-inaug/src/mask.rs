//! The binding of `inaug/mask.in`, the hidden text of a field. The text a
//! function reads must be UTF-8.

/// Writes one bullet for each unit of `text` to an arena, as `hidden_text` does
/// in the Rust: one bullet for each unit of UTF-16, which is three bytes.
///
/// Returns 0 with the address of the text in `out[0]` and its length in bytes
/// in `out[1]`. Returns 3 when the arena has not the room, with 0 in `out[0]`
/// and the size the arena needed in `out[1]`.
///
/// # Safety
///
/// Lend `len` readable bytes at `text`, an arena set up by [`crate::Arena::start`]
/// and two writable words at `out`.
pub type Text =
    unsafe extern "C" fn(arena: *mut usize, text: *const u8, len: usize, out: *mut usize) -> usize;

/// Places a caret among the bullets of `text`, as `caret_in_hidden` does in the
/// Rust.
///
/// Writes the new caret and anchor to `out[0]` and `out[1]`. When `marked` is
/// not 0, it also writes the new start and end of the range an input method is
/// composing to `out[2]` and `out[3]`; otherwise it leaves those two words
/// alone. Returns 0.
///
/// # Safety
///
/// Lend `len` readable bytes at `text` and four writable words at `out`.
pub type Caret = unsafe extern "C" fn(
    text: *const u8,
    len: usize,
    caret: usize,
    anchor: usize,
    marked: usize,
    start: usize,
    end: usize,
    out: *mut usize,
) -> usize;

/// The functions of `inaug/mask.in`, each with the C calling convention.
pub struct Mask {
    pub text: Text,
    pub caret: Caret,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 4],
}

impl Mask {
    /// How many functions of `inaug/mask.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        2 + self.called.len()
    }
}

/// The functions of `inaug/mask.in`, or `None` without the library.
#[cfg(inauguration_mask)]
pub fn mask() -> Option<&'static Mask> {
    unsafe extern "C" {
        #[link_name = "inuit-mask-text"]
        fn text(arena: *mut usize, text: *const u8, len: usize, out: *mut usize) -> usize;
        #[link_name = "inuit-mask-caret"]
        fn caret(
            text: *const u8,
            len: usize,
            caret: usize,
            anchor: usize,
            marked: usize,
            start: usize,
            end: usize,
            out: *mut usize,
        ) -> usize;
        #[link_name = "mask-grow"]
        fn grow();
        #[link_name = "mask-place"]
        fn place();
        #[link_name = "mask-room"]
        fn room();
        #[link_name = "mask-units"]
        fn units();
    }
    static MASK: Mask = Mask {
        text,
        caret,
        called: [grow, place, room, units],
    };
    crate::given(&MASK)
}

#[cfg(not(inauguration_mask))]
pub fn mask() -> Option<&'static Mask> {
    None
}
