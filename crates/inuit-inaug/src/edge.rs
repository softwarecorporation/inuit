//! The binding of `inaug/scene/edge.in`, the distance of a point from the edge of a
//! rounded rectangle and the coverage of a pixel, written with numbers of 32
//! bits as the Rust writes them. That file imports `inaug/scene/math.in`, which has
//! the square root, so the library holds its functions too.
//!
//! Rust calls the functions of the file whose names end in `-bits`, which take
//! and give the 32 bits of each number as integers. So nothing depends on the
//! way a compiler passes a number of 32 bits through C, and a NaN that is not
//! quiet crosses as it is.

/// Gives how far a point is from the edge of a rounded rectangle. The point and
/// the distance are the 32 bits of a number, and the rectangle and its four
/// radii are four words each, with the 32 bits of a number in the low half of
/// every word.
///
/// # Safety
///
/// Lend two readable rectangles of four words at `rect` and `radii`.
pub type EdgeDistance = unsafe extern "C" fn(px: u32, py: u32, rect: *const usize, radii: *const usize) -> u32;

/// Gives how much of a pixel a surface covers, from 0 to 255, at the distance
/// `d` from its edge, which is the 32 bits of a number.
///
/// # Safety
///
/// The function reads and writes nothing but its argument and its result.
pub type EdgeCoverage = unsafe extern "C" fn(bits: u32) -> usize;

/// The functions of `inaug/scene/edge.in`, each with the C calling convention.
pub struct Edge {
    /// The distance of a point from the edge of a rounded rectangle.
    pub distance: EdgeDistance,
    /// How much of a pixel a surface covers at a distance.
    pub coverage: EdgeCoverage,
}

impl Edge {
    /// How far a point is from the edge of a rounded rectangle. The distance is
    /// negative inside the rectangle and positive outside it, as `distance`
    /// does in the Rust.
    pub fn distance_of(&self, px: f32, py: f32, rect: [f32; 4], radii: [f32; 4]) -> f32 {
        let rect = rect.map(|number| number.to_bits() as usize);
        let radii = radii.map(|number| number.to_bits() as usize);
        // SAFETY: the function is lent two rectangles of four numbers.
        f32::from_bits(unsafe { (self.distance)(px.to_bits(), py.to_bits(), rect.as_ptr(), radii.as_ptr()) })
    }

    /// How much of a pixel a surface covers at a distance from its edge, from 0
    /// to 255, as `coverage` does in the Rust.
    pub fn coverage_of(&self, d: f32) -> u32 {
        // SAFETY: the function reads and writes nothing but its argument and its result.
        unsafe { (self.coverage)(d.to_bits()) as u32 }
    }
}

// The functions of `inaug/scene/edge.in`, which only a build that has linked their
// library declares.
#[cfg(inauguration_edge)]
unsafe extern "C" {
    #[link_name = "inuit-edge-distance-bits"]
    fn distance(px: u32, py: u32, rect: *const usize, radii: *const usize) -> u32;
    #[link_name = "inuit-edge-coverage-bits"]
    fn coverage(bits: u32) -> usize;
}

/// The functions of `inaug/scene/edge.in`.
#[cfg(inauguration_edge)]
static EDGE: Edge = Edge { distance, coverage };

/// The functions of `inaug/scene/edge.in`, or `None` without the library.
#[cfg(inauguration_edge)]
pub fn edge() -> Option<&'static Edge> {
    crate::given(&EDGE)
}

#[cfg(not(inauguration_edge))]
pub fn edge() -> Option<&'static Edge> {
    None
}
