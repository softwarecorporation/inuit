//! The code of Inuit that is written in Inauguration, bound so that Rust can
//! call it.
//!
//! `inaug/edit.in` holds the functions that edit the text of a field, written
//! again in Inauguration. `scripts/inaugurate.sh` compiles it into a static
//! library. The build script of this crate links that library into what uses
//! the crate when it exists for the machine and is newer than its source.
//! [`edit`] then gives its functions; without the library it gives `None`, and
//! nothing fails, so a test can say so and pass on every machine.
//!
//! Each function takes a text as a pointer and a length, the caret and the
//! anchor as byte offsets, and writes only into memory the caller lends, as
//! `inaug/edit.in` says. A function that writes a new text returns 0, or the
//! room it needed when the room lent is too small; then it has written nothing.
//! The room is counted in words of eight bytes, so a new text needs its length
//! rounded up to eight.

#![no_std]

/// The number of functions `inaug/edit.in` declares. A function added to the
/// file must be named by [`Edit`] too, as [`Edit::called`] says.
const FUNCTIONS: usize = 10;

/// How many of them the fields of [`Edit`] give to Rust. The others are only
/// called inside the library.
const GIVEN: usize = 6;

/// Writes `inserted` in place of the selection, or at the caret when nothing
/// is selected, into `out`, and the new caret and anchor. Both are the caret
/// after what was written.
pub type Inserting = unsafe extern "C" fn(
    text: *const u8,
    len: usize,
    caret: usize,
    anchor: usize,
    inserted: *const u8,
    inserted_len: usize,
    out: *mut u8,
    room: usize,
    new_caret: *mut usize,
    new_anchor: *mut usize,
) -> usize;

/// Removes the selection, or one character beside the caret when nothing is
/// selected, and writes the new text into `out` with the new caret and anchor.
pub type Deleting = unsafe extern "C" fn(
    text: *const u8,
    len: usize,
    caret: usize,
    anchor: usize,
    out: *mut u8,
    room: usize,
    new_caret: *mut usize,
    new_anchor: *mut usize,
) -> usize;

/// Moves the caret or changes the selection, and writes both through the last
/// two arguments. The text does not change.
pub type Moving = unsafe extern "C" fn(
    text: *const u8,
    len: usize,
    caret: usize,
    anchor: usize,
    new_caret: *mut usize,
    new_anchor: *mut usize,
) -> usize;

/// The functions of `inaug/edit.in`, each with the C calling convention.
///
/// # Safety
///
/// Each pointer must be valid for the length or the room lent with it, and must
/// be writable where the function writes. The text must be UTF-8. `out` must
/// not overlap the text or the text to insert.
pub struct Edit {
    /// The position in the text nearest to `at` that starts a character, or
    /// the end of the text.
    pub boundary: unsafe extern "C" fn(text: *const u8, len: usize, at: usize) -> usize,
    /// Puts `inserted` in place of the selection, or at the caret when nothing
    /// is selected.
    pub insert: Inserting,
    /// Removes the selection, or when nothing is selected the character before
    /// the caret. Nothing changes at the start of the text.
    pub delete_backward: Deleting,
    /// Removes the selection, or when nothing is selected the character at the
    /// caret. Nothing changes at the end of the text.
    pub delete_forward: Deleting,
    /// Moves the caret to where `direction` says: 0 is one character back, 1 is
    /// one character forward, 2 is the start of the text and 3 is its end.
    /// When `extend` is not 0 the anchor stays and the selection grows or
    /// shrinks; otherwise nothing stays selected.
    pub move_caret: unsafe extern "C" fn(
        text: *const u8,
        len: usize,
        caret: usize,
        anchor: usize,
        direction: usize,
        extend: usize,
        new_caret: *mut usize,
        new_anchor: *mut usize,
    ) -> usize,
    /// Selects all the text: the anchor at the start and the caret at the end.
    pub select_all: Moving,
    /// The functions of `inaug/edit.in` that only its other functions call.
    /// They are never called through this binding.
    ///
    /// A call from one function of the library to another is a branch to a
    /// fixed distance, which nothing lets the linker repair. Rust has the
    /// linker remove the code that nothing uses, and a function that nothing
    /// names disappears. The calls around it then end in other code. Every
    /// function of the library is named by a field of this structure, so all
    /// of them stay where the compiler put them.
    called: [unsafe extern "C" fn(); FUNCTIONS - GIVEN],
}

impl Edit {
    /// How many functions of the library this binding names, which keeps them
    /// all for the linker.
    pub fn kept(&self) -> usize {
        GIVEN + self.called.len()
    }
}

/// The functions of `inaug/edit.in`, or `None` when their library is not linked
/// into this program.
#[cfg(inauguration)]
pub fn edit() -> Option<&'static Edit> {
    unsafe extern "C" {
        #[link_name = "inuit-edit-boundary"]
        fn boundary(text: *const u8, len: usize, at: usize) -> usize;
        #[link_name = "inuit-edit-insert"]
        fn insert(
            text: *const u8,
            len: usize,
            caret: usize,
            anchor: usize,
            inserted: *const u8,
            inserted_len: usize,
            out: *mut u8,
            room: usize,
            new_caret: *mut usize,
            new_anchor: *mut usize,
        ) -> usize;
        #[link_name = "inuit-edit-delete-backward"]
        fn delete_backward(
            text: *const u8,
            len: usize,
            caret: usize,
            anchor: usize,
            out: *mut u8,
            room: usize,
            new_caret: *mut usize,
            new_anchor: *mut usize,
        ) -> usize;
        #[link_name = "inuit-edit-delete-forward"]
        fn delete_forward(
            text: *const u8,
            len: usize,
            caret: usize,
            anchor: usize,
            out: *mut u8,
            room: usize,
            new_caret: *mut usize,
            new_anchor: *mut usize,
        ) -> usize;
        #[link_name = "inuit-edit-move-caret"]
        fn move_caret(
            text: *const u8,
            len: usize,
            caret: usize,
            anchor: usize,
            direction: usize,
            extend: usize,
            new_caret: *mut usize,
            new_anchor: *mut usize,
        ) -> usize;
        #[link_name = "inuit-edit-select-all"]
        fn select_all(
            text: *const u8,
            len: usize,
            caret: usize,
            anchor: usize,
            new_caret: *mut usize,
            new_anchor: *mut usize,
        ) -> usize;
        #[link_name = "byte-at"]
        fn byte_at();
        #[link_name = "replace"]
        fn replace();
        #[link_name = "start-after"]
        fn start_after();
        #[link_name = "start-before"]
        fn start_before();
    }
    static EDIT: Edit = Edit {
        boundary,
        insert,
        delete_backward,
        delete_forward,
        move_caret,
        select_all,
        called: [byte_at, replace, start_after, start_before],
    };
    Some(&EDIT)
}

#[cfg(not(inauguration))]
pub fn edit() -> Option<&'static Edit> {
    None
}
