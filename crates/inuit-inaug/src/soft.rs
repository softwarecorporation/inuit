//! The binding of `inaug/soft.in`, the arithmetic of numbers of 32 bits in
//! software.
//!
//! That file is imported by `inaug/style.in`, so the library of `inaug/paint.in`
//! holds its functions too. The binding of `inaug/paint.in` names every
//! function of the library, and this binding keeps it through that one, so a
//! program that uses only this binding links the whole library.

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
    // A call from one function of the library to another is a branch to a fixed
    // distance, and the linker removes a function that nothing names. The
    // binding of `inaug/paint.in` names every function of the library, and
    // this keeps it through that binding.
    keeps: &'static crate::paint::Paint,
}

// The functions of `inaug/soft.in`, which only a build that has linked their library declares.
#[cfg(inauguration_soft)]
unsafe extern "C" {
    #[link_name = "inuit-soft-add"]
    pub(crate) fn add(left: usize, right: usize) -> usize;
    #[link_name = "inuit-soft-take"]
    pub(crate) fn take(left: usize, right: usize) -> usize;
    #[link_name = "inuit-soft-times"]
    pub(crate) fn times(left: usize, right: usize) -> usize;
    #[link_name = "inuit-soft-over"]
    pub(crate) fn over(left: usize, right: usize) -> usize;
    #[link_name = "inuit-soft-larger"]
    pub(crate) fn larger(left: usize, right: usize) -> usize;
    #[link_name = "inuit-soft-smaller"]
    pub(crate) fn smaller(left: usize, right: usize) -> usize;
    #[link_name = "inuit-soft-root"]
    pub(crate) fn root(bits: usize) -> usize;
    #[link_name = "soft-root-digits"]
    pub(crate) fn root_digits();
    #[link_name = "soft-width"]
    pub(crate) fn width();
    #[link_name = "soft-round"]
    pub(crate) fn round();
    #[link_name = "soft-make"]
    pub(crate) fn make();
    #[link_name = "soft-is-nan"]
    pub(crate) fn is_nan();
    #[link_name = "soft-is-zero"]
    pub(crate) fn is_zero();
    #[link_name = "soft-above"]
    pub(crate) fn above();
    #[link_name = "soft-below-magnitudes"]
    pub(crate) fn below_magnitudes();
    #[link_name = "soft-finish"]
    pub(crate) fn finish();
    #[link_name = "soft-nan"]
    pub(crate) fn nan();

}

/// The functions of `inaug/soft.in`.
#[cfg(inauguration_soft)]
pub(crate) static SOFT: Soft = Soft {
    add,
    take,
    times,
    over,
    root,
    larger,
    smaller,
    keeps: &crate::paint::PAINT,
};

/// The functions of `inaug/soft.in`, or `None` without the library.
#[cfg(inauguration_soft)]
pub fn soft() -> Option<&'static Soft> {
    crate::given(&SOFT)
}

#[cfg(not(inauguration_soft))]
pub fn soft() -> Option<&'static Soft> {
    None
}

impl Soft {
    /// The binding that names every function of the library this one belongs to.
    pub fn library(&self) -> &'static crate::paint::Paint {
        self.keeps
    }
}
