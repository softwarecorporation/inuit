//! The binding of `inaug/edit.in`, the editing of the text of a field.
//!
//! [`edit`] gives its functions when the library is linked into the program,
//! and `None` when it is not, so a test can say so and pass on every machine.
//!
//! The C entry takes a request and writes a report. The other functions
//! take the text as a pointer and a length, and positions as byte offsets.
//! Their edits need the new length rounded up to eight bytes. They return
//! zero on success or the room needed when nothing fits.

/// The number of functions `inaug/edit.in` declares. A function added to the
/// file must be named by [`Edit`] too, as [`Edit::called`] says.
const FUNCTIONS: usize = 13;

/// How many of them the fields of [`Edit`] give to Rust. The others are only
/// called inside the library.
const GIVEN: usize = 7;

// Inauguration 0.9.322 emits calls for one-byte loads and stores on the Mac.
// The guest gets instructions instead. Lend the Mac both calls so the same
// source serves both targets until the compiler emits them on the Mac too.
#[cfg(inauguration_edit)]
#[unsafe(no_mangle)]
extern "C" fn load8(at: *const u8) -> i64 {
    // SAFETY: the caller lends a readable byte.
    unsafe { i64::from(*at) }
}

#[cfg(inauguration_edit)]
#[unsafe(no_mangle)]
extern "C" fn store8(at: *mut u8, value: i64) {
    // SAFETY: the caller lends a writable byte.
    unsafe { *at = value as u8 };
}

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
/// be writable where the function writes. Only `entry` accepts null pointers
/// and invalid UTF-8. `out` must not overlap the text or the text to insert.
pub struct Edit {
    /// Takes an EditRequest and an EditReport as inuit_edit does. This entry
    /// validates UTF-8 and writes the exact text without word padding.
    pub entry: unsafe extern "C" fn(request: *const u8, report: *mut u8) -> u32,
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
#[cfg(inauguration_edit)]
pub fn edit() -> Option<&'static Edit> {
    unsafe extern "C" {
        #[link_name = "inuit-edit-entry"]
        fn entry(request: *const u8, report: *mut u8) -> u32;
        #[link_name = "edit-utf8"]
        fn edit_utf8();
        #[link_name = "edit-copy"]
        fn edit_copy();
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
        entry,
        boundary,
        insert,
        delete_backward,
        delete_forward,
        move_caret,
        select_all,
        called: [byte_at, replace, start_after, start_before, edit_utf8, edit_copy],
    };
    Some(&EDIT)
}

#[cfg(not(inauguration_edit))]
pub fn edit() -> Option<&'static Edit> {
    None
}
