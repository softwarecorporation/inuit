//! The binding of `inaug/scene/math.in`, the arithmetic of rectangles and of
//! rounding. That file needs a compiler that has the type `f32`. Inauguration
//! `0.9.322` has no such type.
//!
//! The functions here take and return numbers of 32 bits, as the functions of
//! `inuit_core::math` do. A rectangle comes out in four words of eight bytes
//! that the caller lends, each holding the 32 bits of one number.
//!
//! Rust calls the functions of the file whose names end in `-bits`, which take
//! and give the 32 bits of each number as integers. So nothing depends on the
//! way a compiler passes a number of 32 bits through C, and a NaN that is not
//! quiet crosses as it is. The guest harness calls the same integer entries.

type One = unsafe extern "C" fn(bits: u32) -> u32;

/// The functions of `inaug/scene/math.in` that a test calls, each with the C calling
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
    /// Round a device coordinate to a whole logical point at this scale.
    pub snap: unsafe extern "C" fn(edge: u32, scale: u32) -> u32,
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
}

/// The functions of `inaug/scene/math.in`, or `None` without the library.
#[cfg(inauguration_math)]
pub fn math() -> Option<&'static Math> {
    unsafe extern "C" {
        #[link_name = "inuit-math-clamp-bits"]
        fn clamp(value: u32, low: u32, high: u32) -> u32;
        #[link_name = "inuit-math-floor-bits"]
        fn floor(bits: u32) -> u32;
        #[link_name = "inuit-math-ceil-bits"]
        fn ceil(bits: u32) -> u32;
        #[link_name = "inuit-math-round-bits"]
        fn round(bits: u32) -> u32;
        #[link_name = "inuit-math-snap-bits"]
        fn snap(edge: u32, scale: u32) -> u32;
        #[link_name = "inuit-math-sqrt-bits"]
        fn sqrt(bits: u32) -> u32;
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
    }
    static MATH: Math = Math {
        clamp,
        floor,
        ceil,
        round,
        snap,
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

/// Project a device rectangle using the parent's measured and placed origins.
#[cfg(inauguration_math)]
pub fn device_rect(rect: [f32; 4], parent: [f32; 2], placed: [f32; 2]) -> Option<[f32; 4]> {
    unsafe extern "C" {
        #[link_name = "inuit-math-device-bits"]
        fn device(x: u32, y: u32, w: u32, h: u32, px: u32, py: u32, left: u32, top: u32, out: *mut usize) -> usize;
    }
    math()?;
    let [x, y, w, h] = rect.map(f32::to_bits);
    let [px, py] = parent.map(f32::to_bits);
    let [left, top] = placed.map(f32::to_bits);
    let mut out = [0; 4];
    // SAFETY: the only pointer is writable for the four result words.
    unsafe { device(x, y, w, h, px, py, left, top, out.as_mut_ptr()) };
    Some(out.map(|word| f32::from_bits(word as u32)))
}

#[cfg(not(inauguration_math))]
pub fn device_rect(_: [f32; 4], _: [f32; 2], _: [f32; 2]) -> Option<[f32; 4]> { None }
