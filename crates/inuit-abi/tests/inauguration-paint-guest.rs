//! Compare the freestanding x86_64 object of `inaug/layout/paint.in` with the
//! distance of a point from the edge of a rounded rectangle and the coverage
//! of a pixel in the Rust.
//!
//! `inaug/layout/paint.in` holds `distance` and `coverage` of `inuit-soft`, and imports
//! every file that is written with whole numbers alone. All of them are compiled
//! into one object. The harness calls each function on the same numbers as the
//! Rust, over the cases of `inauguration-paint.rs` in `inuit-soft`, which calls
//! the library on this Mac. Every result must be the same to the bit. The Rust
//! does not say which of a positive and a negative zero `max` and `min` give, so
//! a case with zeros of different signs among its numbers is left out. One case
//! in ten of those drawn from the seed is read. Without the compiler `in`,
//! without `clang` or without a way to run code of x86_64 the test prints one
//! line and passes.

#[path = "common/guest.rs"]
mod guest;
#[path = "common/paint.rs"]
mod paint;

#[test]
fn guest_distances_and_coverage_match_rust() {
    guest::compare("paint", std::iter::once_with(|| paint::cases(21)));
}
