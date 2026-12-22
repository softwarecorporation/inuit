//! Compare the freestanding x86_64 object of `inaug/data/float.in` with the
//! arithmetic of the Rust over the cases that the Mac test reads too.
//!
//! `inaug/data/float.in` needs no memory, no data and nothing lent: each of its four
//! functions takes the bits of a number of 64 bits and returns the bits of its
//! result, made with whole numbers only. The harness calls `inuit-float-from-word`,
//! `inuit-float-times-ten`, `inuit-float-over-ten` or `inuit-float-lives` with the
//! same bits as the Rust and demands that every bit of the result is the same
//! as the Rust's own arithmetic gives. The harness loads the object whole, so
//! its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-float.rs` in `inuit-core`, which calls
//! the library on this Mac: every exponent with significands at their edges,
//! the neighbours of every power of ten, every whole number up to 65,536 and
//! the values halfway between two floats, chains of four hundred steps, and
//! millions of patterns of bits from a fixed seed. One case in thirty of the
//! groups from the seed is written, and every structured case. Without the
//! compiler `in`, without `clang` or without an x86_64 runtime the test prints
//! one line and passes.

/// The cases of the Mac test `inauguration-float.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/floats.rs"]
mod floats;

use floats::Ask;

#[path = "common/guest.rs"]
mod guest;

/// How many cases of the groups from the seed are written: one in thirty.
const EVERY: usize = 30;

/// The cases of kind 13 for the harness: every call, with the bits the Rust
/// gives for it.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(13u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = floats::for_each(EVERY, |case| {
        let (ask, input) = match case.ask {
            Ask::FromWord(word) => (0, word),
            Ask::TimesTen(bits) => (1, bits),
            Ask::OverTen(bits) => (2, bits),
            Ask::Lives(bits) => (3, bits),
        };
        bytes.push(ask);
        bytes.extend([0; 7]);
        bytes.extend(input.to_le_bytes());
        bytes.extend(case.expected.to_le_bytes());
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_floats_match_rust() {
    guest::compare("float", std::iter::once_with(cases));
}
