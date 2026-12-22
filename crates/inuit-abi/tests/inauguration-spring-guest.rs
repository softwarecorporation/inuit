//! Compare the freestanding x86_64 object of `inaug/spring.in` with the
//! arithmetic of the springs in the Rust, over the cases that the Mac test reads
//! too.
//!
//! `inaug/spring.in` computes with numbers of 64 bits, which the compiler
//! computes for the guest in software. The harness calls each of its five
//! functions with the same numbers as the Rust and demands that every result is
//! the same to the bit, a NaN being the same as any NaN. One case in forty of
//! those drawn from the seed is read, and every other case. Without the compiler
//! `in`, without `clang` or without an x86_64 runtime the test prints one line
//! and passes.

/// The cases of the Mac test `inauguration-spring.rs` in `inuit-anim`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-anim/tests/common/springs.rs"]
mod springs;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in forty.
const EVERY: usize = 40;

/// The cases of kind 25 for the harness: the function, seven numbers and what
/// the Rust gives.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(25u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    springs::for_each(EVERY, |ask| {
        let (function, mut words): (u64, Vec<u64>) = match ask {
            springs::Ask::Sqrt(bits) => (0, vec![bits]),
            springs::Ask::Decay(bits) => (1, vec![bits]),
            springs::Ask::SinCos(bits) => (2, vec![bits]),
            springs::Ask::Basis(four) => (3, four.to_vec()),
            springs::Ask::Value(seven) => (4, seven.to_vec()),
        };
        let expected = springs::answer(ask).0;
        bytes.extend(function.to_le_bytes());
        words.resize(7, 0);
        for word in words {
            bytes.extend(word.to_le_bytes());
        }
        for word in expected {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

#[test]
fn guest_springs_match_rust() {
    guest::compare("spring", std::iter::once_with(cases));
}
