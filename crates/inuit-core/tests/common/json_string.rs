//! The cases on which the reading of a string of JSON in Inauguration is
//! compared with the Rust, and the answer of the Rust for each of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-json.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-json-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest.
//!
//! The Rust reads a string inside `json::parse`, which keeps its reader to
//! itself. So every document brings that reader to one string and ends there:
//! the string on its own, inside one or two arrays, or as the one key of an
//! object. When `parse` returns, the arena holds what the reading of that
//! string left, and its error is the error of that string.
//!
//! Each string is read with every size of arena that matters: one byte too
//! small for each block its bytes need, exactly enough for each, and more.

use inuit_core::json::{self, Field, Json, JsonError};
use inuit_core::scratch::Scratch;
use std::collections::HashSet;
use std::mem::{align_of, size_of};

/// What every arena starts with. A byte that still holds it was not written.
pub const FILL: u8 = 0xa5;

/// An arena this large holds every string of these cases, over the blocks taken
/// before the string.
const PLENTY: usize = 4096;

/// The blocks the Rust reader took in the arena before it read the string.
#[derive(Clone, Copy)]
pub struct Before {
    /// How many blocks.
    pub count: usize,
    /// The size of each.
    pub len: usize,
    /// The alignment of each.
    pub align: usize,
}

/// Where a string the Rust read lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// In the source, this many bytes after its first byte.
    Source(usize),
    /// In the arena, this many bytes after its first byte.
    Arena(usize),
}

/// One call. The Rust has read the string that starts at `at` of `source`, in
/// an arena of `room` bytes, after taking the blocks of `before`.
pub struct Case<'a> {
    /// The document.
    pub source: &'a [u8],
    /// The byte of the document where the string starts.
    pub at: usize,
    /// What the arena held before the string was read.
    pub before: Before,
    /// The size of the arena.
    pub room: usize,
    /// What the Rust gives: 0 for a string, 1 for `Syntax`, 2 for `BadString`
    /// and 3 for `Full`.
    pub kind: usize,
    /// The byte the error names. For a string, and for a full arena, the
    /// position after the closing quote.
    pub after: usize,
    /// The bytes of the string, for kind 0.
    pub text: &'a [u8],
    /// Where the string lies, for kind 0.
    pub place: Option<Place>,
    /// The size the arena needed, for kind 3.
    pub needed: usize,
    /// The bytes of the arena when the Rust has returned.
    pub arena: &'a [u8],
    /// The bytes the arena had handed out then.
    pub used: usize,
}

impl Case<'_> {
    /// The case in one line, for a message.
    pub fn describe(&self) -> String {
        format!("{:?} at {} in an arena of {}", self.source, self.at, self.room)
    }
}

/// Where a string lies in its document.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    /// The document is the string.
    Alone,
    /// The string is the one item of an array nested this deep.
    Array(usize),
    /// The string is the one key of an object whose value is `0`.
    Key,
}

const FORMS: [Form; 4] = [Form::Alone, Form::Array(1), Form::Array(2), Form::Key];

impl Form {
    /// The bytes before the string, those after it, where it starts and what
    /// the reader took in the arena before it reached the string.
    fn parts(self) -> (&'static [u8], &'static [u8], usize, Before) {
        match self {
            Self::Alone => (&[], &[], 0, Before { count: 0, len: 0, align: 1 }),
            Self::Array(depth) => (
                &b"[[["[..depth],
                &b"]]]"[..depth],
                depth,
                Before { count: depth, len: 4 * size_of::<Json<'static>>(), align: align_of::<Json<'static>>() },
            ),
            Self::Key => (
                b"{",
                b":0}",
                1,
                Before { count: 1, len: 4 * size_of::<Field<'static>>(), align: align_of::<Field<'static>>() },
            ),
        }
    }
}

impl Before {
    /// The bytes the blocks take.
    fn total(self) -> usize {
        self.count * self.len
    }
}

/// Where the reader of the Rust stops scanning a string that opens at `at`: the
/// position after its closing quote, or `None` when no byte closes it or a
/// control byte is inside.
fn closed(source: &[u8], at: usize) -> Option<usize> {
    let mut pos = at + 1;
    loop {
        match source.get(pos) {
            Some(b'"') => return Some(pos + 1),
            // A backslash takes the byte after it.
            Some(b'\\') if source.get(pos + 1).is_some() => pos += 2,
            Some(0..=0x1f) | None => return None,
            Some(_) => pos += 1,
        }
    }
}

/// Calls `visit` with every case and says how many there were.
pub fn for_each(mut visit: impl FnMut(&Case<'_>)) -> usize {
    // json::parse otherwise calls the same linked reader as the host test.
    inuit_inaug::choose(inuit_inaug::Way::Rust);
    assert!(inuit_inaug::json().is_none());
    // The arena of the Rust holds the largest block taken before a string,
    // and then room for any string.
    let most = FORMS.iter().map(|form| form.parts().3.total()).max().unwrap_or(0);
    let mut reader = Gen {
        source: Vec::new(),
        words: vec![u64::from(FILL) * 0x0101_0101_0101_0101; (PLENTY + most) / 8],
        text: Vec::new(),
        cases: 0,
        visit: &mut visit,
    };
    // Every size of arena around each block the string takes, then some more.
    let all = |used: usize| {
        let mut extras = vec![0];
        let mut size = 4;
        let mut taken = 0;
        while taken + size <= used {
            taken += size;
            extras.push(taken - 1);
            extras.push(taken);
            size *= 2;
        }
        if used > 0 {
            extras.push(used);
            extras.push(used + 3);
        }
        extras.sort_unstable();
        extras.dedup();
        extras
    };
    // No block, one byte too few for the first and exactly enough for it.
    let few = |used: usize| if used == 0 { vec![0] } else { vec![0, 3, 4] };
    let two = [Form::Alone, Form::Array(1)];

    // Every byte on its own, as a document and inside a string.
    reader.run(&FORMS, all, |give| {
        for byte in 0..=255u8 {
            give(vec![byte]);
            give(vec![b'"', byte, b'"']);
            give(vec![b'"', byte]);
        }
    });

    // Every byte after a backslash, and every escape the Rust knows, at the
    // start of a string and after other bytes.
    reader.run(&FORMS, all, |give| {
        for byte in 0..=255u8 {
            give(vec![b'"', b'\\', byte, b'"']);
            give(vec![b'"', b'\\', byte]);
        }
        for escape in [b'"', b'\\', b'/', b'b', b'f', b'n', b'r', b't', b'x'] {
            give(vec![b'"', b'a', b'\\', escape, b'z', b'"']);
            give(vec![b'"', b'\\', escape, b'\\', escape, b'"']);
        }
    });

    // Two bytes of UTF-8 or of nothing: every lead that matters and every
    // second byte.
    reader.run(&two, all, |give| {
        for lead in [0x7f, 0x80, 0xbf, 0xc0, 0xc1, 0xc2, 0xdf, 0xe0, 0xed, 0xef, 0xf0, 0xf4, 0xf5, 0xff] {
            for byte in 0..=255u8 {
                give(vec![b'"', lead, byte, b'"']);
            }
        }
    });

    // The edges of UTF-8: three and four bytes, well formed and not, alone and
    // with an escape on either side.
    reader.run(&FORMS, all, |give| {
        let edges: [&[u8]; 26] = [
            b"\xe0\x80\x80", b"\xe0\x9f\xbf", b"\xe0\xa0\x80", b"\xed\x9f\xbf", b"\xed\xa0\x80", b"\xef\xbf\xbd",
            b"\xf0\x80\x80\x80", b"\xf0\x8f\xbf\xbf", b"\xf0\x90\x80\x80", b"\xf4\x8f\xbf\xbf", b"\xf4\x90\x80\x80",
            b"\xf5\x80\x80\x80", b"\xc0\x80", b"\xc1\xbf", b"\xc2\x80", b"\xdf\xbf", b"z\xe2\x82\xacz", b"\xf0\x9f\x98\x80",
            b"\xe6\x96\x87\xc3\xa9", b"\xe6\x96", b"\xe6\x96z", b"\xf0\x9f\x98", b"\xc3", b"\xc3z", b"\x80\x80", b"\xbf",
        ];
        for edge in edges {
            give([b"\"", edge, b"\""].concat());
            give([b"\"", edge].concat());
            give([b"\"", edge, b"\\n", b"\""].concat());
            give([b"\"\\n", edge, b"\\u0041", b"\""].concat());
        }
    });

    // Every character that \u can name at its edges, every digit that is not
    // hexadecimal in every place, and escapes cut short.
    reader.run(&FORMS, all, |give| {
        let points = [
            0x0000, 0x0001, 0x001f, 0x0020, 0x0022, 0x005c, 0x007e, 0x007f, 0x0080, 0x0081, 0x07ff, 0x0800, 0xd7ff,
            0xd800, 0xd801, 0xdbff, 0xdc00, 0xdc01, 0xdfff, 0xe000, 0xfffd, 0xffff,
        ];
        for point in points {
            give(format!("\"\\u{point:04x}\"").into_bytes());
            give(format!("\"\\u{point:04X}\"").into_bytes());
            give(format!("\"\\u{point:04x}\\u{point:04x}\"").into_bytes());
        }
        for place in 0..4 {
            for digit in [b'0', b'9', b':', b'a', b'f', b'g', b'A', b'F', b'G', b'@', b'`', b'/', b'\\', b'"', b' ', 0x01, 0x7f, 0x80, 0xff] {
                let mut body = b"\"\\u0000\\n\"".to_vec();
                body[3 + place] = digit;
                give(body);
            }
        }
        let cuts: [&[u8]; 6] = [b"\"\\u", b"\"\\u0", b"\"\\u00", b"\"\\u000", b"\"a\\u0000", b"\"a\\n\\u004"];
        let ends: [&[u8]; 4] = [b"\"", b"", b"x\"", b"\\\""];
        for cut in cuts {
            for end in ends {
                give([cut, end].concat());
            }
        }

        // A high surrogate, a low one and the bytes after them.
        let halves = [0xd800, 0xd801, 0xd9ff, 0xda00, 0xdbff, 0xd7ff, 0xdc00, 0xdfff, 0xe000];
        let afters = [
            "", "\\uDC00", "\\uDC01", "\\uDFFF", "\\uDBFF", "\\uE000", "\\u0000", "\\uD800", "\\u00", "\\uZZZZ", "\\x", "\\n", "/",
            "a", "\\", "\\uDC", "\\uDC0g", "\\uDC00\\uDC00",
        ];
        for high in halves {
            for low in halves {
                give(format!("\"\\u{high:04x}\\u{low:04x}\"").into_bytes());
            }
            for after in afters {
                give(format!("\"\\u{high:04x}{after}\"").into_bytes());
                give(format!("\"x\\u{high:04x}{after}\\u0041\"").into_bytes());
            }
        }
    });

    // Every character that \u names, alone and before a low surrogate.
    reader.run(&two, few, |give| {
        for point in 0..=0xffffu32 {
            give(format!("\"\\u{point:04x}\"").into_bytes());
            give(format!("\"\\u{point:04x}\\uDC00\"").into_bytes());
        }
    });

    // Every text of up to four of these bytes inside a string.
    reader.run(&two, all, |give| {
        for length in 0..=4usize {
            each_text(&[b"a", b"\"", b"\\", b"u", b"0", b"d", b"\x01", b"\x80"], length, &mut |text| {
                give([b"\"", text, b"\""].concat());
                give([b"\"", text].concat());
            });
        }
        for length in 0..=3usize {
            each_text(&[b"a", b"\"", b"\\", b"u", b"0", b"d", b"8", b"c", b"D", b"n", b"b", b"x", b" ", b"\xc3"], length, &mut |text| {
                give([b"\"", text, b"\""].concat());
                give([b"\"", text].concat());
            });
        }
    });

    // Strings of every length around each size of block, made of one escape, of
    // one character, and of both.
    reader.run(&FORMS, all, |give| {
        for count in 0..=70 {
            for piece in ["\\n", "a", "b\\tc", "\\u00e9", "\\u007f", "é", "\\ud83d\\ude00"] {
                give(format!("\"{}\"", piece.repeat(count)).into_bytes());
            }
        }
    });

    // Strings from a fixed seed, with every kind of byte and escape.
    reader.run(&FORMS, all, |give| {
        let pieces: [&[u8]; 41] = [
            b"a", b" ", b"/", b"~", b"\x7f", b"\xc3\xa9", b"\xe6\x96\x87", b"\xf0\x9f\x98\x80", b"\x80", b"\xbf", b"\xc3", b"\xe6\x96",
            b"\xf0\x9f\x98", b"\xff", b"\x01", b"\x1f", b"\"", b"\\\"", b"\\\\", b"\\/", b"\\b", b"\\f", b"\\n", b"\\r", b"\\t", b"\\x",
            b"\\u0041", b"\\u00e9", b"\\u07ff", b"\\ud83d\\ude00", b"\\ud83d", b"\\udc00", b"\\ud83dx", b"\\ud800\\ud800", b"\\u00",
            b"\\u000", b"\\uZZZZ", b"\\u00e", b"\\", b"\\uFFFF", b"\\uE000",
        ];
        let mut seed = 0x517c_c1b7_2722_0a95u64;
        let mut next = move |limit: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as usize % limit
        };
        for _ in 0..60_000 {
            let mut text = Vec::new();
            for _ in 0..=next(24) {
                text.extend_from_slice(pieces[next(pieces.len())]);
            }
            let close = next(4) != 0;
            give([&b"\""[..], &text[..], if close { &b"\""[..] } else { &b""[..] }].concat());
        }
    });

    // Put each byte in each lane after a plain prefix, with and without
    // enough trailing bytes for another complete word.
    reader.run(&[Form::Alone], few, |give| {
        for byte in 0..=255u8 {
            for lane in 0..4 {
                let mut text = vec![b'a'; 1 + 32 + lane];
                text[0] = b'"';
                text.push(byte);
                give(text.clone());
                text.extend_from_slice(b"nabc\"");
                give(text);
            }
        }
    });

    // The escape forces a copy. Distinct words fill the 32-byte block
    // (60 bytes including earlier blocks). Keep a full guest sampling
    // interval at or beyond that point, including failed and successful growth.
    for tail in ["", "W", "WX", "WXY", "WXYZ"] {
        let body = format!("\"abc\\n456789abcdef0123456789ABCDEF{tail}\"");
        for room in [60, 63, 123, 124] {
            reader.one(body.as_bytes(), Form::Alone, room);
        }
    }

    inuit_inaug::choose(inuit_inaug::Way::Built);
    reader.cases
}

/// Calls `give` with every text of `length` pieces, and with the empty text.
fn each_text(pieces: &[&[u8]], length: usize, give: &mut dyn FnMut(&[u8])) {
    let mut text = Vec::new();
    fn walk(pieces: &[&[u8]], left: usize, text: &mut Vec<u8>, give: &mut dyn FnMut(&[u8])) {
        if left == 0 {
            give(text);
            return;
        }
        for piece in pieces {
            text.extend_from_slice(piece);
            walk(pieces, left - 1, text, give);
            text.truncate(text.len() - piece.len());
        }
    }
    walk(pieces, length, &mut text, give);
}

/// Reads the cases and keeps what a call needs again.
struct Gen<'v> {
    source: Vec<u8>,
    /// The arena of the Rust, as words so that it is aligned as one.
    words: Vec<u64>,
    text: Vec<u8>,
    cases: usize,
    visit: &'v mut dyn FnMut(&Case<'_>),
}

impl<'v> Gen<'v> {
    /// Reads every body that `bodies` gives in each of `forms`, with the
    /// sizes of arena that `extras` chooses. A body that repeats an earlier
    /// one is read once.
    fn run(
        &mut self,
        forms: &[Form],
        extras: fn(usize) -> Vec<usize>,
        bodies: impl FnOnce(&mut dyn FnMut(Vec<u8>)),
    ) {
        let mut seen = HashSet::new();
        bodies(&mut |body| {
            // What follows the closing quote of a string is not part of it.
            let body = match (body.first(), closed(&body, 0)) {
                (Some(b'"'), Some(stop)) => body[..stop].to_vec(),
                _ => body,
            };
            if seen.insert(body.clone()) {
                for &form in forms {
                    // Inside an array or an object the reader steps over
                    // spaces before it looks for the string.
                    let spaced = body.first().is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
                    if spaced && form != Form::Alone {
                        continue;
                    }
                    // A document that does not open a string is read by
                    // another part of the reader, at other positions, unless
                    // the string is the key of an object.
                    if body.first() != Some(&b'"') && form != Form::Key {
                        continue;
                    }
                    let used = self.used(&body, form);
                    for extra in extras(used) {
                        self.one(&body, form, extra);
                    }
                }
            }
        });
    }

    /// The bytes the reading of the string takes in an arena with room.
    fn used(&mut self, body: &[u8], form: Form) -> usize {
        let before = form.parts().3.total();
        match self.read(body, form, PLENTY) {
            Some(Answer { used, .. }) => used - before,
            None => 0,
        }
    }

    /// Reads one string in `form` with `extra` bytes of arena over the blocks
    /// taken before it, and gives the case to the visitor.
    fn one(&mut self, body: &[u8], form: Form, extra: usize) {
        let before = form.parts().3;
        if let Some(answer) = self.read(body, form, extra) {
            let at = form.parts().2;
            let room = before.total() + extra;
            let Self { source, text, words, .. } = self;
            let arena = &bytes(words)[..room];
            (self.visit)(&Case {
                source,
                at,
                before,
                room,
                kind: answer.kind,
                after: answer.after,
                text,
                place: answer.place,
                needed: answer.needed,
                arena,
                used: answer.used,
            });
            self.cases += 1;
        }
    }

    /// Reads `body` in `form` with the Rust and gives what it returned, or
    /// `None` when the document holds no string for the reader to read.
    fn read(&mut self, body: &[u8], form: Form, extra: usize) -> Option<Answer> {
        let (open, close, at, before) = form.parts();
        let room = before.total() + extra;
        assert!(room <= self.words.len() * 8, "the arena takes {room} bytes of the {} lent", self.words.len() * 8);
        let Gen { source, words, text, .. } = self;
        source.clear();
        source.extend_from_slice(open);
        source.extend_from_slice(body);
        source.extend_from_slice(close);
        // SAFETY: as in `bytes`.
        let arena = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), room) };
        arena.fill(FILL);
        let base = arena.as_ptr() as usize;
        let mut scratch = Scratch::new(arena);
        let result = json::parse(source, &mut scratch);
        let used = scratch.used();
        let stop = closed(source, at);
        let answer = match result {
            Ok(Json::Str(read)) => {
                // A string with no escape is borrowed from the source.
                let place = if read.as_ptr() == source.as_ptr().wrapping_add(at + 1) {
                    Place::Source(at + 1)
                } else {
                    Place::Arena(read.as_ptr() as usize - base)
                };
                text.clear();
                text.extend_from_slice(read.as_bytes());
                Answer { kind: 0, after: stop?, place: Some(place), needed: 0, used }
            }
            Ok(_) => return None,
            Err(JsonError::Syntax(at_fault)) => Answer { kind: 1, after: at_fault, place: None, needed: 0, used },
            Err(JsonError::BadString(at_fault)) => Answer { kind: 2, after: at_fault, place: None, needed: 0, used },
            Err(JsonError::Full(full)) => Answer { kind: 3, after: stop?, place: None, needed: full.needed, used },
            // The reader went past the document without reading a string at
            // `at`, as with an empty object.
            Err(JsonError::Trailing | JsonError::TooDeep) => return None,
        };
        drop(scratch);
        Some(answer)
    }
}

/// The bytes of the arena, which is kept as words so that it is aligned.
fn bytes(words: &[u64]) -> &[u8] {
    // SAFETY: a word is bytes and every byte count is allowed here.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), words.len() * 8) }
}

/// What the Rust gave for one case.
struct Answer {
    kind: usize,
    after: usize,
    place: Option<Place>,
    needed: usize,
    used: usize,
}
