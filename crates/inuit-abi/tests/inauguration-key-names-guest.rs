//! Compare the freestanding x86_64 object of `inaug/input/keys.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! The harness lends 24 bytes filled with 0xa5 and calls `inuit-key-place` or
//! `inuit-key-modifier` with the code and the room the Rust had. The length it
//! returns and every one of the 24 bytes afterwards must be what the Rust gave:
//! the name when the room holds it, and the fill byte everywhere else. The
//! harness loads the object whole, so its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-key-names.rs` in this crate, which
//! calls the library on this Mac: every code of two bytes, every room from
//! none to more than the longest name, codes around powers of two and 50,000
//! from a fixed seed. Every case is written to the file the harness reads.
//! Without the compiler `in`, without `clang` or without an x86_64 runtime the
//! test prints one line and passes.

/// The cases of the Mac test `inauguration-key-names.rs` in this crate. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "common/key_names.rs"]
mod key_names;

#[path = "common/guest.rs"]
mod guest;

/// The cases of kind 8 for the harness: every case, with the length the Rust
/// returned and what the caller lent must hold afterwards.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(8u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = key_names::for_each(|case| {
        let header = [u32::from(case.modifier), case.code, case.room as u32, 0];
        for n in header {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend((case.len() as i64).to_le_bytes());
        bytes.extend_from_slice(&case.written());
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_key_names_match_rust() {
    guest::compare("keys", std::iter::once_with(cases));
}
