//! Compare the freestanding x86_64 object of `inaug/input/mask.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! `inaug/input/mask.in` imports nothing, so the harness sets the three words of
//! the arena up itself over a block of the size of the arena, and lends four
//! words that hold the largest word. It then calls `inuit-mask-text` or
//! `inuit-mask-caret` with what the Rust had. The hidden text must lie in an
//! arena that holds the same bytes, with the status, the place, the length or
//! the size the arena needed and the bytes handed out; a caret, an anchor and
//! a range being composed must land on the same bytes among the bullets, and a
//! word that the Rust leaves alone must not be written. The harness loads the
//! object whole, so its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-mask.rs` in `inuit-core`, which calls
//! the library on this Mac: every text of up to four pieces from six, texts
//! that repeat one piece up to forty-five times and 10,000 texts from a fixed
//! seed, each asked in an arena around every block its bullets need, and a
//! caret, an anchor and a range placed at every byte of them. Every case is
//! written to the file the harness reads. Without the compiler `in`, without
//! `clang` or without an x86_64 runtime the test prints one line and passes.

/// The cases of the Mac test `inauguration-mask.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/hidden.rs"]
mod hidden;

use hidden::{Ask, UNWRITTEN};

#[path = "common/guest.rs"]
mod guest;

/// The cases of kind 11 for the harness: every text in its arena, and every
/// caret, with the status, the place and length of the text or the size needed,
/// the bytes handed out, the four words lent to the call and the bytes of the
/// arena afterwards.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(11u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = hidden::for_each(|case| {
        assert!(
            case.room <= hidden::MOST_ROOM && case.arena.len() == case.room,
            "{}",
            case.describe()
        );
        // A caret takes its position, its anchor and, when a range is being
        // composed, the two ends of it. A text takes none of them.
        let (which, caret, anchor, marked, start, end) = match &case.ask {
            Ask::Text(_) => (0, 0, 0, 0, 0, 0),
            Ask::Caret {
                caret,
                anchor,
                marked,
                ..
            } => (
                1,
                *caret as u64,
                *anchor as u64,
                u64::from(marked.is_some()),
                marked.map_or(0, |(start, _)| start as u64),
                marked.map_or(0, |(_, end)| end as u64),
            ),
        };
        let text = match &case.ask {
            Ask::Text(text) | Ask::Caret { text, .. } => text,
        };
        let header = [
            which,
            case.room as u64,
            text.len() as u64,
            caret,
            anchor,
            marked,
            start,
            end,
        ];
        for n in header {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend((case.status as i64).to_le_bytes());
        for n in [case.place, case.length, case.used as u64] {
            bytes.extend(n.to_le_bytes());
        }
        // A text writes only the two words of the address and the length.
        let words = match &case.ask {
            Ask::Text(_) => [UNWRITTEN; 4],
            Ask::Caret { .. } => case.words,
        };
        for n in words {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(&case.arena);
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_hidden_texts_match_rust() {
    guest::compare("mask", std::iter::once_with(cases));
}
