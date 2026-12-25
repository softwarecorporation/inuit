//! Compare the freestanding x86_64 object of `inaug/input/edit.in` with Rust. The
//! harness loads the object whole so its fixed-distance calls stay intact.

use inuit_core::Selection;
use inuit_core::edit::{self, Field, Move};
use inuit_core::scratch::Scratch;

#[path = "common/guest.rs"]
mod guest;

const UNWRITTEN: u8 = 0xa5;
const INSERTIONS: &[&str] = &[
    "",
    "x",
    "é",
    "文",
    "😀",
    "ab文cd",
    "A longer text, with 文 and é and 😀 inside.",
];

fn cases(kind: u32) -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(kind.to_le_bytes());
    let mut count = 0u32;
    bytes.extend(count.to_le_bytes());

    let texts = (0..=17).map(|len| &"abcdefghijklmnopqr"[..len]).chain([
        "é",
        "文件",
        "😀",
        "aé文😀x",
        "The quick 文 fox jumps 😀 over the lazy é dog.",
        "😀😀😀😀",
    ]);
    let words = ["alpha beta", ".._9,文!", "e\u{301}👩‍💻אב", "—\r\n…", "🇨🇦a_٢"];
    for text in texts.chain(words.into_iter().filter(|_| kind == 3)) {
        let positions = (0..=text.len()).chain([text.len() + 1, text.len() + 5]);
        for caret in positions.clone() {
            for anchor in positions.clone() {
                let field = Field {
                    text,
                    selection: Selection { caret, anchor },
                };
                let mut record = |op: usize,
                                  extend: bool,
                                  inserted: &str,
                                  returned: i64,
                                  selection: Option<Selection>,
                                  expected: &[u8]| {
                    let room = expected.len();
                    for value in [
                        op,
                        usize::from(extend),
                        caret,
                        anchor,
                        text.len(),
                        inserted.len(),
                        room,
                        0, // flags
                    ] {
                        bytes.extend((value as u32).to_le_bytes());
                    }
                    bytes.extend_from_slice(text.as_bytes());
                    bytes.extend_from_slice(inserted.as_bytes());
                    bytes.resize(bytes.len() + room, UNWRITTEN);
                    bytes.extend(returned.to_le_bytes());
                    let caret = selection.map_or(u64::MAX, |s| s.caret as u64);
                    let anchor = selection.map_or(u64::MAX, |s| s.anchor as u64);
                    bytes.extend(caret.to_le_bytes());
                    bytes.extend(anchor.to_le_bytes());
                    bytes.extend_from_slice(expected);
                    count += 1;
                };

                match kind {
                    0..=2 => {
                        let insertions = if kind == 0 { INSERTIONS } else { &[""] };
                        for &inserted in insertions {
                            let mut buffer = [0; 256];
                            let mut scratch = Scratch::new(&mut buffer);
                            let result = match kind {
                                0 => edit::insert(&field, inserted, &mut scratch),
                                1 => edit::delete_backward(&field, &mut scratch),
                                _ => edit::delete_forward(&field, &mut scratch),
                            }
                            .unwrap();

                            // The code of the guest writes the new text alone, as the Rust does.
                            let needed = result.text.len();
                            let mut out = [UNWRITTEN; 264];
                            if needed > 0 {
                                record(0, false, inserted, needed as i64, None, &out[..needed - 1]);
                            }
                            out[..needed].copy_from_slice(result.text.as_bytes());
                            for room in [needed, needed + 8] {
                                record(0, false, inserted, 0, Some(result.selection), &out[..room]);
                            }
                        }
                    }
                    3 => {
                        let moves = [Move::Backward, Move::Forward, Move::Start, Move::End];
                        for (op, way) in moves.into_iter().enumerate() {
                            for extend in [false, true] {
                                let moved = edit::move_caret(&field, way, extend);
                                record(op, extend, "", 0, Some(moved.selection), &[]);
                            }
                        }
                        // Option-arrows start with a field selection on grapheme boundaries.
                        if edit::grapheme_boundary(text, caret) != caret
                            || edit::grapheme_boundary(text, anchor) != anchor
                        {
                            continue;
                        }
                        for (op, way) in [(4, Move::Backward), (5, Move::Forward)] {
                            inuit_inaug::choose(inuit_inaug::Way::Rust);
                            let edge = word_edge(field, way);
                            inuit_inaug::choose(inuit_inaug::Way::Built);
                            for extend in [false, true] {
                                let expected = Selection {
                                    caret: edge,
                                    anchor: if extend { anchor } else { edge },
                                };
                                if let Some(host) = inuit_inaug::edit() {
                                    let mut got = Selection::at(usize::MAX);
                                    let status = unsafe {
                                        (host.move_caret)(
                                            text.as_ptr(), text.len(), caret, anchor, op,
                                            usize::from(extend), &mut got.caret, &mut got.anchor,
                                        )
                                    };
                                    assert_eq!((status, got), (0, expected), "{field:?} {way:?} {extend}");
                                }
                                record(op, extend, "", 0, Some(expected), &[]);
                            }
                        }
                    }
                    4 => {
                        let all = edit::select_all(&field);
                        record(0, false, "", 0, Some(all.selection), &[]);
                    }
                    5 => {
                        let at = edit::boundary(text, caret);
                        record(0, false, "", at as i64, Some(Selection::at(0)), &[]);
                        break; // Boundary has no anchor.
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

fn word_edge(mut field: Field<'_>, way: Move) -> usize {
    let mut inside = false;
    loop {
        let next = edit::move_grapheme(&field, way, false);
        let (a, b) = (field.selection.caret, next.selection.caret);
        let span = &field.text[a.min(b)..a.max(b)];
        let word = span.chars().any(|ch| ch.is_alphanumeric() || ch == '_');
        if a == b || (inside && !word) {
            return a;
        }
        inside = word;
        field = next;
    }
}

#[test]
fn guest_edits_match_rust() {
    // Compare the host even on machines without a guest runner.
    let movement = cases(3);
    let others = [0, 1, 2, 4, 5].into_iter().map(cases);
    guest::compare("edit", std::iter::once(movement).chain(others));
}
