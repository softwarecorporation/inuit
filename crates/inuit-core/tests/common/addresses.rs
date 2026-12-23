//! The cases on which the addresses of the items of a list in Inauguration are
//! compared with the Rust, and what the Rust gives for each of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-address.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-address-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest.
//!
//! Each of the four functions is asked with one byte too little for its text,
//! with exactly enough room and with two bytes to spare, in arenas that start
//! empty and in arenas where bytes were handed out before the call. Every byte
//! of the arena afterwards is compared too.

use inuit_core::lower::{concat, decimal, item_address, name_without_one};
use inuit_core::scratch::Scratch;

/// What every arena starts with. A byte that still holds it was not written.
pub const FILL: u8 = 0xa5;

/// An arena this large holds every text of these cases, over the bytes handed
/// out before the call.
const PLENTY: usize = 256;

/// No case lends more bytes than this in all.
pub const MOST_ROOM: usize = 192;

/// One call of one of the four functions.
#[derive(Clone)]
pub enum Call {
    /// `decimal` writes a value.
    Decimal(usize),
    /// `concat` joins pieces of text.
    Concat(Vec<String>),
    /// `item_address` names the item at a position of a list.
    Item { list: String, position: usize },
    /// `unnamed` names a node by its index, outside a loop, or by the list, the
    /// position and whether the node is the only child of the body inside one.
    Unnamed { index: u32, turn: Option<(String, usize, bool)> },
}

/// One call in an arena, and what the Rust gives for it.
pub struct Case {
    /// The call.
    pub call: Call,
    /// The bytes handed out before the call.
    pub before: usize,
    /// The size of the arena.
    pub room: usize,
    /// 0 for a text, and 3 when the arena has not the room.
    pub status: u64,
    /// Where the text lies, as bytes after the first byte of the arena. It is 0
    /// when the arena has not the room.
    pub place: u64,
    /// The length of the text, or the size the arena needed.
    pub length: u64,
    /// The bytes handed out when the Rust has returned.
    pub used: usize,
    /// The bytes of the arena when the Rust has returned.
    pub arena: Vec<u8>,
}

impl Case {
    /// The call in one line, for a message.
    pub fn describe(&self) -> String {
        let call = match &self.call {
            Call::Decimal(value) => format!("decimal({value})"),
            Call::Concat(parts) => format!("concat({parts:?})"),
            Call::Item { list, position } => format!("item_address({list:?}, {position})"),
            Call::Unnamed { index, turn: None } => format!("unnamed({index}, in no loop)"),
            Call::Unnamed { index, turn: Some((list, position, alone)) } => {
                format!("unnamed({index}, in a loop over {list:?} at {position}, alone {alone})")
            }
        };
        format!("{call} in an arena of {} bytes after {}", self.room, self.before)
    }
}

/// The bytes of the arena, which is kept as words so that it is aligned.
fn bytes(words: &[u64]) -> &[u8] {
    // SAFETY: a word is bytes and every byte count is allowed here.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), words.len() * 8) }
}

/// What the Rust gives for one call in an arena of `room` bytes, after `before`
/// bytes were handed out.
fn answer(call: &Call, before: usize, room: usize) -> Case {
    let pattern = u64::from(FILL) * 0x0101_0101_0101_0101;
    let mut words = vec![pattern; (room + 7) / 8];
    let base = words.as_mut_ptr() as usize;
    // SAFETY: as in `bytes`.
    let buffer = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), room) };
    buffer.fill(FILL);
    let mut scratch = Scratch::new(buffer);
    // The bytes handed out before the call are one block.
    scratch.alloc(before, 1).expect("the block before the call fits");
    let text = match call {
        Call::Decimal(value) => decimal(&mut scratch, *value),
        Call::Concat(parts) => {
            let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
            concat(&mut scratch, &parts)
        }
        Call::Item { list, position } => item_address(&mut scratch, list, *position),
        Call::Unnamed { index, turn } => {
            name_without_one(&mut scratch, *index, turn.as_ref().map(|(list, at, alone)| (list.as_str(), *at, *alone)))
        }
    };
    let used = scratch.used();
    let (status, place, length) = match text {
        Ok(text) => (0, text.as_ptr() as usize - base, text.len()),
        Err(full) => (3, 0, full.needed),
    };
    Case {
        call: call.clone(),
        before,
        room,
        status,
        place: place as u64,
        length: length as u64,
        used,
        arena: bytes(&words)[..room].to_vec(),
    }
}

/// Calls `visit` with every case and says how many there were.
pub fn for_each(mut visit: impl FnMut(&Case)) -> usize {
    inuit_inaug::choose(inuit_inaug::Way::Rust);
    assert!(inuit_inaug::arena().is_none());
    let mut cases = 0;
    // Each call is read once with room to spare, which tells how much room its
    // text needs, and then with one byte too little, exactly enough and two
    // bytes to spare.
    let mut around = |call: &Call, before: usize| {
        let needed = answer(call, before, before + PLENTY).used - before;
        for extra in [needed.saturating_sub(1), needed, needed + 2] {
            let case = answer(call, before, before + extra);
            visit(&case);
            cases += 1;
        }
    };

    // Every number up to 20,000, in an arena that starts empty and in one where
    // five bytes were handed out first.
    for value in 0..=20_000usize {
        around(&Call::Decimal(value), 0);
        around(&Call::Decimal(value), 5);
    }

    // The edges of the words: around every power of ten, on both sides of the
    // top bit of 32 bits and of 64 bits, and around the largest word.
    let mut edges = vec![];
    for power in 0..19 {
        let ten = 10usize.pow(power);
        edges.extend([ten - 1, ten, ten + 1, ten * 10 - 1]);
    }
    for edge in [1 << 31, 1 << 32, 1 << 63, usize::MAX] {
        for step in 0..=4 {
            edges.push(edge.wrapping_sub(step));
            if edge != usize::MAX {
                edges.push(edge + step);
            }
        }
    }
    for last in 0..=5usize {
        edges.push(18446744073709551610 + last);
    }
    // Numbers from a fixed seed, over the whole range of the word.
    let mut seed = 0x517c_c1b7_2722_0a95u64;
    for _ in 0..20_000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        edges.push(seed as usize);
    }
    for value in edges {
        around(&Call::Decimal(value), 0);
        around(&Call::Decimal(value), 5);
    }

    // Every list of up to three pieces, from pieces that are empty, of one
    // byte, of two bytes, not ASCII and long.
    const PIECES: [&str; 8] = ["", "a", "bc", "é", "#", "[", "0123456789012345678901234567890123456789", " "];
    for length in 0..=3 {
        each(&PIECES, length, &mut |parts| {
            around(&Call::Concat(parts.iter().map(|part| (*part).to_owned()).collect()), 0);
            around(&Call::Concat(parts.iter().map(|part| (*part).to_owned()).collect()), 3);
        });
    }

    // Every name of a list of up to three pieces, with positions at the edges.
    let mut names: Vec<String> = vec![];
    const STEP: [&str; 8] = ["a", ".", "[", "]", "0", "9", "é", " "];
    for length in 0..=3 {
        each(&STEP, length, &mut |parts| names.push(parts.concat()));
    }
    for name in ["rows[0]", "a.b[1]", "x.1", "list[1234567890123456789]", "rows[0].1"] {
        names.push(name.to_owned());
    }
    for name in &names {
        for position in [0, 1, 9, 10, 11, 99, 100, 101, 12345, 1 << 63, usize::MAX] {
            around(&Call::Item { list: name.clone(), position }, 0);
        }
    }
    for name in &names[..40] {
        around(&Call::Item { list: name.clone(), position: 7 }, 2);
    }

    // A node in no loop, by every index at the edges of its 32 bits.
    for index in [0, 1, 9, 10, 99, 100, u32::MAX - 1, u32::MAX] {
        around(&Call::Unnamed { index, turn: None }, 0);
        around(&Call::Unnamed { index, turn: None }, 1);
    }

    // A node in a loop: the list, the position of its item, whether it is the
    // only child of the body, and its index in the body.
    for name in &names {
        if !name.contains('[') && name.len() > 8 {
            continue;
        }
        for position in [0, 1, 9, 100, usize::MAX] {
            for alone in [false, true] {
                for index in [0, 1, 10, u32::MAX] {
                    around(&Call::Unnamed { index, turn: Some((name.clone(), position, alone)) }, 0);
                }
            }
        }
    }
    inuit_inaug::choose(inuit_inaug::Way::Built);
    cases
}

/// Calls `give` with every list of `length` pieces, and with the empty list.
fn each<'a>(pieces: &[&'a str], length: usize, give: &mut dyn FnMut(&[&'a str])) {
    fn walk<'a>(pieces: &[&'a str], left: usize, list: &mut Vec<&'a str>, give: &mut dyn FnMut(&[&'a str])) {
        if left == 0 {
            give(list);
            return;
        }
        for piece in pieces {
            list.push(piece);
            walk(pieces, left - 1, list, give);
            list.truncate(list.len() - 1);
        }
    }
    let mut list = Vec::new();
    walk(pieces, length, &mut list, give);
}
