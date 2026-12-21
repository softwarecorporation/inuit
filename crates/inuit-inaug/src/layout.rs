//! The binding of `inaug/layout.in`, the small helpers of the layout that work
//! on numbers alone. That file imports `inaug/style.in`, which imports
//! `inaug/decimal.in` and `inaug/soft.in`, so the library also holds all their
//! functions. This binding names the functions of its own file. The bindings of
//! the class names and of the arithmetic name the others, so a program that
//! uses only this binding must call [`crate::style`] and [`crate::soft`] too.

/// Reads a size or a constraint given as a kind and the bits of a number, and
/// writes one word.
///
/// # Safety
///
/// Lend one writable word at `out`.
pub type One = unsafe extern "C" fn(kind: usize, bits: usize, out: *mut usize) -> isize;

/// Reads an axis and two constraints, each as a kind and the bits of a number,
/// and writes two words.
///
/// # Safety
///
/// Lend two writable words at `out`.
pub type Two = unsafe extern "C" fn(axis: usize, main_kind: usize, main_bits: usize, cross_kind: usize, cross_bits: usize, out: *mut usize) -> isize;

/// The functions of `inaug/layout.in`, each with the C calling convention.
pub struct Layout {
    /// `kind` is 1 for a number of points: writes its bits to `out[0]` and
    /// gives 1, or gives 0 for any other size.
    pub fixed: One,
    /// Gives the size of a node along one axis from the size it names for
    /// itself, the size the caller fixed, the most the caller lets it take and
    /// the size of its content, as bits of numbers of 32 bits. `fixed` and
    /// `limit` are 1 when there is such a size and 0 otherwise.
    pub sized: unsafe extern "C" fn(kind: usize, bits: usize, fixed: usize, fixed_bits: usize, limit: usize, limit_bits: usize, content: usize) -> usize,
    /// Gives the first of two sizes in a row and the second in a column.
    pub along: unsafe extern "C" fn(first: usize, second: usize, axis: usize) -> usize,
    /// Gives the second of two sizes in a row and the first in a column.
    pub across: unsafe extern "C" fn(first: usize, second: usize, axis: usize) -> usize,
    /// Gives the constraint on the width: writes its kind to `out[0]` and its
    /// bits to `out[1]`.
    pub width_of: Two,
    /// Gives the constraint on the height: writes its kind to `out[0]` and its
    /// bits to `out[1]`.
    pub height_of: Two,
    /// Gives the limit of a constraint: writes the bits of the limit to
    /// `out[0]` and gives 1, or gives 0 when the size is left to the content.
    pub limit_of: One,
    /// Gives how many gaps lie between `count` children, as the bits of a
    /// number.
    pub gaps: unsafe extern "C" fn(count: usize) -> usize,
    /// Gives the clip of a node inside its rectangle. The clip is four words at
    /// `clip` when the first argument is 1, and absent when it is 0. The
    /// rectangle is four words at `rect`. Writes four words to `out`.
    pub clipped: unsafe extern "C" fn(has_clip: usize, clip: *const usize, rect: *const usize, out: *mut usize) -> isize,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 2],
}

impl Layout {
    /// How many functions of `inaug/layout.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        9 + self.called.len()
    }
}

/// The functions of `inaug/layout.in`, or `None` without the library.
#[cfg(inauguration_layout)]
pub fn layout() -> Option<&'static Layout> {
    unsafe extern "C" {
        #[link_name = "inuit-layout-fixed"]
        fn fixed(kind: usize, bits: usize, out: *mut usize) -> isize;
        #[link_name = "inuit-layout-sized"]
        fn sized(kind: usize, bits: usize, fixed: usize, fixed_bits: usize, limit: usize, limit_bits: usize, content: usize) -> usize;
        #[link_name = "inuit-layout-along"]
        fn along(first: usize, second: usize, axis: usize) -> usize;
        #[link_name = "inuit-layout-across"]
        fn across(first: usize, second: usize, axis: usize) -> usize;
        #[link_name = "inuit-layout-width-of"]
        fn width_of(axis: usize, main_kind: usize, main_bits: usize, cross_kind: usize, cross_bits: usize, out: *mut usize) -> isize;
        #[link_name = "inuit-layout-height-of"]
        fn height_of(axis: usize, main_kind: usize, main_bits: usize, cross_kind: usize, cross_bits: usize, out: *mut usize) -> isize;
        #[link_name = "inuit-layout-limit-of"]
        fn limit_of(kind: usize, bits: usize, out: *mut usize) -> isize;
        #[link_name = "inuit-layout-gaps"]
        fn gaps(count: usize) -> usize;
        #[link_name = "inuit-layout-clipped"]
        fn clipped(has_clip: usize, clip: *const usize, rect: *const usize, out: *mut usize) -> isize;
        #[link_name = "layout-above"]
        fn with_above();
        #[link_name = "layout-whole"]
        fn with_whole();
    }
    static LAYOUT: Layout = Layout {
        fixed,
        sized,
        along,
        across,
        width_of,
        height_of,
        limit_of,
        gaps,
        clipped,
        called: [with_above, with_whole],
    };
    Some(&LAYOUT)
}

#[cfg(not(inauguration_layout))]
pub fn layout() -> Option<&'static Layout> {
    None
}
