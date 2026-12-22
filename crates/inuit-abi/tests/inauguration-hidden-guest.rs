//! Compare the freestanding x86_64 object of `inaug/scene/hidden.in` with the
//! removal of the draws that a later solid rectangle hides in the Rust.
//!
//! `inaug/scene/hidden.in` takes a list of records and the starts of its runs, both
//! lent by the caller, and gives how many records are left. The harness lends
//! it a copy of the records and of the starts of each case, calls it on the
//! same words as the Rust and demands that the count it gives, every word of
//! every record and every start after the call are the same. The records that
//! are left are the first ones, and those beyond them keep the mark of a
//! hidden draw, so every record is compared.
//!
//! The cases are those of `inauguration-hidden.rs` in `inuit-scene`, which
//! calls the library on this Mac: lists shaped like a screen, where a later
//! record often hides an earlier one, and lists with numbers from anywhere.
//! One case in four of those drawn from the seed is read. Without the compiler
//! `in`, without `clang` or without an x86_64 runtime the test prints one line
//! and passes.
//!
//! The file needs a compiler that has the type `f32`, which the release
//! `0.9.322` of Inauguration has not. When the compiler the test finds cannot read a number
//! of that type, the test prints one line and passes. Any other failure of the
//! compile fails the test.
//!
//! The object uses the vector registers, which Space's guest has none of. So
//! this shows what the compiler writes, and not something a guest can run today.

/// The cases of the Mac test `inauguration-hidden.rs` in `inuit-scene`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-scene/tests/common/hidden.rs"]
mod hidden;

use inuit_scene::DrawRecord;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in four.
const EVERY: usize = 4;

/// The sixteen words of 32 bits of a record.
fn words(record: &DrawRecord) -> [u32; 16] {
    // SAFETY: every field of a record is a number of 32 bits and nothing else.
    unsafe { *(record as *const DrawRecord).cast::<[u32; 16]>() }
}

/// Writes the sixteen words of each record.
fn put_records(bytes: &mut Vec<u8>, records: &[DrawRecord]) {
    for record in records {
        for word in words(record) {
            bytes.extend(word.to_le_bytes());
        }
    }
}

/// The cases of kind 15 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(15u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = hidden::for_each(EVERY, |case| {
        let expected = hidden::answer(case);
        bytes.extend((case.records.len() as u64).to_le_bytes());
        bytes.extend((case.starts.len() as u64).to_le_bytes());
        put_records(&mut bytes, &case.records);
        for start in &case.starts {
            bytes.extend((*start as u64).to_le_bytes());
        }
        bytes.extend((expected.count as u64).to_le_bytes());
        put_records(&mut bytes, &expected.records);
        for start in &expected.starts {
            bytes.extend((*start as u64).to_le_bytes());
        }
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_hidden_draws_match_rust() {
    guest::compare("hidden", std::iter::once_with(cases));
}
