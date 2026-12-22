//! Compares the editing of a field as Rust does it and as Inauguration does it.
//!
//! `inaug/edit.in` holds the functions of `inuit_core::edit` written in
//! Inauguration. When the build of `inuit-inaug` has compiled their library, it
//! is linked here and every function is called through C with the
//! same inputs as the Rust function: characters of one, two, three and four
//! bytes, selections inside and across characters, a caret at each end of the
//! text and beyond it, and a room too small for the new text. Every byte of
//! the new text and both offsets must be the same. Without the library this
//! test prints one line and passes.

use inuit_core::Selection;
use inuit_core::edit::{Field, Move, boundary, delete_backward, delete_forward, insert, move_caret, select_all};
use inuit_core::scratch::{Full, Scratch};
use inuit_inaug::{Deleting, Edit};

/// What every buffer starts with. A byte that still holds it was not written.
const UNWRITTEN: u8 = 0xA5;

/// The largest room a case lends.
const MOST: usize = 256;

/// What is inserted, with characters of one, two, three and four bytes.
const INSERTED: [&str; 7] = ["", "x", "é", "文", "😀", "ab文cd", "A longer text, with 文 and é and 😀 inside."];

/// A Rust function that removes the selection or one character.
type RustDeleting = for<'a> fn(&Field<'_>, &mut Scratch<'a>) -> Result<Field<'a>, Full>;

/// A field showing `text`, with its caret and anchor where said.
fn at(text: &str, caret: usize, anchor: usize) -> Field<'_> {
    Field { text, selection: Selection { caret, anchor } }
}

/// Texts whose lengths cover every rest of a word of eight bytes, and every
/// length of a character.
fn texts() -> Vec<String> {
    let mut texts: Vec<String> = (0..=17).map(|len| "abcdefghijklmnopqr"[..len].to_owned()).collect();
    texts.extend([
        "é".to_owned(),
        "文件".to_owned(),
        "😀".to_owned(),
        "aé文😀x".to_owned(),
        "The quick 文 fox jumps 😀 over the lazy é dog.".to_owned(),
        "😀😀😀😀".to_owned(),
    ]);
    texts
}

/// Every byte of the text, its end, and two positions beyond it.
fn positions(len: usize) -> Vec<usize> {
    let mut ats: Vec<usize> = (0..=len).collect();
    ats.extend([len + 1, len + 5]);
    ats
}

/// What a function of Inauguration leaves in the memory a case lends.
struct Written {
    returned: usize,
    out: [u8; MOST],
    caret: usize,
    anchor: usize,
}

/// Calls a function of Inauguration that writes a new text, with a room of
/// `room` bytes.
fn inaug_writes(
    call: impl FnOnce(*const u8, usize, *mut u8, usize, *mut usize, *mut usize) -> usize,
    text: &str,
    room: usize,
) -> Written {
    let mut written = Written { returned: 0, out: [UNWRITTEN; MOST], caret: usize::MAX, anchor: usize::MAX };
    // The text is valid for its length, and the buffer, the caret and the
    // anchor are valid for as long as the call and for the room lent.
    written.returned = call(text.as_ptr(), text.len(), written.out.as_mut_ptr(), room, &mut written.caret, &mut written.anchor);
    written
}

fn inaug_insert(inaug: &Edit, text: &str, caret: usize, anchor: usize, inserted: &str, room: usize) -> Written {
    inaug_writes(
        |text, len, out, room, new_caret, new_anchor| unsafe {
            (inaug.insert)(
                text,
                len,
                caret,
                anchor,
                inserted.as_ptr(),
                inserted.len(),
                out,
                room,
                new_caret,
                new_anchor,
            )
        },
        text,
        room,
    )
}

fn inaug_delete(delete: Deleting, text: &str, caret: usize, anchor: usize, room: usize) -> Written {
    inaug_writes(
        |text, len, out, room, new_caret, new_anchor| unsafe { delete(text, len, caret, anchor, out, room, new_caret, new_anchor) },
        text,
        room,
    )
}

/// What the Rust function writes into a room of `room` bytes: the new text
/// and selection, or the room it needed.
fn rust_writes(
    write: &impl for<'a> Fn(&Field<'_>, &str, &mut Scratch<'a>) -> Result<Field<'a>, Full>,
    text: &str,
    caret: usize,
    anchor: usize,
    inserted: &str,
    room: usize,
) -> Result<(String, Selection), usize> {
    let mut buffer = [0u8; MOST];
    let mut scratch = Scratch::new(&mut buffer[..room]);
    match write(&at(text, caret, anchor), inserted, &mut scratch) {
        Ok(out) => Ok((out.text.to_owned(), out.selection)),
        Err(full) => Err(full.needed),
    }
}

/// Gives a writing of Inauguration the same field as the Rust function, first
/// with a room one byte too small for the new text and then with the smallest
/// room it accepts. Returns the cases compared, one or two.
fn compare_writing(
    name: &str,
    write: impl for<'a> Fn(&Field<'_>, &str, &mut Scratch<'a>) -> Result<Field<'a>, Full>,
    inaug: impl Fn(usize) -> Written,
    text: &str,
    caret: usize,
    anchor: usize,
    inserted: &str,
) -> usize {
    let (expected, selection) = rust_writes(&write, text, caret, anchor, inserted, MOST)
        .unwrap_or_else(|needed| panic!("{name} needed {needed} bytes for {MOST}"));
    let case = format!("{name} of {text:?} with the caret at {caret}, the anchor at {anchor} and {inserted:?} inserted");
    let length = expected.len();
    // Inauguration writes whole words of eight bytes.
    let needed = length.div_ceil(8) * 8;
    let mut cases = 1;

    if length > 0 {
        let short = length - 1;
        let (rust, ina) = (rust_writes(&write, text, caret, anchor, inserted, short), inaug(short));
        let wanted = match rust {
            Err(wanted) if wanted > short => wanted,
            _ => panic!("{case} wrote into a room of {short} bytes, which cannot hold {length}"),
        };
        assert!(
            wanted <= needed,
            "{case} needs {wanted} bytes in Rust, more than the {needed} Inauguration asks for"
        );
        assert_eq!(ina.returned, needed, "{case} with a room of {short} bytes");
        assert!(ina.out.iter().all(|&byte| byte == UNWRITTEN), "{case} wrote into a room too small");
        assert_eq!(
            (ina.caret, ina.anchor),
            (usize::MAX, usize::MAX),
            "{case} wrote a position into a room too small"
        );
        cases += 1;
    }

    let ina = inaug(needed);
    assert_eq!(ina.returned, 0, "{case} with a room of {needed} bytes");
    let (given, tail) = ina.out.split_at(length);
    assert!(
        given == expected.as_bytes(),
        "{case}: Rust writes {expected:?}, Inauguration writes {:?}",
        String::from_utf8_lossy(given)
    );
    assert_eq!(
        (ina.caret, ina.anchor),
        (selection.caret, selection.anchor),
        "{case}: Rust puts the caret at {} and the anchor at {}",
        selection.caret,
        selection.anchor
    );
    // The rest of the last word of eight bytes is filled with zero, and
    // nothing beyond it is written.
    let (padding, rest) = tail.split_at(needed - length);
    assert!(padding.iter().all(|&byte| byte == 0), "{case} left the rest of its last word unwritten");
    assert!(rest.iter().all(|&byte| byte == UNWRITTEN), "{case} wrote beyond the room it needed");
    cases
}

/// Compares where Inauguration puts the caret and the anchor with where Rust
/// puts them. Returns one case.
fn compare_moving(
    name: &str,
    expected: Selection,
    caret: usize,
    anchor: usize,
    call: impl FnOnce(*const u8, usize, *mut usize, *mut usize) -> usize,
    text: &str,
) -> usize {
    let (mut new_caret, mut new_anchor) = (usize::MAX, usize::MAX);
    // The text is valid for its length, and the positions are valid for as
    // long as the call.
    let returned = call(text.as_ptr(), text.len(), &mut new_caret, &mut new_anchor);
    assert_eq!(returned, 0, "{name} returned {returned}");
    assert_eq!(
        (new_caret, new_anchor),
        (expected.caret, expected.anchor),
        "{name} of the text {text:?} with the caret at {caret} and the anchor at {anchor}"
    );
    1
}

#[test]
fn the_editing_of_a_field_in_inauguration_is_the_editing_in_rust() {
    let Some(inaug) = inuit_inaug::edit() else {
        println!("inauguration: the library of inaug/edit.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    // Every function of the library must be named by the binding, or the
    // linker removes it and the calls of the library end in other code.
    let declared = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../inaug/edit.in"))
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("fn "))
        .count();
    assert_eq!(
        inaug.kept(),
        declared,
        "inaug/edit.in declares {declared} functions and the binding in inuit-inaug names {}",
        inaug.kept()
    );
    let mut cases = 0;
    for text in texts() {
        let ats = positions(text.len());
        for inserted in INSERTED {
            for &caret in &ats {
                for &anchor in &ats {
                    cases += compare_writing(
                        "insert",
                        |field, inserted, scratch| insert(field, inserted, scratch),
                        |room| inaug_insert(inaug, &text, caret, anchor, inserted, room),
                        &text,
                        caret,
                        anchor,
                        inserted,
                    );
                }
            }
        }
        for (name, remove, delete) in [
            ("delete_backward", delete_backward as RustDeleting, inaug.delete_backward),
            ("delete_forward", delete_forward as RustDeleting, inaug.delete_forward),
        ] {
            for &caret in &ats {
                for &anchor in &ats {
                    cases += compare_writing(
                        name,
                        |field, _, scratch| remove(field, scratch),
                        |room| inaug_delete(delete, &text, caret, anchor, room),
                        &text,
                        caret,
                        anchor,
                        "",
                    );
                }
            }
        }
        for &caret in &ats {
            for &anchor in &ats {
                for (direction, way) in [Move::Backward, Move::Forward, Move::Start, Move::End].into_iter().enumerate() {
                    for extend in [false, true] {
                        cases += compare_moving(
                            "move_caret",
                            move_caret(&at(&text, caret, anchor), way, extend).selection,
                            caret,
                            anchor,
                            |text, len, new_caret, new_anchor| unsafe {
                                (inaug.move_caret)(text, len, caret, anchor, direction, usize::from(extend), new_caret, new_anchor)
                            },
                            &text,
                        );
                    }
                }
                cases += compare_moving(
                    "select_all",
                    select_all(&at(&text, caret, anchor)).selection,
                    caret,
                    anchor,
                    |text, len, new_caret, new_anchor| unsafe { (inaug.select_all)(text, len, caret, anchor, new_caret, new_anchor) },
                    &text,
                );
            }
        }
        for at in ats {
            // SAFETY: the text is valid for its length.
            let found = unsafe { (inaug.boundary)(text.as_ptr(), text.len(), at) };
            assert_eq!(found, boundary(&text, at), "boundary of {text:?} at {at}");
            cases += 1;
        }
    }
    println!("{cases} cases of the editing of a field compared: every byte and every offset is the same.");
}
