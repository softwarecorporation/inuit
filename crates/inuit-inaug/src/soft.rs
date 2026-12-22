//! The binding of `inaug/soft.in`, the arithmetic of numbers of 32 bits in
//! software.
//!
//! That file is imported by `inaug/style.in`, so the library of the class names
//! holds its functions too. A program that calls only [`soft`] links that
//! library, and must call [`crate::style`] and [`crate::decimal`] as well, so
//! that every function of it is named: with the compiler installed on this Mac
//! a call is a branch to a fixed distance, and a function that nothing names
//! is removed.

/// An operation on one number of 32 bits, given as its bits.
///
/// # Safety
///
/// The function reads and writes nothing but its argument and its result.
pub type Single = unsafe extern "C" fn(bits: usize) -> usize;

/// An operation on two numbers of 32 bits, given as their bits.
///
/// # Safety
///
/// The function reads and writes nothing but its arguments and its result.
pub type Both = unsafe extern "C" fn(left: usize, right: usize) -> usize;

/// The functions of `inaug/soft.in`, each with the C calling convention. Each
/// gives the bits IEEE 754 asks for, which are the bits the Rust gives.
pub struct Soft {
    /// The sum, as `+` gives it in the Rust.
    pub add: Both,
    /// The first number less the second, as `-` gives it.
    pub take: Both,
    /// The product, as `*` gives it.
    pub times: Both,
    /// The first number by the second, as `/` gives it.
    pub over: Both,
    /// The square root, as `sqrt` gives it.
    pub root: Single,
    /// The larger of the two, as `max` gives it.
    pub larger: Both,
    /// The smaller of the two, as `min` gives it.
    pub smaller: Both,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 10],
}

impl Soft {
    /// How many functions of `inaug/soft.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        7 + self.called.len()
    }
}

/// The functions of `inaug/soft.in`, or `None` without the library.
#[cfg(inauguration_soft)]
pub fn soft() -> Option<&'static Soft> {
    unsafe extern "C" {
        #[link_name = "inuit-soft-add"]
        fn add(left: usize, right: usize) -> usize;
        #[link_name = "inuit-soft-take"]
        fn take(left: usize, right: usize) -> usize;
        #[link_name = "inuit-soft-times"]
        fn times(left: usize, right: usize) -> usize;
        #[link_name = "inuit-soft-over"]
        fn over(left: usize, right: usize) -> usize;
        #[link_name = "inuit-soft-larger"]
        fn larger(left: usize, right: usize) -> usize;
        #[link_name = "inuit-soft-smaller"]
        fn smaller(left: usize, right: usize) -> usize;
        #[link_name = "inuit-soft-root"]
        fn root(bits: usize) -> usize;
        #[link_name = "soft-root-digits"]
        fn with_root_digits();
        #[link_name = "soft-width"]
        fn with_width();
        #[link_name = "soft-round"]
        fn with_round();
        #[link_name = "soft-make"]
        fn with_make();
        #[link_name = "soft-is-nan"]
        fn with_is_nan();
        #[link_name = "soft-is-zero"]
        fn with_is_zero();
        #[link_name = "soft-above"]
        fn with_above();
        #[link_name = "soft-below-magnitudes"]
        fn with_below_magnitudes();
        #[link_name = "soft-finish"]
        fn with_finish();
        #[link_name = "soft-nan"]
        fn with_nan();
    }
    static SOFT: Soft = Soft {
        add,
        take,
        times,
        over,
        root,
        larger,
        smaller,
        called: [
            with_root_digits,
            with_width,
            with_round,
            with_make,
            with_is_nan,
            with_is_zero,
            with_above,
            with_below_magnitudes,
            with_finish,
            with_nan,
        ],
    };
    Some(&SOFT)
}

#[cfg(not(inauguration_soft))]
pub fn soft() -> Option<&'static Soft> {
    None
}
