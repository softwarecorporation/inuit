//! The binding of `inaug/scene/hidden.in`, the draws that a later solid rectangle
//! hides. That file needs a compiler that has the type `f32`.

/// Takes out of the `count` records at `records` the draws that a later solid
/// rectangle overwrites, and rewrites each of the `runs` words at `starts` to
/// the place where its run begins among the records that are left. Returns how
/// many records are left, which are the first ones at `records`. It does what
/// `compact` in `inuit_scene` does in the Rust.
///
/// # Safety
///
/// Lend `count` writable records of 64 bytes at `records`, and `runs` writable
/// words of eight bytes at `starts`. The words at `starts` must be in draw
/// order: none smaller than the one before it, and none beyond `count`.
pub type Compact =
    unsafe extern "C" fn(records: *mut u8, count: usize, starts: *mut usize, runs: usize) -> usize;

/// The function of `inaug/scene/hidden.in`, with the C calling convention.
pub struct Hidden {
    /// Removes the hidden draws from a list of records.
    pub compact: Compact,
}

/// The function of `inaug/scene/hidden.in`, or `None` without the library.
#[cfg(inauguration_hidden)]
pub fn hidden() -> Option<&'static Hidden> {
    unsafe extern "C" {
        #[link_name = "inuit-scene-hidden"]
        fn compact(records: *mut u8, count: usize, starts: *mut usize, runs: usize) -> usize;
    }
    static HIDDEN: Hidden = Hidden { compact };
    crate::given(&HIDDEN)
}

#[cfg(not(inauguration_hidden))]
pub fn hidden() -> Option<&'static Hidden> {
    None
}
