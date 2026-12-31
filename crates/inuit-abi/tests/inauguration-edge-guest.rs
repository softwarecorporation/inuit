//! Compare the freestanding x86_64 object of `inaug/scene/edge.in` with the distance
//! of a point from the edge of a rounded rectangle and the coverage of a pixel
//! in the Rust.
//!
//! `inaug/scene/edge.in` holds `distance` and `coverage` of `inuit-soft` written with
//! numbers of 32 bits, and imports `inaug/scene/math.in`, which has the square root.
//! The compiler computes those numbers for the guest in software, with no
//! instruction of a vector register. The harness calls the two functions that
//! take the bits of the numbers on the same cases as
//! `inauguration-paint-guest.rs`, which the compiler writes for
//! `x86_64-unknown-none`. Every result must be the same to the bit, with one
//! exception. The Rust does not say which NaN an operation makes, and it gives
//! other bits for it on a processor of Arm than on one of x86: so a case where
//! the Rust gives a NaN passes when the code of the guest gives one too. A case
//! with zeros of different signs among its numbers is left out, since the Rust
//! does not say which of them `max` and `min` give. One case in ten of those
//! drawn from the seed is read. Without the compiler `in`, without `clang` or
//! without a way to run code of x86_64 the test prints one line and passes.

#[path = "common/guest.rs"]
mod guest;
#[path = "common/paint.rs"]
mod paint;

#[test]
fn guest_distances_and_coverage_in_numbers_of_32_bits_match_rust() {
    guest::compare("edge", std::iter::once_with(|| paint::cases(22)));
}
