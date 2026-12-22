//! The binding of `inaug/layout/paint.in`, the distance of a point from the edge of a
//! rounded rectangle and the coverage of a pixel. That file imports
//! `inaug/layout/fit.in`, so the library holds every file written with whole numbers
//! alone.

/// Gives how far a point is from the edge of a rounded rectangle. The rectangle
/// and its four radii are four words each, with the bits of numbers of 32 bits.
/// Writes the bits of the distance to `out[0]`: negative inside the rectangle
/// and positive outside it. Returns 1.
///
/// # Safety
///
/// Lend two readable rectangles of four words at `rect` and `radii`, and one
/// writable word at `out`.
pub type Distance = unsafe extern "C" fn(
    px: usize,
    py: usize,
    rect: *const usize,
    radii: *const usize,
    out: *mut usize,
) -> usize;

/// Gives how much of a pixel a surface covers, from 0 to 255, at the distance
/// `d` from its edge, given as the bits of a number. Writes the count to
/// `out[0]`. Returns 1.
///
/// # Safety
///
/// Lend one writable word at `out`.
pub type Coverage = unsafe extern "C" fn(d: usize, out: *mut usize) -> usize;

/// The functions of `inaug/layout/paint.in`, each with the C calling convention.
pub struct Paint {
    /// The distance of a point from the edge of a rounded rectangle.
    pub distance: Distance,
    /// How much of a pixel a surface covers at a distance.
    pub coverage: Coverage,
}

impl Paint {
    /// How far a point is from the edge of a rounded rectangle, as `distance`
    /// does in the Rust.
    pub fn distance_of(&self, px: f32, py: f32, rect: [f32; 4], radii: [f32; 4]) -> f32 {
        let rect = rect.map(|number| number.to_bits() as usize);
        let radii = radii.map(|number| number.to_bits() as usize);
        let mut out = [0usize; 1];
        // SAFETY: the function is lent two rectangles of four words and one word to write.
        unsafe {
            (self.distance)(
                px.to_bits() as usize,
                py.to_bits() as usize,
                rect.as_ptr(),
                radii.as_ptr(),
                out.as_mut_ptr(),
            );
        }
        f32::from_bits(out[0] as u32)
    }

    /// How much of a pixel a surface covers at a distance from its edge, from 0
    /// to 255, as `coverage` does in the Rust.
    pub fn coverage_of(&self, d: f32) -> u32 {
        let mut out = [0usize; 1];
        // SAFETY: the function is lent one word to write.
        unsafe {
            (self.coverage)(d.to_bits() as usize, out.as_mut_ptr());
        }
        out[0] as u32
    }
}

// The functions of `inaug/layout/paint.in`, which only a build that has linked their
// library declares. The functions of the five files it holds are declared by
// their own bindings.
#[cfg(inauguration_paint)]
unsafe extern "C" {
    #[link_name = "inuit-paint-distance"]
    pub(crate) fn distance(
        px: usize,
        py: usize,
        rect: *const usize,
        radii: *const usize,
        out: *mut usize,
    ) -> usize;
    #[link_name = "inuit-paint-coverage"]
    pub(crate) fn coverage(d: usize, out: *mut usize) -> usize;
}

/// The functions of `inaug/layout/paint.in`.
#[cfg(inauguration_paint)]
static PAINT: Paint = Paint { distance, coverage };

/// The functions of `inaug/layout/paint.in`, or `None` without the library.
#[cfg(inauguration_paint)]
pub fn paint() -> Option<&'static Paint> {
    crate::given(&PAINT)
}

#[cfg(not(inauguration_paint))]
pub fn paint() -> Option<&'static Paint> {
    None
}
