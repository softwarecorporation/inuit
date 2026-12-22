//! The binding of `inaug/edge.in`, the distance of a point from the edge of a
//! rounded rectangle and the coverage of a pixel, written with numbers of 32
//! bits as the Rust writes them. That file imports `inaug/math.in`, which has
//! the square root, so the library holds its functions too. The functions take
//! and give numbers of 32 bits through C in registers of floats.

/// Gives how far a point is from the edge of a rounded rectangle. The rectangle
/// and its four radii are four words each, with the 32 bits of a number in the
/// low half of every word.
///
/// # Safety
///
/// Lend two readable rectangles of four words at `rect` and `radii`.
pub type EdgeDistance =
    unsafe extern "C" fn(px: f32, py: f32, rect: *const usize, radii: *const usize) -> f32;

/// Gives how much of a pixel a surface covers, from 0 to 255, at the distance
/// `d` from its edge.
///
/// # Safety
///
/// The function reads and writes nothing but its argument and its result.
pub type EdgeCoverage = unsafe extern "C" fn(d: f32) -> usize;

/// The functions of `inaug/edge.in`, each with the C calling convention.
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
        unsafe { (self.distance)(px, py, rect.as_ptr(), radii.as_ptr()) }
    }

    /// How much of a pixel a surface covers at a distance from its edge, from 0
    /// to 255, as `coverage` does in the Rust.
    pub fn coverage_of(&self, d: f32) -> u32 {
        // SAFETY: the function reads and writes nothing but its argument and its result.
        unsafe { (self.coverage)(d) as u32 }
    }
}

// The functions of `inaug/edge.in`, which only a build that has linked their
// library declares.
#[cfg(inauguration_edge)]
unsafe extern "C" {
    #[link_name = "inuit-edge-distance"]
    fn distance(px: f32, py: f32, rect: *const usize, radii: *const usize) -> f32;
    #[link_name = "inuit-edge-coverage"]
    fn coverage(d: f32) -> usize;
}

/// The functions of `inaug/edge.in`.
#[cfg(inauguration_edge)]
static EDGE: Edge = Edge { distance, coverage };

/// The functions of `inaug/edge.in`, or `None` without the library.
#[cfg(inauguration_edge)]
pub fn edge() -> Option<&'static Edge> {
    crate::given(&EDGE)
}

#[cfg(not(inauguration_edge))]
pub fn edge() -> Option<&'static Edge> {
    None
}
