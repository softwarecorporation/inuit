//! Compare the freestanding x86_64 object of `inaug/data/json.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! `inaug/data/json.in` imports `inaug/data/scratch.in`, so the compiler writes the
//! functions of both files into one library. The harness sets up an arena with
//! `inuit-scratch-start` and `inuit-scratch-alloc`, takes in it the blocks the
//! Rust took before the string, and calls `inuit-json-string` with the same
//! document, at the same byte and over the same bytes of arena. What it
//! returns, where the string lies, the byte the result names, the bytes the
//! arena handed out and every byte of the arena afterwards must be what the
//! Rust gave. The harness loads the object whole, so its fixed-distance calls
//! stay intact.
//!
//! The cases are those of `inauguration-json.rs` in `inuit-core`, which calls
//! the library on this Mac. One case in sixteen is written to the file the
//! harness reads, which keeps the file small. Without the compiler `in`,
//! without `clang` or without an x86_64 runtime the test prints one line and
//! passes.

/// The cases of the Mac test `inauguration-json.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/json_string.rs"]
mod json_string;

use json_string::Place;

#[path = "common/guest.rs"]
mod guest;

/// The cases of kind 7 for the harness: one in sixteen of those the Mac test
/// reads, each with what the Rust gave for it.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(7u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut written = 0u32;
    let mut seen = 0usize;
    json_string::for_each(|case| {
        let number = seen;
        seen += 1;
        if number % 16 != 0 {
            return;
        }
        assert_eq!(case.arena.len(), case.room, "{}", case.describe());
        let (base, offset, length): (u64, u64, u64) = match case.kind {
            // A string lies in the document or in the arena.
            0 => {
                let (base, offset) = match case.place {
                    Some(Place::Source(offset)) => (1, offset),
                    Some(Place::Arena(offset)) => (2, offset),
                    None => unreachable!("a string lies somewhere: {}", case.describe()),
                };
                (base, offset as u64, case.text.len() as u64)
            }
            // A malformed document or string writes nothing into the output.
            1 | 2 => (3, 0, u64::MAX),
            // A full arena gives the size it needed.
            3 => (0, 0, case.needed as u64),
            kind => unreachable!("the Rust gave {kind}: {}", case.describe()),
        };
        let header = [
            case.at,
            case.source.len(),
            case.room,
            case.before.count,
            case.before.len,
            case.before.align,
            0, // reserved
            0, // reserved
        ];
        for n in header {
            bytes.extend((n as u32).to_le_bytes());
        }
        bytes.extend_from_slice(case.source);
        bytes.resize(bytes.len() + case.room, json_string::FILL);
        bytes.extend((case.kind as i64).to_le_bytes());
        for n in [base, offset, length, case.after as u64, case.used as u64] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(case.arena);
        written += 1;
    });
    bytes[12..16].copy_from_slice(&written.to_le_bytes());
    bytes
}

#[test]
fn guest_json_strings_match_rust() {
    guest::compare("json", std::iter::once_with(cases));
}
