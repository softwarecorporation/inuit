//! The binding of `inaug/list.in`, the list that grows in an arena. A list is
//! five words that the caller lends: the address of its block of items in the
//! arena, how many items the block has room for, how many items the list holds,
//! the size of one item in bytes and the alignment of one item.
//!
//! Each function returns 0 when it has done its work, and 3 when the arena has
//! not the room, with the size it needed written to `needed`. A size that does
//! not fit a word gives the largest size there is.

/// Opens a list with room for `count` items of `size` bytes, each aligned to
/// `align`, as `ScratchVec::with_capacity` does in the Rust. On failure nothing
/// is written to the list.
///
/// # Safety
///
/// Lend an arena set up by [`crate::Arena::start`], five writable words at
/// `list` and one at `needed`.
pub type Opening = unsafe extern "C" fn(
    arena: *mut usize,
    list: *mut usize,
    count: usize,
    size: usize,
    align: usize,
    needed: *mut usize,
) -> usize;

/// Appends to the list the item whose bytes are at `value`, as `push` does in
/// the Rust: when the block is full, a block twice the size is taken from the
/// arena and the items are copied into it. On failure the list is as it was.
///
/// # Safety
///
/// Lend an open list, an arena, `size` readable bytes at `value` and one
/// writable word at `needed`, where `size` is the size the list was opened
/// with.
pub type Pushing = unsafe extern "C" fn(
    arena: *mut usize,
    list: *mut usize,
    value: *const u8,
    needed: *mut usize,
) -> usize;

/// The functions of `inaug/list.in`, each with the C calling convention.
pub struct List {
    pub open: Opening,
    pub push: Pushing,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 3],
}

impl List {
    /// How many functions of `inaug/list.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        2 + self.called.len()
    }
}

/// The functions of `inaug/list.in`, or `None` without the library.
#[cfg(inauguration_list)]
pub fn list() -> Option<&'static List> {
    unsafe extern "C" {
        #[link_name = "inuit-list-open"]
        fn open(
            arena: *mut usize,
            list: *mut usize,
            count: usize,
            size: usize,
            align: usize,
            needed: *mut usize,
        ) -> usize;
        #[link_name = "inuit-list-push"]
        fn push(arena: *mut usize, list: *mut usize, value: *const u8, needed: *mut usize)
        -> usize;
        #[link_name = "list-copy"]
        fn copy();
        #[link_name = "list-room"]
        fn room();
        #[link_name = "list-too-large"]
        fn too_large();
    }
    static LIST: List = List {
        open,
        push,
        called: [copy, room, too_large],
    };
    crate::given(&LIST)
}

#[cfg(not(inauguration_list))]
pub fn list() -> Option<&'static List> {
    None
}
