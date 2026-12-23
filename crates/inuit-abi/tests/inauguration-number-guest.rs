//! Compare the freestanding x86_64 object of `inaug/data/number.in` with the
//! arithmetic that reads a number of JSON in the Rust, over the cases that the
//! Mac test reads too.
//!
//! `inaug/data/number.in` computes with numbers of 64 bits; the compiler computes
//! them for the guest in software. The harness calls `inuit-number-make` with
//! the same mantissa, scale and sign as the Rust and demands that whether the
//! number can be kept and every bit of it are the same. The mantissa is made a
//! number of 64 bits by `inuit-number-of-word` on the way, so that conversion
//! is compared here too. One case in forty of those drawn from the seed is
//! read, and every other case. Without the compiler `in`, without `clang` or
//! without an x86_64 runtime the test prints one line and passes.

/// The cases of the Mac test `inauguration-number.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/numbers.rs"]
mod numbers;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in forty.
const EVERY: usize = 40;

/// The cases of kind 23 for the harness: every call, with what the Rust gives.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(23u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    numbers::for_each(EVERY, |case| {
        let (kept, bits) = numbers::answer(case);
        bytes.extend(case.mantissa.to_le_bytes());
        bytes.extend(i64::from(case.scale).to_le_bytes());
        bytes.extend(u64::from(case.negative).to_le_bytes());
        bytes.extend(u64::from(kept).to_le_bytes());
        bytes.extend(bits.to_le_bytes());
        count += 1;
    });
    for (mantissa, scale, negative, bits) in numbers::UNDERFLOW {
        for word in [mantissa, scale as u64, u64::from(negative), 1, bits] {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

#[test]
fn guest_numbers_of_json_match_rust() {
    guest::compare("number", std::iter::once_with(cases));
}
