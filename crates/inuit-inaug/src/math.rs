//! The binding of `inaug/math.in`, the arithmetic of rectangles and of
//! rounding. That file needs a compiler that has the type `f32` and passes a
//! number of it to and from C in a register of floats. Inauguration `0.9.322`
//! has no such type; the revision `cdfa540f` of Inauguration is the first that
//! does both.
//!
//! The functions here take and return numbers of 32 bits, as the functions of
//! `inuit_core::math` do. A rectangle comes out in four words of eight bytes
//! that the caller lends, each holding the 32 bits of one number.
//!
//! Each function has a second one beside it in the file, whose name ends in
//! `-bits` and which takes and gives the 32 bits of each number as integers.
//! The harness of the guest calls those, because its cases hold whole numbers
//! alone.

type One = unsafe extern "C" fn(value: f32) -> f32;

/// The functions of `inaug/math.in` that a test calls, each with the C calling
/// convention. They do what the functions of `inuit_core::math` do.
///
/// # Safety
///
/// Lend four writable words of eight bytes where a function writes a rectangle.
pub struct Math {
    /// Clamps a value between two others. A NaN comes back as it is.
    pub clamp: unsafe extern "C" fn(value: f32, low: f32, high: f32) -> f32,
    /// The largest whole number not greater than the value.
    pub floor: One,
    /// The smallest whole number not less than the value.
    pub ceil: One,
    /// The nearest whole number. Halfway cases go away from zero.
    pub round: One,
    /// The square root, and zero for a value that is not above zero.
    pub sqrt: One,
    /// The edge on the right of a rectangle.
    pub right: unsafe extern "C" fn(x: f32, w: f32) -> f32,
    /// The edge at the bottom of a rectangle.
    pub bottom: unsafe extern "C" fn(y: f32, h: f32) -> f32,
    /// 1 when a rectangle has no area, and 0 otherwise.
    pub is_empty: unsafe extern "C" fn(w: f32, h: f32) -> usize,
    /// 1 when a point is inside a rectangle, and 0 otherwise.
    pub contains: unsafe extern "C" fn(x: f32, y: f32, w: f32, h: f32, px: f32, py: f32) -> usize,
    /// 1 and the shared part in four words when two rectangles meet, and 0.
    pub intersect: unsafe extern "C" fn(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        other_x: f32,
        other_y: f32,
        other_w: f32,
        other_h: f32,
        out: *mut usize,
    ) -> usize,
    /// A rectangle grown on every side, in four words. Returns 0.
    pub inflated: unsafe extern "C" fn(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        dx: f32,
        dy: f32,
        out: *mut usize,
    ) -> usize,
}

/// The functions of `inaug/math.in`, or `None` without the library.
#[cfg(inauguration_math)]
pub fn math() -> Option<&'static Math> {
    unsafe extern "C" {
        #[link_name = "inuit-math-clamp"]
        fn clamp(value: f32, low: f32, high: f32) -> f32;
        #[link_name = "inuit-math-floor"]
        fn floor(value: f32) -> f32;
        #[link_name = "inuit-math-ceil"]
        fn ceil(value: f32) -> f32;
        #[link_name = "inuit-math-round"]
        fn round(value: f32) -> f32;
        #[link_name = "inuit-math-sqrt"]
        fn sqrt(value: f32) -> f32;
        #[link_name = "inuit-math-right"]
        fn right(x: f32, w: f32) -> f32;
        #[link_name = "inuit-math-bottom"]
        fn bottom(y: f32, h: f32) -> f32;
        #[link_name = "inuit-math-is-empty"]
        fn is_empty(w: f32, h: f32) -> usize;
        #[link_name = "inuit-math-contains"]
        fn contains(x: f32, y: f32, w: f32, h: f32, px: f32, py: f32) -> usize;
        #[link_name = "inuit-math-intersect"]
        fn intersect(
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            other_x: f32,
            other_y: f32,
            other_w: f32,
            other_h: f32,
            out: *mut usize,
        ) -> usize;
        #[link_name = "inuit-math-inflated"]
        fn inflated(x: f32, y: f32, w: f32, h: f32, dx: f32, dy: f32, out: *mut usize) -> usize;
    }
    static MATH: Math = Math {
        clamp,
        floor,
        ceil,
        round,
        sqrt,
        right,
        bottom,
        is_empty,
        contains,
        intersect,
        inflated,
    };
    crate::given(&MATH)
}

#[cfg(not(inauguration_math))]
pub fn math() -> Option<&'static Math> {
    None
}
