//! The editing of the text of a field, without a standard library.
//!
//! Every function here is pure. It takes the text of a field, its caret and the
//! anchor of its selection, and gives the new text and the new caret. Nothing
//! comes from the operating system, and the only memory used is the [`Scratch`]
//! the caller lends for the new text, so a guest with no allocator can edit too.
//!
//! A position is a byte offset in the UTF-8 text that starts a character; the
//! end of the text is a position as well. A position that does not start a
//! character, or that lies beyond the text, is taken as the nearest one before
//! it, so a caller holding an old position cannot make a slice fail.
//!
//! Whoever draws the screen keeps the state of a field: a window keeps its own
//! and a guest keeps its own. The state is put into the context that binds the
//! screen before the screen is read again, as [`crate::tree::Caret`] says.

use crate::scratch::{Full, Scratch};
use crate::tree::Selection;
use unicode_segmentation::GraphemeCursor;

/// Where a caret moves to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// One character back.
    Backward,
    /// One character forward.
    Forward,
    /// The start of the text.
    Start,
    /// The end of the text.
    End,
}

/// The text of a field with its caret and its selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field<'a> {
    pub text: &'a str,
    pub selection: Selection,
}

impl<'a> Field<'a> {
    /// A field showing `text`, with the caret at the end and nothing selected.
    pub fn new(text: &'a str) -> Self {
        Self { text, selection: Selection::at(text.len()) }
    }
}

/// Convert UTF-16 units to a source byte, rounding a split surrogate down.
pub fn scalar_offset(text: &str, units: usize) -> usize {
    if let Some(at) = inuit_inaug::mask_source_of(text, units) { return at; }
    let mut seen = 0;
    for (at, ch) in text.char_indices() {
        seen += ch.len_utf16();
        if seen > units { return at; }
    }
    text.len()
}

/// Test a stop without walking back through a stack of combining marks.
#[doc(hidden)]
pub fn is_grapheme_boundary(text: &str, at: usize) -> bool {
    text.is_char_boundary(at) && GraphemeCursor::new(at, text.len(), true).is_boundary(text, 0) == Ok(true)
}

/// The last extended grapheme boundary at or before the byte offset `at`.
pub fn grapheme_boundary(text: &str, at: usize) -> usize {
    let at = boundary(text, at);
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    // The entire string is available, so no cursor needs another chunk.
    if cursor.is_boundary(text, 0) == Ok(true) {
        at
    } else {
        cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
    }
}

/// Moves by extended graphemes in logical order. Shift retains the anchor,
/// rounded down to a grapheme boundary like the incoming caret.
pub fn move_grapheme<'a>(field: &Field<'a>, to: Move, extend: bool) -> Field<'a> {
    let text = field.text;
    let caret = match to {
        Move::Start => 0,
        Move::End => text.len(),
        Move::Backward | Move::Forward => {
            let forward = to == Move::Forward;
            inuit_inaug::grapheme_step(text, field.selection.caret, forward).unwrap_or_else(|| {
                let at = grapheme_boundary(text, field.selection.caret);
                let mut cursor = GraphemeCursor::new(at, text.len(), true);
                if forward {
                    cursor.next_boundary(text, 0).ok().flatten().unwrap_or(text.len())
                } else {
                    cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
                }
            })
        }
    };
    let anchor = if extend { grapheme_boundary(text, field.selection.anchor) } else { caret };
    Field { text, selection: Selection { caret, anchor } }
}

/// Deletes the selected graphemes or one grapheme before or after the caret.
pub fn delete_grapheme<'a>(field: &Field<'_>, backward: bool, scratch: &mut Scratch<'a>) -> Result<Field<'a>, Full> {
    let range = if field.selection.is_empty() {
        let to = if backward { Move::Backward } else { Move::Forward };
        move_grapheme(field, to, true).selection.range()
    } else {
        let selected = field.selection.range();
        grapheme_boundary(field.text, selected.start)..grapheme_boundary(field.text, selected.end)
    };
    let mut after = replace(field, range, "", scratch)?;
    // The two sides can now form one grapheme (e.g. a pair of regional indicators).
    after.selection = Selection::at(grapheme_boundary(after.text, after.selection.caret));
    Ok(after)
}

/// The position in `text` nearest to `at` that starts a character, or the end
/// of the text.
pub fn boundary(text: &str, at: usize) -> usize {
    if at >= text.len() {
        return text.len();
    }
    let mut at = at;
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The start of the character before the one that starts at `at`, or the
/// start of the text when `at` is.
fn before(text: &str, at: usize) -> usize {
    if at == 0 {
        return 0;
    }
    let mut at = at - 1;
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The start of the character after the one that starts at `at`, or the end of
/// the text.
fn after(text: &str, at: usize) -> usize {
    let mut end = at + text[at..].chars().next().map_or(0, char::len_utf8);
    if end > text.len() {
        end = text.len();
    }
    end
}

/// Writes `inserted` in place of `range` of the field's text, and puts the caret
/// after what was written.
fn replace<'a>(field: &Field<'_>, range: core::ops::Range<usize>, inserted: &str, scratch: &mut Scratch<'a>) -> Result<Field<'a>, Full> {
    // The ends of the range are taken as the positions nearest to them, so a
    // caller holding an old position cannot make a slice fail.
    let range = boundary(field.text, range.start)..boundary(field.text, range.end);
    // The text is written through Inauguration when the build has linked
    // `inaug/input/edit.in`. The Rust below stays as the measure of the part written
    // in Inauguration.
    if let Some(inaug) = inuit_inaug::edit() {
        return crate::through::replace(inaug, field, range, inserted, scratch);
    }
    let len = range.len();
    let out = scratch.alloc(field.text.len() - len + inserted.len(), 1)?;
    out[..range.start].copy_from_slice(field.text[..range.start].as_bytes());
    out[range.start..range.start + inserted.len()].copy_from_slice(inserted.as_bytes());
    out[range.start + inserted.len()..].copy_from_slice(field.text[range.end..].as_bytes());
    let text = core::str::from_utf8(out).map_err(|_| Full { needed: out.len() })?;
    let caret = range.start + inserted.len();
    Ok(Field { text, selection: Selection::at(caret) })
}

/// Puts `inserted` in place of the selection, or at the caret when nothing is
/// selected, and puts the caret after it.
pub fn insert<'a>(field: &Field<'_>, inserted: &str, scratch: &mut Scratch<'a>) -> Result<Field<'a>, Full> {
    replace(field, field.selection.range(), inserted, scratch)
}

/// Removes the selection, or when nothing is selected the character before the
/// caret. Nothing changes at the start of the text.
pub fn delete_backward<'a>(field: &Field<'_>, scratch: &mut Scratch<'a>) -> Result<Field<'a>, Full> {
    let caret = boundary(field.text, field.selection.caret);
    let range = if field.selection.is_empty() {
        before(field.text, caret)..caret
    } else {
        field.selection.range()
    };
    replace(field, range, "", scratch)
}

/// Removes the selection, or when nothing is selected the character at the
/// caret. Nothing changes at the end of the text.
pub fn delete_forward<'a>(field: &Field<'_>, scratch: &mut Scratch<'a>) -> Result<Field<'a>, Full> {
    let caret = boundary(field.text, field.selection.caret);
    let range = if field.selection.is_empty() {
        caret..after(field.text, caret)
    } else {
        field.selection.range()
    };
    replace(field, range, "", scratch)
}

/// Moves the caret to where `to` says.
///
/// With `extend` the anchor stays where it was, so the selection grows or
/// shrinks as the caret moves. Without it the anchor follows the caret and
/// nothing is selected.
pub fn move_caret<'a>(field: &Field<'a>, to: Move, extend: bool) -> Field<'a> {
    let text = field.text;
    let caret = boundary(text, field.selection.caret);
    let to_at = match to {
        Move::Backward => before(text, caret),
        Move::Forward => after(text, caret),
        Move::Start => 0,
        Move::End => text.len(),
    };
    let anchor = if extend { boundary(text, field.selection.anchor) } else { to_at };
    Field { text, selection: Selection { caret: to_at, anchor } }
}

/// Move between UTF-8 grapheme boundaries supplied in left-to-right screen
/// order. The guest without a shaped line uses [`move_grapheme`].
pub fn move_visual<'a>(field: &Field<'a>, to: Move, extend: bool, stops: &[usize]) -> Field<'a> {
    let Some(i) = stops.iter().position(|&at| at == field.selection.caret) else {
        return move_caret(field, to, extend);
    };
    let next = match to {
        Move::Backward => i.saturating_sub(1),
        Move::Forward => (i + 1).min(stops.len() - 1),
        Move::Start | Move::End => return move_caret(field, to, extend),
    };
    let caret = boundary(field.text, stops[next]);
    let anchor = if extend { boundary(field.text, field.selection.anchor) } else { caret };
    Field { text: field.text, selection: Selection { caret, anchor } }
}

/// Selects all the text: the anchor at the start and the caret at the end.
pub fn select_all<'a>(field: &Field<'a>) -> Field<'a> {
    Field { text: field.text, selection: Selection { caret: field.text.len(), anchor: 0 } }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch whose bytes live for the rest of the test.
    fn scratch() -> Scratch<'static> {
        Scratch::new(Box::leak(vec![0u8; 4096].into_boxed_slice()))
    }

    fn at(text: &str, caret: usize, anchor: usize) -> Field<'_> {
        Field { text, selection: Selection { caret, anchor } }
    }

    #[test]
    fn graphemes_keep_their_utf8_offsets_in_both_directions() {
        let text = "e\u{301}👍🏽🇨🇦👨‍👩‍👧‍👦بِשׁ";
        for (start, end, name) in [
            (0, 3, "accented e"), (3, 11, "emoji with tone"), (11, 19, "flag"),
            (19, 44, "ZWJ family"), (44, 48, "Arabic with kasra"), (48, 52, "Hebrew with shin dot"),
        ] {
            for byte in start..end {
                assert_eq!(grapheme_boundary(text, byte), start, "{name} byte {byte}");
            }
            let selected = move_grapheme(&at(text, start, start), Move::Forward, true);
            assert_eq!(selected, at(text, end, start), "{name}");
            assert_eq!(move_grapheme(&selected, Move::Backward, false), at(text, start, start), "{name}");
            let expected = format!("{}{}", &text[..start], &text[end..]);
            for (field, backward) in [(at(text, end, end), true), (at(text, start, start), false), (selected, true)] {
                assert_eq!(delete_grapheme(&field, backward, &mut scratch()).unwrap(), at(&expected, start, start), "{name}");
            }
        }
        assert_eq!(grapheme_boundary(text, usize::MAX), 52);
        let joined = delete_grapheme(&at("🇨x🇦", 5, 5), true, &mut scratch()).unwrap();
        assert_eq!(joined, at("🇨🇦", 0, 0));
    }

    #[test]
    fn typed_text_goes_at_the_caret_and_moves_it() {
        let out = insert(&at("files", 0, 0), "a", &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("afiles", Selection::at(1)));
        let out = insert(&at("files", 2, 2), "XX", &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection.caret), ("fiXXles", 4));
        let out = insert(&at("", 5, 5), "文件", &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("文件", Selection::at(6)), "a position past the end is the end");
    }

    #[test]
    fn typed_text_replaces_the_selection_whichever_way_it_runs() {
        for (caret, anchor) in [(2usize, 4usize), (4, 2)] {
            let out = insert(&at("files", caret, anchor), "x", &mut scratch()).unwrap();
            assert_eq!((out.text, out.selection), ("fixs", Selection::at(3)));
        }
        let out = insert(&at("文件", 6, 0), "", &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("", Selection::at(0)));
    }

    #[test]
    fn backspace_removes_a_character_or_the_selection() {
        let out = delete_backward(&at("files", 5, 5), &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("file", Selection::at(4)));
        let out = delete_backward(&at("文件", 6, 6), &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("文", Selection::at(3)), "a character of three bytes goes whole");
        let out = delete_backward(&at("files", 1, 4), &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("fs", Selection::at(1)), "the selection goes, whichever way it runs");
        let out = delete_backward(&at("files", 0, 0), &mut scratch()).unwrap();
        assert_eq!(out.text, "files", "nothing is before the start");
        let out = delete_backward(&at("文件", 4, 4), &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("件", Selection::at(0)), "a position inside a character is the start of it");
    }

    #[test]
    fn delete_removes_the_character_at_the_caret_or_the_selection() {
        let out = delete_forward(&at("files", 0, 0), &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("iles", Selection::at(0)));
        let out = delete_forward(&at("文件", 3, 3), &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("文", Selection::at(3)));
        let out = delete_forward(&at("files", 4, 1), &mut scratch()).unwrap();
        assert_eq!((out.text, out.selection), ("fs", Selection::at(1)));
        let out = delete_forward(&at("files", 5, 5), &mut scratch()).unwrap();
        assert_eq!(out.text, "files", "nothing is after the end");
    }

    #[test]
    fn the_arrows_move_by_a_character_or_to_an_end_and_shift_extends() {
        let moved = move_caret(&at("文件x", 0, 0), Move::Forward, false);
        assert_eq!(moved.selection, Selection::at(3), "one character, even when it is three bytes");
        let moved = move_caret(&at("文件x", 3, 3), Move::Backward, false);
        assert_eq!(moved.selection, Selection::at(0));
        let moved = move_caret(&at("files", 1, 1), Move::End, false);
        assert_eq!(moved.selection, Selection::at(5));
        let moved = move_caret(&at("files", 4, 4), Move::Start, false);
        assert_eq!(moved.selection, Selection::at(0));
        let moved = move_caret(&at("files", 0, 0), Move::Backward, false);
        assert_eq!(moved.selection, Selection::at(0), "nothing is before the start");

        let moved = move_caret(&at("files", 1, 1), Move::Forward, true);
        assert_eq!(moved.selection, Selection { caret: 2, anchor: 1 }, "the anchor stays and the selection grows");
        let moved = move_caret(&moved, Move::Forward, true);
        assert_eq!(moved.selection, Selection { caret: 3, anchor: 1 });
        let moved = move_caret(&moved, Move::Backward, true);
        assert_eq!(moved.selection, Selection { caret: 2, anchor: 1 }, "it shrinks the same way");
        let moved = move_caret(&at("files", 1, 5), Move::Start, true);
        assert_eq!(moved.selection, Selection { caret: 0, anchor: 5 }, "the anchor is kept when the caret crosses it");
        let moved = move_caret(&moved, Move::Forward, false);
        assert_eq!(moved.selection, Selection::at(1), "without shift nothing stays selected");
        assert_eq!(moved.text, "files", "a move changes no text");
    }

    #[test]
    fn select_all_runs_from_the_start_to_the_end() {
        let all = select_all(&at("files", 2, 3));
        assert_eq!(all.selection, Selection { caret: 5, anchor: 0 });
        let gone = delete_backward(&all, &mut scratch()).unwrap();
        assert_eq!((gone.text, gone.selection), ("", Selection::at(0)));
    }

    #[test]
    fn a_small_arena_says_how_much_it_needed() {
        let mut buffer = [0u8; 4];
        let full = insert(&at("files", 5, 5), "s", &mut Scratch::new(&mut buffer)).unwrap_err();
        assert!(full.needed > 4, "{}", full.needed);
    }

    #[test]
    fn the_helpers_find_the_nearest_boundaries() {
        assert_eq!(boundary("文件", 2), 0);
        assert_eq!(boundary("文件", 9), 6);
        assert_eq!(boundary("文件", 3), 3);
        assert_eq!(after("文件", 3), 6);
        assert_eq!(after("x", 0), 1);
        assert_eq!(before("文件", 6), 3);
    }
}
