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

/// The cases of the Mac test `inauguration-paint.rs` in `inuit-soft`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-soft/tests/common/paint.rs"]
mod paint;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in ten.
const EVERY: usize = 10;

/// The cases of kind 21 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(21u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    paint::for_each(EVERY, |ask| {
        if !paint::same_on_every_machine(ask) {
            return;
        }
        let (function, words): (u64, Vec<u64>) = match ask {
            paint::Ask::Distance(px, py, rect, radii) => {
                let mut words = vec![u64::from(*px), u64::from(*py)];
                words.extend(rect.iter().chain(radii.iter()).map(|bits| u64::from(*bits)));
                (0, words)
            }
            paint::Ask::Coverage(d) => (1, vec![u64::from(*d)]),
        };
        bytes.extend(function.to_le_bytes());
        let mut input = vec![0u64; 10];
        input[..words.len()].copy_from_slice(&words);
        for word in input {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(paint::answer(ask).to_le_bytes());
        count += 1;
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

#[test]
fn guest_distances_and_coverage_match_rust() {
    guest::compare("paint", std::iter::once_with(cases));
}
