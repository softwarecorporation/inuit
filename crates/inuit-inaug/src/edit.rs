//! The binding of `inaug/input/edit.in`, the editing of the text of a field.
//!
//! [`edit`] gives its functions when the library is linked into the program,
//! and `None` when it is not, so a test can say so and pass on every machine.
//!
//! The C entry takes a request and writes a report. The other functions
//! take the text as a pointer and a length, and positions as byte offsets.
//! Their edits copy the prefix, insertion and suffix and need exactly as many
//! bytes of room as the new text is long. They return zero on success or the
//! room needed when nothing fits.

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

/// The functions of `inaug/input/edit.in`, each with the C calling convention.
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
    /// one character forward, 2 is the start of the text, 3 is its end,
    /// 4 is one word back and 5 is one word forward.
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
}

/// The functions of `inaug/input/edit.in`, or `None` when their library is not linked
/// into this program.
#[cfg(inauguration_edit)]
pub fn edit() -> Option<&'static Edit> {
    unsafe extern "C" {
        #[link_name = "inuit-edit-entry"]
        fn entry(request: *const u8, report: *mut u8) -> u32;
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
    }
    static EDIT: Edit = Edit {
        entry,
        boundary,
        insert,
        delete_backward,
        delete_forward,
        move_caret,
        select_all,
    };
    crate::given(&EDIT)
}

#[cfg(not(inauguration_edit))]
pub fn edit() -> Option<&'static Edit> {
    None
}

/// Move by one extended grapheme in logical order when the editor is linked.
#[cfg(inauguration_edit)]
pub fn grapheme_step(text: &str, caret: usize, forward: bool) -> Option<usize> {
    edit()?;
    unsafe extern "C" {
        #[link_name = "inuit-edit-grapheme-step"]
        fn step(text: *const u8, len: usize, caret: usize, forward: usize) -> usize;
    }
    // SAFETY: the editor only reads this live UTF-8 slice and clamps the caret.
    Some(unsafe { step(text.as_ptr(), text.len(), caret, usize::from(forward)) })
}

#[cfg(not(inauguration_edit))]
pub fn grapheme_step(_: &str, _: usize, _: bool) -> Option<usize> {
    None
}
