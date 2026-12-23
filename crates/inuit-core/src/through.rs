//! The calls into the code of Inauguration that lend the arena or write
//! through a pointer.
//!
//! This is the one place in the core, beside the arena, where a pointer becomes
//! a slice. Each function here is called by the function beside the Rust one
//! that it stands for, when the build has linked the library of Inauguration.

#![allow(unsafe_code)]

use crate::edit::Field;
use crate::json::JsonError;
use crate::scratch::{Full, Scratch};
use crate::tree::{Caret, Selection};
use inuit_inaug::{Address, Edit, Json, Mask};

/// The text a function wrote when it returned `code`: the text itself, or
/// the size of the arena it needed.
fn written<'a>(scratch: &Scratch<'a>, code: usize, words: [usize; 2]) -> Result<&'a str, Full> {
    if code == 0 {
        // SAFETY: successful address and mask calls return UTF-8 in this arena.
        Ok(unsafe { scratch.written(words) })
    } else {
        Err(Full { needed: words[1] })
    }
}

pub(crate) fn decimal<'a>(inaug: &'static Address, scratch: &mut Scratch<'a>, value: usize) -> Result<&'a str, Full> {
    // SAFETY: lend supplies the arena and both writable result words.
    let (code, words) = scratch.lend(|arena, out| unsafe { (inaug.decimal)(arena, value, out) });
    written(scratch, code, words)
}

/// How many pieces of text the code of Inauguration is lent at once.
const PIECES: usize = 8;

/// Joins pieces of text in the arena, as `concat` does in the Rust. Gives
/// `None` when there are more pieces than `PIECES`, and the Rust joins them.
pub(crate) fn concat<'a>(inaug: &'static Address, scratch: &mut Scratch<'a>, parts: &[&str]) -> Option<Result<&'a str, Full>> {
    if parts.len() > PIECES {
        return None;
    }
    // Every piece is lent as two words: its address and its length.
    let mut lent = [0usize; 2 * PIECES];
    for (piece, pair) in parts.iter().zip(lent.chunks_exact_mut(2)) {
        pair[0] = piece.as_ptr() as usize;
        pair[1] = piece.len();
    }
    let (code, words) = scratch.lend(|arena, out| unsafe { (inaug.concat)(arena, lent.as_ptr(), parts.len(), out) });
    Some(written(scratch, code, words))
}

/// Where the item at a position of a list lies, as `item_address` does in the
/// Rust.
pub(crate) fn item<'a>(inaug: &'static Address, scratch: &mut Scratch<'a>, list: &str, position: usize) -> Result<&'a str, Full> {
    let (code, words) =
        scratch.lend(|arena, out| unsafe { (inaug.item)(arena, list.as_ptr(), list.len(), position, out) });
    written(scratch, code, words)
}

/// The name a node takes when it has none of its own, as `unnamed` does in the
/// Rust. Outside a loop `turn` is `None`; in a loop it is the binding of the
/// list, the position of the item and whether the node is the only child of
/// the body.
pub(crate) fn unnamed<'a>(
    inaug: &'static Address,
    scratch: &mut Scratch<'a>,
    index: u32,
    turn: Option<(&str, usize, bool)>,
) -> Result<&'a str, Full> {
    let (list, len, position, alone) = turn.map_or((0usize, 0usize, 0usize, 0usize), |(list, position, alone)| (list.as_ptr() as usize, list.len(), position, usize::from(alone)));
    let turned = usize::from(turn.is_some());
    let (code, words) =
        scratch.lend(|arena, out| unsafe { (inaug.unnamed)(arena, index as usize, turned, list as *const u8, len, position, alone, out) });
    written(scratch, code, words)
}

/// The text of a field that hides its text, as `hidden_text` does in the Rust.
pub(crate) fn hidden_text<'a>(inaug: &'static Mask, scratch: &mut Scratch<'a>, text: &str) -> Result<&'a str, Full> {
    let (code, words) = scratch.lend(|arena, out| unsafe { (inaug.text)(arena, text.as_ptr(), text.len(), out) });
    written(scratch, code, words)
}

/// A caret of the text of a field, placed among the marks that stand for its
/// characters when the field hides it, as `caret_in_hidden` does in the Rust.
pub(crate) fn caret_in_hidden(inaug: &'static Mask, caret: Caret, text: &str) -> Caret {
    let mut out = [0usize; 4];
    let marked = usize::from(caret.marked.is_some());
    let (start, end) = caret.marked.unwrap_or((0, 0));
    // SAFETY: the function is lent the bytes of the text and four words, and reads nothing else.
    unsafe {
        (inaug.caret)(
            text.as_ptr(),
            text.len(),
            caret.selection.caret,
            caret.selection.anchor,
            marked,
            start,
            end,
            out.as_mut_ptr(),
        )
    };
    Caret {
        selection: Selection { caret: out[0], anchor: out[1] },
        marked: caret.marked.map(|_| (out[2], out[3])),
    }
}

/// `inserted` in place of `range` of the text of the field, with the caret
/// after it, as `replace` does in the Rust, written into the arena. Both ends
/// of `range` start a character.
pub(crate) fn replace<'a>(
    inaug: &'static Edit,
    field: &Field<'_>,
    range: core::ops::Range<usize>,
    inserted: &str,
    scratch: &mut Scratch<'a>,
) -> Result<Field<'a>, Full> {
    let len = field.text.len() - range.len() + inserted.len();
    let out = scratch.alloc(len, 1)?;
    let (mut caret, mut anchor) = (0usize, 0usize);
    // SAFETY: the function is lent the text and the text to insert, `len`
    // bytes of the arena that overlap neither, and two words.
    let code = unsafe {
        (inaug.insert)(
            field.text.as_ptr(),
            field.text.len(),
            range.start,
            range.end,
            inserted.as_ptr(),
            inserted.len(),
            out.as_mut_ptr(),
            len,
            &mut caret,
            &mut anchor,
        )
    };
    if code != 0 {
        // The room was the length of the text, so the function asks for no more.
        return Err(Full { needed: code });
    }
    // SAFETY: the function wrote `len` bytes of UTF-8 at the start of the
    // arena it was lent, as its binding says.
    let text = unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(out.as_ptr(), len)) };
    Ok(Field { text, selection: Selection::at(caret) })
}

/// One string of JSON from the byte at `at` of `source`, as `Reader::string`
/// does in the Rust: the string and the position after its closing quote.
pub(crate) fn json_string<'a>(inaug: &'static Json, source: &'a [u8], at: usize, scratch: &mut Scratch<'a>) -> Result<(usize, &'a str), JsonError> {
    let mut after = 0usize;
    let (code, words) = scratch.lend(|arena, out| unsafe {
        (inaug.string)(source.as_ptr(), source.len(), at, arena, &mut after, out)
    });
    match code {
        // SAFETY: the parser validated the text, and both source and arena live for 'a.
        0 => Ok((after, unsafe { scratch.written(words) })),
        1 => Err(JsonError::Syntax(after)),
        2 => Err(JsonError::BadString(after)),
        _ => Err(JsonError::Full(Full { needed: words[1] })),
    }
}
