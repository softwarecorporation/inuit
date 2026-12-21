//! The cases on which the hidden text of a field in Inauguration is compared
//! with the Rust, and what the Rust gives for each of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-mask.rs` in this crate, which calls the library on this Mac, and
//! `inauguration-mask-guest.rs` in `inuit-abi`, which runs the code the compiler
//! writes for the guest.
//!
//! The texts are every text of up to four pieces from six, with characters of
//! one, two, three and four bytes, a space and a mark that follows a letter;
//! texts that repeat one piece up to forty-five times, so that the list of
//! bullets grows through every size of block; and 20,000 texts from a fixed
//! seed, 10,000 of them. The hidden text of each is asked for in an arena with no room, with
//! one byte too little for each block it needs, with exactly enough for each and
//! with two bytes to spare. A caret, an anchor and a range being composed are
//! placed in every text at every byte, inside characters and beyond the text.

use inuit_core::lower::{caret_in_hidden, hidden_text};
use inuit_core::scratch::Scratch;
use inuit_core::tree::{Caret, Selection};

/// What every arena starts with. A byte that still holds it was not written.
pub const FILL: u8 = 0xa5;

/// What a word lent to the placing of a caret holds when nothing was written to
/// it.
pub const UNWRITTEN: u64 = u64::MAX;

/// An arena this large holds the hidden text of every text of these cases.
const PLENTY: usize = 2048;

/// No case lends more bytes than this in all.
pub const MOST_ROOM: usize = PLENTY;

/// One call of one of the two functions.
#[derive(Clone)]
pub enum Ask {
    /// The hidden text of a text.
    Text(String),
    /// A caret, an anchor and, for an input method that is composing, a range,
    /// placed among the bullets of a text.
    Caret { text: String, caret: usize, anchor: usize, marked: Option<(usize, usize)> },
}

/// One call, and what the Rust gives for it.
pub struct Case {
    /// The call.
    pub ask: Ask,
    /// The size of the arena. A caret needs none.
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
    /// What the four words lent to the placing of a caret must hold afterwards.
    /// They are `UNWRITTEN` for a text.
    pub words: [u64; 4],
}

impl Case {
    /// The call in one line, for a message.
    pub fn describe(&self) -> String {
        match &self.ask {
            Ask::Text(text) => format!("the hidden text of {text:?} in an arena of {} bytes", self.room),
            Ask::Caret { text, caret, anchor, marked } => {
                format!("a caret {caret}, an anchor {anchor} and a range {marked:?} in {text:?}")
            }
        }
    }
}

/// What the Rust gives for the hidden text of a text in an arena of `room`
/// bytes.
fn text_answer(text: &str, room: usize) -> Case {
    let pattern = u64::from(FILL) * 0x0101_0101_0101_0101;
    let mut words = vec![pattern; room.div_ceil(8)];
    let base = words.as_mut_ptr() as usize;
    // SAFETY: a word is bytes and every byte count is allowed here.
    let buffer = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), room) };
    buffer.fill(FILL);
    let mut scratch = Scratch::new(buffer);
    let hidden = hidden_text(text, &mut scratch);
    let used = scratch.used();
    let (status, place, length) = match hidden {
        Ok(hidden) => (0, hidden.as_ptr() as usize - base, hidden.len()),
        Err(full) => (3, 0, full.needed),
    };
    // SAFETY: as above.
    let arena = unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), room) }.to_vec();
    Case {
        ask: Ask::Text(text.to_owned()),
        room,
        status,
        place: place as u64,
        length: length as u64,
        used,
        arena,
        words: [UNWRITTEN; 4],
    }
}

/// What the Rust gives for a caret placed among the bullets of a text.
fn caret_answer(text: &str, caret: usize, anchor: usize, marked: Option<(usize, usize)>) -> Case {
    let placed = caret_in_hidden(Caret { selection: Selection { caret, anchor }, marked }, text);
    let (start, end) = placed.marked.map_or((UNWRITTEN, UNWRITTEN), |(start, end)| (start as u64, end as u64));
    Case {
        ask: Ask::Caret { text: text.to_owned(), caret, anchor, marked },
        room: 0,
        status: 0,
        place: 0,
        length: 0,
        used: 0,
        arena: Vec::new(),
        words: [placed.selection.caret as u64, placed.selection.anchor as u64, start, end],
    }
}

/// The texts that are every text of up to four pieces from six, with characters
/// of one, two, three and four bytes, a space and a mark that follows a letter,
/// and one piece repeated up to forty-five times, so that the list of bullets
/// grows through every size of block.
fn texts(mut give: impl FnMut(&str)) {
    // Every text of up to four pieces from six.
    const PIECES: [&str; 6] = ["a", "é", "文", "😀", " ", "e\u{301}"];
    fn walk<'a>(pieces: &[&'a str], left: usize, text: &mut String, give: &mut dyn FnMut(&str)) {
        if left == 0 {
            give(text);
            return;
        }
        for piece in pieces {
            text.push_str(piece);
            walk(pieces, left - 1, text, give);
            text.truncate(text.len() - piece.len());
        }
    }
    let mut text = String::new();
    for length in 0..=4 {
        walk(&PIECES, length, &mut text, &mut |text| give(text));
    }

    // One piece, repeated so that the list of bullets grows through every size
    // of block.
    for piece in ["a", "é", "😀", "ab😀", "a文😀"] {
        for count in 0..=45 {
            give(&piece.repeat(count));
        }
    }

}

/// 10,000 texts from a fixed seed, of up to thirteen pieces.
fn random_texts(mut give: impl FnMut(&str)) {
    const MIXED: [&str; 14] = [
        "a", "b", "é", "文", "😀", " ", "e\u{301}", "\n", "?", "ß", "中", "𝄞", "\u{7f}", "0",
    ];
    let mut seed = 0x517c_c1b7_2722_0a95u64;
    let mut next = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 32) as usize % limit
    };
    for _ in 0..10_000 {
        let mut text = String::new();
        for _ in 0..=next(12) {
            text.push_str(MIXED[next(MIXED.len())]);
        }
        give(&text);
    }
}

/// Calls `visit` with every case and says how many there were.
pub fn for_each(mut visit: impl FnMut(&Case)) -> usize {
    let mut cases = 0;

    // The hidden text of every text, in an arena with no room, with one byte
    // too little for each block the bullets need, with exactly enough for each
    // block, with exactly enough in all and with two bytes to spare.
    let mut hide = |text: &str| {
        let taken = text_answer(text, PLENTY).used;
        let mut extras = vec![0, taken, taken + 2];
        let mut size = 4;
        let mut sum = 0;
        while sum + size <= taken {
            sum += size;
            extras.push(sum - 1);
            extras.push(sum);
            size *= 2;
        }
        extras.sort_unstable();
        extras.dedup();
        for extra in extras {
            visit(&text_answer(text, extra));
            cases += 1;
        }
    };
    texts(|text| hide(text));
    random_texts(|text| hide(text));

    // A caret, an anchor and a range being composed, placed in every text of
    // up to four pieces and in every repeated one of up to twelve pieces, at
    // every byte, inside characters and beyond the text.
    let mut place = |text: &str| {
        let len = text.len();
        // Every position of the text, two beyond it, and in each: an anchor
        // at the start, inside the text, beyond it and at the caret itself,
        // with nothing being composed, with the whole text being composed and
        // with a range that starts inside a character.
        for caret in 0..=len + 2 {
            for anchor in [0, len / 2, len + 1, usize::MAX] {
                let anchor = if anchor == usize::MAX { caret } else { anchor };
                for marked in [None, Some((0, len)), Some((len / 2 + 1, 3))] {
                    visit(&caret_answer(text, caret, anchor, marked));
                    cases += 1;
                }
            }
        }
        // The largest positions a word can hold, around its top bit and at its
        // end, as a caret, as an anchor and as either end of a composed range.
        for far in [1 << 63, (1 << 63) + 1, usize::MAX] {
            for (caret, anchor, marked) in [
                (far, 0, None),
                (0, far, None),
                (far, far, None),
                (0, 0, Some((far, 1))),
                (0, 0, Some((2, far))),
                (1, 0, Some((0, far))),
            ] {
                visit(&caret_answer(text, caret, anchor, marked));
                cases += 1;
            }
        }
    };
    texts(|text| {
        if text.len() <= 24 {
            place(text);
        }
    });
    // In the texts from the seed the caret stands in the middle and at the
    // largest position, with nothing selected, and the whole text is composed.
    random_texts(|text| {
        for caret in [text.len() / 2, usize::MAX] {
            for marked in [None, Some((0, text.len()))] {
                visit(&caret_answer(text, caret, 0, marked));
                cases += 1;
            }
        }
    });
    cases
}
