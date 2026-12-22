//! The binding of `inaug/paint.in`, the distance of a point from the edge of a
//! rounded rectangle and the coverage of a pixel. That file imports
//! `inaug/fit.in`, so the library holds every file written with whole numbers
//! alone. This binding names the functions of its own file; the others are
//! named by [`crate::keep_whole_numbers`], which a program that uses only this
//! binding must call.

/// Gives how far a point is from the edge of a rounded rectangle. The rectangle
/// and its four radii are four words each, with the bits of numbers of 32 bits.
/// Writes the bits of the distance to `out[0]`: negative inside the rectangle
/// and positive outside it. Returns 1.
///
/// # Safety
///
/// Lend two readable rectangles of four words at `rect` and `radii`, and one
/// writable word at `out`.
pub type Distance = unsafe extern "C" fn(px: usize, py: usize, rect: *const usize, radii: *const usize, out: *mut usize) -> usize;

/// Gives how much of a pixel a surface covers, from 0 to 255, at the distance
/// `d` from its edge, given as the bits of a number. Writes the count to
/// `out[0]`. Returns 1.
///
/// # Safety
///
/// Lend one writable word at `out`.
pub type Coverage = unsafe extern "C" fn(d: usize, out: *mut usize) -> usize;

/// The functions of `inaug/paint.in`, each with the C calling convention.
pub struct Paint {
    /// The distance of a point from the edge of a rounded rectangle.
    pub distance: Distance,
    /// How much of a pixel a surface covers at a distance.
    pub coverage: Coverage,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 4],
}

impl Paint {
    /// How many functions of `inaug/paint.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        2 + self.called.len()
    }
}

/// The functions of `inaug/paint.in`, or `None` without the library.
#[cfg(inauguration_paint)]
pub fn paint() -> Option<&'static Paint> {
    unsafe extern "C" {
        #[link_name = "inuit-paint-distance"]
        fn distance(px: usize, py: usize, rect: *const usize, radii: *const usize, out: *mut usize) -> usize;
        #[link_name = "inuit-paint-coverage"]
        fn coverage(d: usize, out: *mut usize) -> usize;
        #[link_name = "paint-below"]
        fn with_below();
        #[link_name = "paint-absolute"]
        fn with_absolute();
        #[link_name = "paint-estimate"]
        fn with_estimate();
        #[link_name = "paint-whole"]
        fn with_whole();
    }
    static PAINT: Paint = Paint { distance, coverage, called: [with_below, with_absolute, with_estimate, with_whole] };
    Some(&PAINT)
}

#[cfg(not(inauguration_paint))]
pub fn paint() -> Option<&'static Paint> {
    None
}
