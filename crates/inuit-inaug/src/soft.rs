//! The binding of `inaug/layout/soft.in`, the arithmetic of numbers of 32 bits in
//! software.
//!
//! That file is imported by `inaug/layout/style.in`, so the library of `inaug/layout/paint.in`
//! holds its functions too.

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

/// The functions of `inaug/layout/soft.in`, each with the C calling convention. Each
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
}

// The functions of `inaug/layout/soft.in`, which only a build that has linked their library declares.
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

}

/// The functions of `inaug/layout/soft.in`.
#[cfg(inauguration_soft)]
static SOFT: Soft = Soft {
    add,
    take,
    times,
    over,
    root,
    larger,
    smaller,
};

/// The functions of `inaug/layout/soft.in`, or `None` without the library.
#[cfg(inauguration_soft)]
pub fn soft() -> Option<&'static Soft> {
    crate::given(&SOFT)
}

#[cfg(not(inauguration_soft))]
pub fn soft() -> Option<&'static Soft> {
    None
}
