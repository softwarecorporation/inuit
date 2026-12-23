//! Compare the C entries, including every byte beyond the edited text.

use inuit_abi::{EditReport, EditRequest, INVALID, edit, inuit_edit};
use std::ptr::{null, null_mut};

pub const FILL: u8 = 0xa5;

/// An address where nothing is mapped, which is not null.
const NOTHING: *const u8 = 1usize as *const u8;
pub type Outcome = (u32, [u32; 4], Vec<u8>);

// Flag bits in the guest harness.
#[derive(Clone, Copy, Debug, Default)]
pub enum Null {
    #[default]
    None = 0,
    Out = 1,
    Request = 2,
    Report = 4,
    Text = 8,
    Inserted = 16,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Case<'a> {
    pub text: &'a [u8],
    pub inserted: &'a [u8],
    pub caret: u32,
    pub anchor: u32,
    pub op: u32,
    pub extend: u32,
    pub room: usize,
    pub null: Null,
    /// True when the request names the text and the inserted text as two spans
    /// of 2 GiB at addresses where nothing is mapped, so that an entry must
    /// refuse their lengths before it reads them.
    pub two_gigabytes: bool,
}

impl Case<'_> {
    pub fn run(self, entry: unsafe extern "C" fn(*const u8, *mut u8) -> u32, initial: [u32; 4]) -> Outcome {
        let mut out = vec![FILL; self.room + 8];
        let [code, needed, caret, anchor] = initial;
        let mut report = EditReport { code, needed, caret, anchor };
        let request = EditRequest {
            text: match (self.two_gigabytes, self.null) {
                (true, _) => NOTHING,
                (false, Null::Text) => null(),
                (false, _) => self.text.as_ptr(),
            },
            text_len: if self.two_gigabytes { 0x8000_0000 } else { self.text.len() as u32 },
            inserted: match (self.two_gigabytes, self.null) {
                (true, _) => NOTHING,
                (false, Null::Inserted) => null(),
                (false, _) => self.inserted.as_ptr(),
            },
            inserted_len: if self.two_gigabytes { 0x8000_0000 } else { self.inserted.len() as u32 },
            caret: self.caret,
            anchor: self.anchor,
            op: self.op,
            extend: self.extend,
            out: if matches!(self.null, Null::Out) { null_mut() } else { out.as_mut_ptr() },
            out_len: self.room as u32,
        };
        let req = if matches!(self.null, Null::Request) { null() } else { &raw const request };
        let rep = if matches!(self.null, Null::Report) { null_mut() } else { &raw mut report };
        // SAFETY: every pointer that is not null covers its length, except the
        // two spans of 2 GiB, which both entries refuse before they read them.
        // Both entries reject null pointers before reading or writing through them.
        let code = unsafe { entry(req.cast(), rep.cast()) };
        (code, [report.code, report.needed, report.caret, report.anchor], out)
    }
}

unsafe extern "C" fn public(request: *const u8, report: *mut u8) -> u32 {
    unsafe { inuit_edit(request.cast(), report.cast()) }
}

pub fn for_each(initial: [u32; 4], mut check: impl FnMut(Case<'_>, Outcome)) -> u32 {
    assert_eq!(size_of::<EditReport>(), 16);
    assert_eq!(size_of::<EditRequest>(), 56);
    let mut cases = 0;
    let mut compare = |case: Case<'_>| {
        // The production entry itself selects Inauguration when linked.
        inuit_inaug::choose(inuit_inaug::Way::Rust);
        let expected = case.run(public, initial);
        inuit_inaug::choose(inuit_inaug::Way::Built);
        assert_eq!(case.run(public, initial), expected, "{case:?}");
        if matches!(case.null, Null::Request | Null::Report) {
            assert_eq!(expected, (INVALID, initial, vec![FILL; case.room + 8]));
        }
        check(case, expected);
        cases += 1;
    };

    let text = "aé文🦀z".as_bytes();
    let inserted = "\0\u{80}\u{800}\u{d7ff}\u{e000}\u{10000}\u{10ffff}".as_bytes();
    let base = Case { text, inserted, op: edit::INSERT, room: 40, ..Case::default() };
    for null in [Null::Text, Null::Inserted, Null::Out, Null::Request, Null::Report] {
        compare(Case { null, ..base });
        compare(Case { text: b"", inserted: b"", null, ..base });
    }
    compare(Case { op: edit::SELECT_ALL, null: Null::Inserted, ..base });
    // Two spans of 2 GiB together need more room than the report can name, and
    // both entries must refuse their lengths before they read them.
    compare(Case { text: b"a", inserted: b"b", two_gigabytes: true, ..base });
    let faults: &[&[u8]] = &[
        b"\x80", b"\xc2", b"\xe1\x80", b"\xf0\x90\x80", b"\xc2a", b"\xe1\x80a",
        b"\xc0\x80", b"\xe0\x9f\xbf", b"\xf0\x8f\xbf\xbf", b"\xed\xa0\x80",
        b"\xed\xbf\xbf", b"\xf4\x90\x80\x80", b"\xf5\x80\x80\x80", b"\xff",
    ];
    for &bad in faults {
        for room in [0, 40] {
            compare(Case { text: bad, room, ..base });
            compare(Case { inserted: bad, room, ..base });
            compare(Case { inserted: bad, op: edit::DELETE_FORWARD, room, ..base });
        }
    }
    for text in [text, b"".as_slice()] {
        let positions = || (0..=text.len() as u32 + 1).chain([u32::MAX]);
        for caret in positions() {
            for anchor in positions() {
                for op in (0..=9).chain([u32::MAX]) {
                    for extend in 0..=3 {
                        let case = Case { text, caret, anchor, op, extend, ..base };
                        let need = text.len() + if op == edit::INSERT { inserted.len() } else { 0 };
                        for room in [need.saturating_sub(1), need, need + 1, need + 8] {
                            compare(Case { room, ..case });
                        }
                        compare(Case { room: 0, null: Null::Out, ..case });
                    }
                }
            }
        }
    }

    // Exercise every byte, including positions inside a scalar or a grapheme.
    // The joiner can join two emoji; deleting x can form a flag.
    for text in ["e\u{301}👩‍👧!", "👩👧", "🇨x🇦", "👍🏽בִ", "a\r\nb", "\u{600}ab\u{301}"] {
        let inserted = "\u{200d}".as_bytes();
        let room = text.len() + inserted.len();
        for caret in 0..=text.len() as u32 {
            for anchor in [0, caret, 3, text.len() as u32] {
                for op in edit::INSERT..=edit::SELECT_ALL {
                    for extend in 0..=1 {
                        compare(Case { text: text.as_bytes(), inserted, caret, anchor, op, extend, room, ..base });
                    }
                }
            }
        }
    }

    let mut seed = 0x39a7_1d25_u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for _ in 0..20_000 {
        let mut sample = || {
            let mut bytes = Vec::new();
            for _ in 0..next() % 24 {
                let ch = ['a', '\0', 'é', '文', '🦀'][next() as usize % 5];
                bytes.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
            }
            if next() % 5 == 0 {
                bytes.push(next() as u8);
            }
            bytes
        };
        let text = sample();
        let inserted = sample();
        let positions = text.len() as u32 + 3;
        let caret = next() % positions;
        compare(Case {
            text: &text,
            inserted: &inserted,
            caret,
            anchor: if next() % 2 == 0 { caret } else { next() % positions },
            op: next() % 10,
            extend: next() % 4,
            room: next() as usize % (text.len() + inserted.len() + 16),
            null: Null::None,
            two_gigabytes: false,
        });
    }
    cases
}
