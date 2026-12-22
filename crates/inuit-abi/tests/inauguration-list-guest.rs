//! Compare the freestanding x86_64 object of `inaug/data/list.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! `inaug/data/list.in` imports nothing, so the harness sets the three words of
//! the arena up itself over a block of the size of the arena, and lends the
//! five words of a list. It then replays the steps of every list in the order
//! they come: `inuit-list-open` opens a list in an arena of which some bytes
//! may have been handed out already, and `inuit-list-push` appends an item to
//! the open list. After every step the status, the size the arena needed, the
//! five words of the list, the bytes handed out and every byte of the arena
//! must be what the Rust gave. The harness loads the object whole, so its
//! fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-list.rs` in `inuit-core`, which calls
//! the library on this Mac: items of twelve kinds, lists opened with room for
//! no item to eight, up to seventeen items pushed, arenas with one byte too
//! little for each block the list takes, with exactly enough and with room to
//! spare, bytes handed out before the list is opened, and the largest
//! capacities a word can hold. Every step is written to the file the harness
//! reads. Without the compiler `in`, without `clang` or without an x86_64
//! runtime the test prints one line and passes.

/// The cases of the Mac test `inauguration-list.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/lists.rs"]
mod lists;

use lists::Step;

#[path = "common/guest.rs"]
mod guest;

/// The cases of kind 12 for the harness: every step of every list in the order
/// to replay them, with what the Rust gave after it.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(12u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = lists::for_each(|case| {
        let plan = case.plan;
        let (opens, count, value): (u64, u64, &[u8]) = match &case.step {
            Step::Open { count } => (1, *count as u64, &[]),
            Step::Push { value } => (0, 0, value.as_slice()),
        };
        assert!(
            plan.room <= lists::MOST_ROOM
                && case.arena.len() == plan.room
                && (opens == 1 || value.len() == plan.kind.size),
            "{}",
            case.describe()
        );
        let header = [
            plan.kind.size as u64,
            plan.kind.align as u64,
            plan.before as u64,
            plan.room as u64,
            opens,
            count,
            case.status,
            case.needed,
            case.used as u64,
            value.len() as u64,
        ];
        for n in header {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(value);
        for n in case.words {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(&case.arena);
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_lists_match_rust() {
    guest::compare("list", std::iter::once_with(cases));
}
