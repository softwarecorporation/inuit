//! The binding of `inaug/data/scratch.in`. All six functions have public fields,
//! so no private table of internal calls is needed to keep them linked.

/// The functions of the arena over a block the caller lends.
///
/// # Safety
///
/// Lend three writable words to `start` and keep them separate from the
/// block and the writable `needed` word. Keep the block alive and the words
/// intact between calls. Do not use a block after a reset frees it.
pub struct Arena {
    /// Sets up the three words over `len` bytes at `base`.
    pub start: unsafe extern "C" fn(arena: *mut usize, base: *mut u8, len: usize) -> usize,
    /// Bytes handed out, including alignment gaps.
    pub used: unsafe extern "C" fn(arena: *const usize) -> usize,
    /// Bytes still free.
    pub remaining: unsafe extern "C" fn(arena: *const usize) -> usize,
    /// Offset of the next free byte.
    pub mark: unsafe extern "C" fn(arena: *const usize) -> usize,
    /// Moves back to `mark` if it is not ahead of the next free byte.
    pub reset_to: unsafe extern "C" fn(arena: *mut usize, mark: usize) -> usize,
    /// Returns the aligned address or null, writing the required arena size
    /// through `needed` only on failure.
    pub alloc: unsafe extern "C" fn(
        arena: *mut usize,
        len: usize,
        align: usize,
        needed: *mut usize,
    ) -> *mut u8,
}

/// The arena functions, or `None` when their library is not linked.
#[cfg(inauguration_scratch)]
pub fn arena() -> Option<&'static Arena> {
    unsafe extern "C" {
        #[link_name = "inuit-scratch-start"]
        fn start(arena: *mut usize, base: *mut u8, len: usize) -> usize;
        #[link_name = "inuit-scratch-used"]
        fn used(arena: *const usize) -> usize;
        #[link_name = "inuit-scratch-remaining"]
        fn remaining(arena: *const usize) -> usize;
        #[link_name = "inuit-scratch-mark"]
        fn mark(arena: *const usize) -> usize;
        #[link_name = "inuit-scratch-reset-to"]
        fn reset_to(arena: *mut usize, mark: usize) -> usize;
        #[link_name = "inuit-scratch-alloc"]
        fn alloc(arena: *mut usize, len: usize, align: usize, needed: *mut usize) -> *mut u8;
    }
    static ARENA: Arena = Arena {
        start,
        used,
        remaining,
        mark,
        reset_to,
        alloc,
    };
    crate::given(&ARENA)
}

#[cfg(not(inauguration_scratch))]
pub fn arena() -> Option<&'static Arena> {
    None
}
