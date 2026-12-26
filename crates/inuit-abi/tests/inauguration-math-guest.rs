//! Compare the freestanding x86_64 object of `inaug/scene/math.in` with the
//! arithmetic of the Rust over the cases that the Mac test reads too.
//!
//! `inaug/scene/math.in` needs no memory, no data and nothing lent, except four words
//! where three of its functions write a rectangle. The harness calls twelve
//! functions whose names end in `-bits`: each takes the 32 bits of its numbers
//! as integers and gives the 32 bits of its results as integers. It calls them
//! on the same bits as the Rust
//! and demands that every bit of every result, and of every word written, is
//! the same, and that nothing is written when two rectangles do not meet. The
//! harness loads the object whole, so its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-math.rs` in `inuit-core`, which calls
//! the library on this Mac: the numbers at their edges two and three at a time,
//! and millions of patterns of bits from a fixed seed. One case in a hundred of
//! those drawn from the seed is written, and every other case. Without the
//! compiler `in`, without `clang` or without an x86_64 runtime the test prints
//! one line and passes.
//!
//! The file needs a compiler that has the type `f32`, which the release
//! `0.9.322` of Inauguration has not. When the compiler the test finds cannot read a number
//! of that type, the test prints one line and passes. Any other failure of the
//! compile fails the test.

/// The cases of the Mac test `inauguration-math.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/rects.rs"]
mod rects;

use rects::Ask;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in a hundred.
const EVERY: usize = 100;

/// The cases of kind 14 for the harness: every call, with the 32 bits the Rust
/// gives for it.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(14u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    // The Rust and the guest's code run here on two kinds of machine, which give
    // different bits to a NaN that an operation makes.
    let count = rects::for_each(EVERY, false, |case| {
        let ask = match &case.ask {
            Ask::Clamp(_) => 0,
            Ask::Floor(_) => 1,
            Ask::Ceil(_) => 2,
            Ask::Round(_) => 3,
            Ask::Sqrt(_) => 4,
            Ask::Right(_) => 5,
            Ask::Bottom(_) => 6,
            Ask::Empty(_) => 7,
            Ask::Contains(_) => 8,
            Ask::Meet(_) => 9,
            Ask::Inflate(_) => 10,
            Ask::Device(_) => 11,
        };
        let inputs = case.ask.inputs();
        bytes.push(ask);
        bytes.extend([0; 7]);
        let mut all = [0u64; 8];
        for (slot, input) in all.iter_mut().zip(inputs) {
            *slot = u64::from(*input);
        }
        for n in all {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend((case.expected.len() as u64).to_le_bytes());
        for n in &case.expected {
            bytes.extend(u64::from(*n).to_le_bytes());
        }
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_rectangles_match_rust() {
    guest::compare("math", std::iter::once_with(cases));
}
