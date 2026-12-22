//! Compare the freestanding x86_64 object of `inaug/data/binding.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! The harness lends two words that hold the largest word and calls
//! `inuit-binding-parse-step` with the text, then `inuit-binding-is-path` with
//! the same text. The kind of the step, the length of its name, its position
//! and whether the text is a plain path must be what the Rust gave, and a word
//! that the Rust leaves without a value must still hold what it held. The
//! harness loads the object whole, so its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-binding.rs` in `inuit-core`, which
//! calls the library on this Mac: every text of up to five pieces from ten and
//! of up to four pieces from eighteen, every character of ASCII in the places
//! that matter, every character of whitespace, every position around the
//! largest word, long names and paths, and 150,000 texts from a fixed seed.
//! Every case is written to the file the harness reads. Without the compiler
//! `in`, without `clang` or without an x86_64 runtime the test prints one
//! line and passes.

/// The cases of the Mac test `inauguration-binding.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/binding_steps.rs"]
mod binding_steps;

#[path = "common/guest.rs"]
mod guest;

/// The cases of kind 9 for the harness: every text, with the kind of its step,
/// the length of its name, its position and whether it is a plain path.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(9u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = binding_steps::for_each(|case| {
        // The record holds the length of the text in a `u32`.
        let Ok(len) = u32::try_from(case.text.len()) else {
            panic!("the text is too long for the record: {}", case.describe());
        };
        for n in [len, 0, 0, 0] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(case.text.as_bytes());
        bytes.extend((case.kind as i64).to_le_bytes());
        for n in [case.name, case.position, case.path] {
            bytes.extend(n.to_le_bytes());
        }
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_binding_steps_match_rust() {
    guest::compare("binding", std::iter::once_with(cases));
}
