//! Compare the freestanding x86_64 object of `inaug/layout/soft.in` with the
//! arithmetic of numbers of 32 bits in the Rust.
//!
//! `inaug/layout/soft.in` gives the sum, the difference, the product, the quotient,
//! the larger and the smaller of two numbers, and the square root of one, from
//! their bits with whole numbers alone. The
//! harness calls each function on the same pairs as the Rust operators, over the
//! cases of `inauguration-soft.rs` in `inuit-core`, which calls the library on
//! this Mac. Every bit of every result must be the same. The Rust and the code
//! of the guest run here on two kinds of machine, which give different bits to a
//! NaN that an operation makes or carries, so those results are left out, as
//! are the larger and the smaller of two zeros of different signs. One pair in
//! fifty of those drawn from the seed is read. Without the compiler `in`,
//! without `clang` or without an x86_64 runtime the test prints one line and
//! passes.

/// The cases of the Mac test `inauguration-soft.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/soft32.rs"]
mod soft32;

#[path = "common/guest.rs"]
mod guest;

/// How many pairs drawn from the seed are written: one in fifty.
const EVERY: usize = 50;

/// The cases of kind 18 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(18u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    soft32::for_each(EVERY, |pair| {
        for (operation, expected) in soft32::answers(pair, false).into_iter().enumerate() {
            let Some(expected) = expected else { continue };
            bytes.extend((operation as u64).to_le_bytes());
            bytes.extend(u64::from(pair.left).to_le_bytes());
            bytes.extend(u64::from(pair.right).to_le_bytes());
            bytes.extend(u64::from(expected).to_le_bytes());
            count += 1;
        }
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

#[test]
fn guest_software_arithmetic_matches_rust() {
    guest::compare("soft", std::iter::once_with(cases));
}
