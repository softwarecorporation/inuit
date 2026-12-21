//! The binding of `inaug/math.in`, the arithmetic of rectangles and of
//! rounding. That file needs a compiler that has the type `f32`.
//!
//! The functions there take and return numbers of 32 bits, which such a
//! compiler does not yet pass to and from C in a float register. So each has a
//! second one beside it, whose name ends in `-bits`: the functions here. Each
//! takes the 32 bits of a number as an integer and gives the 32 bits of each
//! result as an integer. A rectangle comes out in four words of eight bytes,
//! each holding the 32 bits of one number.

type One = unsafe extern "C" fn(value: u32) -> u32;

/// The functions of `inaug/math.in` that a test calls, each with the C calling
/// convention. They do what the functions of `inuit_core::math` do.
///
/// # Safety
///
/// Lend four writable words of eight bytes where a function writes a rectangle.
pub struct Math {
    /// Clamps a value between two others. A NaN comes back as it is.
    pub clamp: unsafe extern "C" fn(value: u32, low: u32, high: u32) -> u32,
    /// The largest whole number not greater than the value.
    pub floor: One,
    /// The smallest whole number not less than the value.
    pub ceil: One,
    /// The nearest whole number. Halfway cases go away from zero.
    pub round: One,
    /// The square root, and zero for a value that is not above zero.
    pub sqrt: One,
    /// The edge on the right of a rectangle.
    pub right: unsafe extern "C" fn(x: u32, w: u32) -> u32,
    /// The edge at the bottom of a rectangle.
    pub bottom: unsafe extern "C" fn(y: u32, h: u32) -> u32,
    /// 1 when a rectangle has no area, and 0 otherwise.
    pub is_empty: unsafe extern "C" fn(w: u32, h: u32) -> usize,
    /// 1 when a point is inside a rectangle, and 0 otherwise.
    pub contains: unsafe extern "C" fn(x: u32, y: u32, w: u32, h: u32, px: u32, py: u32) -> usize,
    /// 1 and the shared part in four words when two rectangles meet, and 0.
    pub intersect: unsafe extern "C" fn(
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        other_x: u32,
        other_y: u32,
        other_w: u32,
        other_h: u32,
        out: *mut usize,
    ) -> usize,
    /// A rectangle grown on every side, in four words. Returns 0.
    pub inflated: unsafe extern "C" fn(x: u32, y: u32, w: u32, h: u32, dx: u32, dy: u32, out: *mut usize) -> usize,
    // The same functions with numbers of 32 bits going in and coming out, as
    // `inuit_core::math` has them. They cannot be called through C until the
    // compiler passes such a number in a float register.
    called: [unsafe extern "C" fn(); 12],
}

impl Math {
    /// How many functions of `inaug/math.in` this binding names.
    pub fn kept(&self) -> usize {
        11 + self.called.len()
    }
}

/// The functions of `inaug/math.in`, or `None` without the library.
#[cfg(inauguration_math)]
pub fn math() -> Option<&'static Math> {
    unsafe extern "C" {
        #[link_name = "inuit-math-clamp-bits"]
        fn clamp(value: u32, low: u32, high: u32) -> u32;
        #[link_name = "inuit-math-floor-bits"]
        fn floor(value: u32) -> u32;
        #[link_name = "inuit-math-ceil-bits"]
        fn ceil(value: u32) -> u32;
        #[link_name = "inuit-math-round-bits"]
        fn round(value: u32) -> u32;
        #[link_name = "inuit-math-sqrt-bits"]
        fn sqrt(value: u32) -> u32;
        #[link_name = "inuit-math-right-bits"]
        fn right(x: u32, w: u32) -> u32;
        #[link_name = "inuit-math-bottom-bits"]
        fn bottom(y: u32, h: u32) -> u32;
        #[link_name = "inuit-math-is-empty-bits"]
        fn is_empty(w: u32, h: u32) -> usize;
        #[link_name = "inuit-math-contains-bits"]
        fn contains(x: u32, y: u32, w: u32, h: u32, px: u32, py: u32) -> usize;
        #[link_name = "inuit-math-intersect-bits"]
        fn intersect(x: u32, y: u32, w: u32, h: u32, other_x: u32, other_y: u32, other_w: u32, other_h: u32, out: *mut usize) -> usize;
        #[link_name = "inuit-math-inflated-bits"]
        fn inflated(x: u32, y: u32, w: u32, h: u32, dx: u32, dy: u32, out: *mut usize) -> usize;
        #[link_name = "inuit-math-clamp"]
        fn with_clamp();
        #[link_name = "inuit-math-floor"]
        fn with_floor();
        #[link_name = "inuit-math-ceil"]
        fn with_ceil();
        #[link_name = "inuit-math-round"]
        fn with_round();
        #[link_name = "inuit-math-sqrt"]
        fn with_sqrt();
        #[link_name = "inuit-math-right"]
        fn with_right();
        #[link_name = "inuit-math-bottom"]
        fn with_bottom();
        #[link_name = "inuit-math-is-empty"]
        fn with_is_empty();
        #[link_name = "inuit-math-contains"]
        fn with_contains();
        #[link_name = "inuit-math-intersect"]
        fn with_intersect();
        #[link_name = "inuit-math-inflated"]
        fn with_inflated();
        #[link_name = "math-negate"]
        fn with_negate();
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
        called: [
            with_clamp, with_floor, with_ceil, with_round, with_sqrt, with_right, with_bottom, with_is_empty, with_contains,
            with_intersect, with_inflated, with_negate,
        ],
    };
    Some(&MATH)
}

#[cfg(not(inauguration_math))]
pub fn math() -> Option<&'static Math> {
    None
}
