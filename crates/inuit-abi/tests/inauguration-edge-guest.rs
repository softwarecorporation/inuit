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

/// The cases of the Mac tests `inauguration-paint.rs` and `inauguration-edge.rs`
/// in `inuit-soft`. A guest test reads the same cases, so they cannot drift
/// apart.
#[path = "../../inuit-soft/tests/common/paint.rs"]
mod paint;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in ten.
const EVERY: usize = 10;

/// The cases of kind 22 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(22u32.to_le_bytes());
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
fn guest_distances_and_coverage_in_numbers_of_32_bits_match_rust() {
    guest::compare("edge", std::iter::once_with(cases));
}
