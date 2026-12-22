//! Compare the freestanding x86_64 object of `inaug/data/address.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! `inaug/data/address.in` imports nothing, so the harness sets the three words of
//! the arena up itself over a block of the size of the arena, with the bytes
//! handed out before the call marked as handed out. It then calls
//! `inuit-address-decimal`, `inuit-address-concat`, `inuit-address-item` or
//! `inuit-address-unnamed` with what the Rust had. The status, where the text
//! lies in the arena, its length or the size the arena needed, the bytes
//! handed out and every byte of the arena afterwards must be what the Rust
//! gave. The harness loads the object whole, so its fixed-distance calls stay
//! intact.
//!
//! The cases are those of `inauguration-address.rs` in `inuit-core`, which
//! calls the library on this Mac: every number up to 20,000 and the edges of
//! the word, every list of up to three pieces of text, every name of a list of
//! up to three pieces with positions at the edges, and names in and out of
//! loops, each with one byte too little room for its text, with exactly enough
//! and with two bytes to spare. Every case is written to the file the harness
//! reads. Without the compiler `in`, without `clang` or without an x86_64
//! runtime the test prints one line and passes.

/// The cases of the Mac test `inauguration-address.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/addresses.rs"]
mod addresses;

use addresses::Call;

#[path = "common/guest.rs"]
mod guest;

/// The cases of kind 10 for the harness: every call in its arena, with the
/// status, the place and length of the text or the size needed, the bytes
/// handed out and the bytes of the arena afterwards.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(10u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = addresses::for_each(|case| {
        assert!(
            case.room <= addresses::MOST_ROOM && case.arena.len() == case.room,
            "{}",
            case.describe()
        );
        // The two numbers a call takes, and whether an unnamed node is in a
        // loop and is the only child of the body.
        let (call, a, b, flags) = match &case.call {
            Call::Decimal(value) => (0, *value as u64, 0, 0),
            Call::Concat(_) => (1, 0, 0, 0),
            Call::Item { position, .. } => (2, *position as u64, 0, 0),
            Call::Unnamed { index, turn } => (
                3,
                u64::from(*index),
                turn.as_ref().map_or(0, |(_, at, _)| *at as u64),
                turn.as_ref()
                    .map_or(0, |(_, _, alone)| u64::from(*alone) * 2 + 1),
            ),
        };
        // The pieces of text a call takes: the list of `item` and of an unnamed
        // node in a loop, and the pieces of `concat`.
        let pieces: Vec<&str> = match &case.call {
            Call::Concat(parts) => parts.iter().map(String::as_str).collect(),
            Call::Item { list, .. } => vec![list.as_str()],
            Call::Unnamed {
                turn: Some((list, _, _)),
                ..
            } => vec![list.as_str()],
            _ => Vec::new(),
        };
        let header = [
            call,
            case.before as u64,
            case.room as u64,
            pieces.len() as u64,
            a,
            b,
            flags,
        ];
        for n in header {
            bytes.extend(n.to_le_bytes());
        }
        for piece in pieces {
            bytes.extend((piece.len() as u64).to_le_bytes());
            bytes.extend_from_slice(piece.as_bytes());
        }
        bytes.extend((case.status as i64).to_le_bytes());
        for n in [case.place, case.length, case.used as u64] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(&case.arena);
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_addresses_match_rust() {
    guest::compare("address", std::iter::once_with(cases));
}
