//! The binding of `inaug/paint.in`, the distance of a point from the edge of a
//! rounded rectangle and the coverage of a pixel. That file imports
//! `inaug/fit.in`, so the library holds every file written with whole numbers
//! alone. This binding names every function of the six files, and the other
//! four bindings keep the library through it.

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

/// The functions of `inaug/paint.in`, each with the C calling convention.
pub struct Paint {
    /// The distance of a point from the edge of a rounded rectangle.
    pub distance: Distance,
    /// How much of a pixel a surface covers at a distance.
    pub coverage: Coverage,
    // A call from one function of the library to another is a branch to a
    // fixed distance, and the linker removes a function that nothing names.
    // So every function of the five other files is named here too, as the
    // binding of its file declares it: a program that draws through this
    // binding alone keeps the whole library.
    /// `even` and `ring_count` of `inaug/fit.in`.
    pub corners: [crate::fit::Four; 2],
    /// `place` of `inaug/fit.in`.
    pub placing: crate::fit::Placing,
    /// `fixed` and `limit_of` of `inaug/layout.in`.
    pub one: [crate::layout::One; 2],
    /// `width_of` and `height_of` of `inaug/layout.in`.
    pub two: [crate::layout::Two; 2],
    /// `sized` of `inaug/layout.in`.
    pub sized: crate::layout::Sized,
    /// `along` and `across` of `inaug/layout.in`.
    pub pair: [crate::layout::Pair; 2],
    /// `gaps` of `inaug/layout.in`.
    pub gaps: crate::layout::Gaps,
    /// `clipped` of `inaug/layout.in`.
    pub clipped: crate::layout::Clipped,
    /// `leading`, `border_width`, `border`, `rounding` and `gap_points` of `inaug/style.in`.
    pub classes: [crate::style::ReadClass; 5],
    /// `stack_gaps` of `inaug/style.in`.
    pub stack_gaps: crate::style::StackGaps,
    /// The reader of `inaug/decimal.in`.
    pub decimal: crate::decimal::ReadDecimal,
    /// The square root of `inaug/soft.in`.
    pub root: crate::soft::Single,
    /// The six operations on two numbers of `inaug/soft.in`.
    pub both: [crate::soft::Both; 6],
    // The helpers of the six files, which Rust never calls.
    called: [unsafe extern "C" fn(); 37],
}

impl Paint {
    /// How many functions of the six files this binding names, which keeps them
    /// all for the linker.
    pub fn kept(&self) -> usize {
        2 + self.corners.len()
            + 1
            + self.one.len()
            + self.two.len()
            + 1
            + self.pair.len()
            + 1
            + 1
            + self.classes.len()
            + 1
            + 1
            + 1
            + self.both.len()
            + self.called.len()
    }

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

// The functions of `inaug/paint.in`, which only a build that has linked their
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
    #[link_name = "paint-below"]
    fn below();
    #[link_name = "paint-absolute"]
    fn absolute();
    #[link_name = "paint-estimate"]
    fn estimate();
    #[link_name = "paint-whole"]
    fn whole();
}

/// The functions of `inaug/paint.in` and of the five files it holds.
#[cfg(inauguration_paint)]
pub(crate) static PAINT: Paint = Paint {
    distance,
    coverage,
    corners: [crate::fit::even, crate::fit::ring_count],
    placing: crate::fit::place,
    one: [crate::layout::fixed, crate::layout::limit_of],
    two: [crate::layout::width_of, crate::layout::height_of],
    sized: crate::layout::sized,
    pair: [crate::layout::along, crate::layout::across],
    gaps: crate::layout::gaps,
    clipped: crate::layout::clipped,
    classes: [
        crate::style::leading,
        crate::style::border_width,
        crate::style::border,
        crate::style::rounding,
        crate::style::gap_points,
    ],
    stack_gaps: crate::style::stack_gaps,
    decimal: crate::decimal::read,
    root: crate::soft::root,
    both: [
        crate::soft::add,
        crate::soft::take,
        crate::soft::times,
        crate::soft::over,
        crate::soft::larger,
        crate::soft::smaller,
    ],
    called: [
        // paint.in
        below,
        absolute,
        estimate,
        whole,
        // fit.in
        crate::fit::same,
        crate::fit::above_zero,
        // layout.in
        crate::layout::above,
        crate::layout::whole,
        // style.in
        crate::style::matches,
        crate::style::is,
        crate::style::ends,
        crate::style::lives,
        crate::style::not_negative,
        crate::style::above_two,
        crate::style::times_power,
        crate::style::four_times,
        // decimal.in
        crate::decimal::byte,
        crate::decimal::digit,
        crate::decimal::ten,
        crate::decimal::zero,
        crate::decimal::step,
        crate::decimal::raise,
        crate::decimal::divide,
        crate::decimal::bits,
        crate::decimal::drop,
        crate::decimal::special,
        crate::decimal::round,
        // soft.in
        crate::soft::root_digits,
        crate::soft::width,
        crate::soft::round,
        crate::soft::make,
        crate::soft::is_nan,
        crate::soft::is_zero,
        crate::soft::above,
        crate::soft::below_magnitudes,
        crate::soft::finish,
        crate::soft::nan,
    ],
};

/// The functions of `inaug/paint.in`, or `None` without the library.
#[cfg(inauguration_paint)]
pub fn paint() -> Option<&'static Paint> {
    crate::given(&PAINT)
}

#[cfg(not(inauguration_paint))]
pub fn paint() -> Option<&'static Paint> {
    None
}
