//! Compare the freestanding x86_64 object of `inaug/layout/decimal.in` with the
//! reader of a decimal in the Rust.
//!
//! `inaug/layout/decimal.in` reads a decimal and gives the 32 bits of the nearest
//! number of 32 bits, or -1 when the Rust refuses the text. The harness lends
//! it the text and 40 words of work and calls it on the same text as
//! `parse::<f32>()`, over the cases of `inauguration-decimal.rs` in
//! `inuit-core`, which calls the library on this Mac. Every word of work beyond
//! the 40 lent must stay as it was. One case in ten is read. Without the
//! compiler `in`, without `clang` or without an x86_64 runtime the test prints
//! one line and passes.

/// The cases of the Mac test `inauguration-decimal.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/decimals.rs"]
mod decimals;

#[path = "common/guest.rs"]
mod guest;

/// How many cases are written: one in ten.
const EVERY: usize = 10;

/// The cases of kind 16 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = decimals::for_each(EVERY, |text| {
        let expected = match text.parse::<f32>() {
            Ok(value) => value.to_bits() as i64,
            Err(_) => -1,
        };
        bytes.extend((text.len() as u64).to_le_bytes());
        // The text in a block whose size is a multiple of eight bytes.
        bytes.extend(text.as_bytes());
        let padding = (8 - text.len() % 8) % 8;
        bytes.resize(bytes.len() + padding, 0);
        bytes.extend(expected.to_le_bytes());
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_decimals_match_rust() {
    guest::compare("decimal", std::iter::once_with(cases));
}
