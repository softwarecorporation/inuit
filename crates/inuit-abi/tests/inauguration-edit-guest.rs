//! Compare the freestanding x86_64 object of `inaug/edit.in` with Rust. The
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
    for text in texts {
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

                            // The guest needs whole words even when Rust's text fits.
                            let needed = result.text.len().next_multiple_of(8);
                            let mut out = [UNWRITTEN; 264];
                            if needed > 0 {
                                record(0, false, inserted, needed as i64, None, &out[..needed - 1]);
                            }
                            out[..result.text.len()].copy_from_slice(result.text.as_bytes());
                            out[result.text.len()..needed].fill(0);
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

#[test]
fn guest_edits_match_rust() {
    guest::compare("edit", (0..=5).map(cases));
}
