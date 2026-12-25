//! A field edited through the code of Inauguration and through the Rust gives
//! the same text and the same selection.
//!
//! When the build links `inaug/input/edit.in`, the new text that `insert`,
//! `delete_backward`, `delete_forward` and `delete_grapheme` write goes through
//! it, into the arena of the caller. The feature `rust-way` of `inuit-inaug`
//! lets this test ask for the Rust although the library is linked. Every text
//! is edited with its caret and its anchor at every byte, inside a character and
//! beyond the text, with every text to insert from nothing to one that has
//! every length of a character. Each edit is made in an arena with no room,
//! with one byte too little, with exactly enough and with room to spare, and
//! every byte of the arena afterwards is compared too. Without the library the
//! test prints one line and passes.

use inuit_core::edit::{delete_backward, delete_forward, delete_grapheme, insert, move_grapheme, Field, Move};
use inuit_core::scratch::{Full, Scratch};
use inuit_core::tree::Selection;
use inuit_inaug::Way;

/// What every arena starts with. A byte that still holds it was not written.
const FILL: u8 = 0xa5;

/// One edit of a field.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// Puts this text in place of the selection, or at the caret.
    Insert(&'static str),
    /// Removes the selection, or the character before the caret.
    Backward,
    /// Removes the selection, or the character at the caret.
    Forward,
    /// Removes the selected graphemes, or one grapheme beside the caret.
    Grapheme(bool),
}

/// What one edit gave.
#[derive(Debug, PartialEq, Eq)]
struct Given {
    text: String,
    caret: usize,
    anchor: usize,
    /// The size of the arena the edit asked for, when it could not write.
    needed: Option<usize>,
    /// How many bytes of the arena were handed out.
    used: usize,
    /// Every byte of the arena afterwards.
    arena: Vec<u8>,
}

/// Edits a field in an arena of `room` bytes, in the way that was asked for.
fn edit(text: &str, caret: usize, anchor: usize, ask: Ask, room: usize) -> Given {
    let mut arena = vec![FILL; room];
    let mut scratch = Scratch::new(&mut arena);
    let field = Field { text, selection: Selection { caret, anchor } };
    let given = match ask {
        Ask::Insert(inserted) => insert(&field, inserted, &mut scratch),
        Ask::Backward => delete_backward(&field, &mut scratch),
        Ask::Forward => delete_forward(&field, &mut scratch),
        Ask::Grapheme(backward) => delete_grapheme(&field, backward, &mut scratch),
    };
    let (text, selection, needed) = match given {
        Ok(after) => (after.text.to_owned(), after.selection, None),
        Err(Full { needed }) => (String::new(), Selection::at(0), Some(needed)),
    };
    let used = scratch.used();
    Given { text, caret: selection.caret, anchor: selection.anchor, needed, used, arena }
}

/// The texts that are edited.
const TEXTS: [&str; 13] = ["", "a", "ab", "é", "aé", "你a", "aé你😀", "😀😀", "e\u{301}", "🇨🇦🇫🇷", "ab\u{301}c", "a\r\nb", "👩🏽‍🔧x"];

/// The texts that are put in.
const INSERTED: [&str; 7] = ["", "a", "é", "你", "😀", "xé你", "ab😀😀😀!"];

#[test]
fn fields_edited_both_ways_are_the_same() {
    if inuit_inaug::edit().is_none() {
        println!(
            "inauguration: the library of inaug/input/edit.in is not linked into this test, so no field was edited both ways. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    }
    let (mut compared, mut refused) = (0, 0);
    for text in TEXTS {
        for caret in 0..=text.len() + 2 {
            for anchor in 0..=text.len() + 2 {
                let field = Field { text, selection: Selection { caret, anchor } };
                for direction in [Move::Backward, Move::Forward] {
                    for extend in [false, true] {
                        inuit_inaug::choose(Way::Rust);
                        let expected = move_grapheme(&field, direction, extend);
                        inuit_inaug::choose(Way::Inauguration);
                        assert_eq!(move_grapheme(&field, direction, extend), expected, "{field:?} {direction:?} {extend}");
                    }
                }
                let deletions = [Ask::Backward, Ask::Forward, Ask::Grapheme(true), Ask::Grapheme(false)];
                let asks = deletions.into_iter().chain(INSERTED.into_iter().map(Ask::Insert));
                for ask in asks {
                    // What the Rust writes tells how much room the edit needs.
                    inuit_inaug::choose(Way::Rust);
                    let needed = edit(text, caret, anchor, ask, 2 * text.len() + 64).used;
                    for room in [needed.saturating_sub(1), needed, needed + 3] {
                        inuit_inaug::choose(Way::Rust);
                        let rust = edit(text, caret, anchor, ask, room);
                        inuit_inaug::choose(Way::Inauguration);
                        let given = edit(text, caret, anchor, ask, room);
                        assert!(
                            given == rust,
                            "text {text:?}, caret {caret}, anchor {anchor}, {ask:?}, room {room}:\n  through the Rust {rust:?},\n  through Inauguration {given:?}"
                        );
                        compared += usize::from(rust.needed.is_none());
                        refused += usize::from(rust.needed.is_some());
                    }
                }
            }
        }
    }
    inuit_inaug::choose(Way::Built);
    println!("{compared} edits of a field compared both ways and {refused} that had too little room: the text, the caret, the anchor, the size asked for and every byte of the arena are the same.");
}
