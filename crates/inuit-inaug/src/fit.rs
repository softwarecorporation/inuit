//! The binding of `inaug/fit.in`, the way a picture is placed in its box and the
//! count of the rings of a border. That file imports `inaug/layout.in`, which
//! imports `inaug/style.in`, so the library holds every file written with whole
//! numbers alone. This binding names the functions of its own file; the others
//! are named by [`crate::keep_whole_numbers`], which a program that uses only
//! this binding must call.

/// Gives how many rings a box draws for its border, from the bits of its four
/// widths: the top, the right, the bottom and the left.
///
/// # Safety
///
/// The function reads and writes nothing but its arguments and its result.
pub type Four = unsafe extern "C" fn(top: usize, right: usize, bottom: usize, left: usize) -> usize;

/// Puts a picture into a box and writes its record to sixteen words at `out`.
/// The box and the clip are four words each, with the bits of a corner and a
/// size. `fit` is 0 to stretch the picture, 1 to cover the box and 2 to fit
/// inside it.
///
/// # Safety
///
/// Lend two readable rectangles of four words at `rect` and `clip`, and sixteen
/// writable words at `out`.
pub type Placing = unsafe extern "C" fn(
    fit: usize,
    rect: *const usize,
    width: usize,
    height: usize,
    clip: *const usize,
    page: usize,
    radius: usize,
    out: *mut usize,
) -> usize;

/// The functions of `inaug/fit.in`, each with the C calling convention.
pub struct Fit {
    /// 1 when the four widths of a border are the same, and 0.
    pub even: Four,
    /// How many rings a border of four widths draws.
    pub ring_count: Four,
    /// The record that draws a picture in a box, in sixteen words.
    pub place: Placing,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 2],
}

impl Fit {
    /// How many functions of `inaug/fit.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        3 + self.called.len()
    }
}

/// The functions of `inaug/fit.in`, or `None` without the library.
#[cfg(inauguration_fit)]
pub fn fit() -> Option<&'static Fit> {
    unsafe extern "C" {
        #[link_name = "inuit-scene-even"]
        fn even(top: usize, right: usize, bottom: usize, left: usize) -> usize;
        #[link_name = "inuit-scene-ring-count"]
        fn ring_count(top: usize, right: usize, bottom: usize, left: usize) -> usize;
        #[link_name = "inuit-scene-place"]
        fn place(
            fit: usize,
            rect: *const usize,
            width: usize,
            height: usize,
            clip: *const usize,
            page: usize,
            radius: usize,
            out: *mut usize,
        ) -> usize;
        #[link_name = "fit-same"]
        fn with_same();
        #[link_name = "fit-above-zero"]
        fn with_above_zero();
    }
    static FIT: Fit = Fit { even, ring_count, place, called: [with_same, with_above_zero] };
    Some(&FIT)
}

#[cfg(not(inauguration_fit))]
pub fn fit() -> Option<&'static Fit> {
    None
}
