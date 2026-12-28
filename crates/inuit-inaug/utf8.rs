// The layout borrows these handles only for the synchronous scan. Rust owns
// the string and font lookup; neither crosses the boundary by value.
#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_scalar_or_ascii_tail(cursor: *mut &str) -> isize {
    let text = unsafe { &mut *cursor };
    let Some(ch) = text.chars().next() else { return -1; };
    if ch.is_ascii() {
        let end = text.bytes().position(|b| !b.is_ascii()).unwrap_or(text.len());
        let last = text.as_bytes()[end - 1];
        *text = &text[end..];
        return last as isize;
    }
    *text = &text[ch.len_utf8()..];
    ch as isize
}

// Return the letter beside the join, zero for an empty run, or -1 if a
// nonletter or a substitution prevents replaying one cell per letter.
#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_latin_edge(run: *const &str, right: usize) -> isize {
    let text = unsafe { *run };
    let Some(&first) = text.as_bytes().first() else { return 0 };
    let mut previous = 0;
    for b in text.bytes() {
        if !b.is_ascii_alphabetic() || matches!((previous, b), (b'f', b'f' | b'i' | b'l') | (b't', b't')) { return -1; }
        previous = b;
    }
    if right == 0 { previous as isize } else { first as isize }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_font_maps(font: *const &dyn Fn(char) -> bool, scalar: usize) -> usize {
    usize::from(char::from_u32(scalar as u32).is_some_and(unsafe { *font }))
}

// SAFETY: callers lend a readable span for the call. A null pointer is valid
// only for an empty span, which must not be passed to from_raw_parts.
#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_valid_utf8(text: *const u8, len: usize) -> usize {
    if len == 0 || text.is_null() || len > isize::MAX as usize {
        return usize::from(len == 0);
    }
    let bytes = unsafe { core::slice::from_raw_parts(text, len) };
    usize::from(core::str::from_utf8(bytes).is_ok())
}

// The binding, editing and masking APIs take valid UTF-8. The raw guest entry checks
// it with inuit_valid_utf8 before calling any of these operations.
unsafe fn valid_text<'a>(text: *const u8, len: usize) -> &'a str {
    if len == 0 {
        return "";
    }
    unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(text, len)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_utf8_trim_start(text: *const u8, len: usize) -> usize {
    len - unsafe { valid_text(text, len) }.trim_start().len()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_utf8_trim_end(text: *const u8, len: usize) -> usize {
    unsafe { valid_text(text, len) }.trim_end().len()
}

// The common prefix of two UTF-8 strings can end inside a scalar.
#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_bytes_find(text: *const u8, len: usize, ascii: usize) -> usize {
    if len == 0 { return 0; }
    // SAFETY: the caller lends a readable byte span, not necessarily a str.
    let bytes = unsafe { core::slice::from_raw_parts(text, len) };
    bytes.iter().position(|&byte| byte == ascii as u8).unwrap_or(len)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_utf8_floor(text: *const u8, len: usize, at: usize) -> usize {
    unsafe { valid_text(text, len) }.floor_char_boundary(at)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_utf8_ceil(text: *const u8, len: usize, at: usize) -> usize {
    unsafe { valid_text(text, len) }.ceil_char_boundary(at)
}

// The entry uses extended graphemes. The scalar editing primitives above
// remain available for callers that operate on individual code points.
#[cfg(inauguration_edit)]
#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_grapheme_floor(text: *const u8, len: usize, at: usize) -> usize {
    let text = unsafe { valid_text(text, len) };
    if at >= len { return len; }
    if at == 0 { return 0; }
    // CRLF is the only pair of ASCII scalars with no break between them.
    let bytes = text.as_bytes();
    if bytes[at - 1].is_ascii() && bytes[at].is_ascii() {
        return at - usize::from(bytes[at - 1] == b'\r' && bytes[at] == b'\n');
    }
    let at = text.floor_char_boundary(at);
    let mut cursor = unicode_segmentation::GraphemeCursor::new(at, len, true);
    if cursor.is_boundary(text, 0) == Ok(true) {
        at
    } else {
        cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
    }
}

#[cfg(inauguration_edit)]
#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_grapheme_next(text: *const u8, len: usize, at: usize) -> usize {
    let text = unsafe { valid_text(text, len) };
    if at >= len { return len; }
    let bytes = text.as_bytes();
    // An ASCII scalar can still be followed by a combining mark. Only
    // adjacent ASCII bytes guarantee a break, except inside CRLF.
    if bytes[at].is_ascii() && at + 1 < len && bytes[at + 1].is_ascii() {
        return at + 1 + usize::from(bytes[at] == b'\r' && bytes[at + 1] == b'\n');
    }
    let mut cursor = unicode_segmentation::GraphemeCursor::new(at, len, true);
    cursor.next_boundary(text, 0).ok().flatten().unwrap_or(len)
}

// The caller lends one whole grapheme, which can contain several scalars.
#[cfg(inauguration_edit)]
#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_grapheme_word(text: *const u8, len: usize) -> usize {
    usize::from(unsafe { valid_text(text, len) }.chars().any(|ch| ch.is_alphanumeric() || ch == '_'))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_utf16_len(text: *const u8, len: usize) -> usize {
    // Each leading byte contributes a unit, and four-byte scalars add a second.
    // The sum of 64 bytes fits in u8 even when every byte counts twice.
    unsafe { valid_text(text, len) }.as_bytes().chunks(64).map(|chunk| {
        chunk.iter().map(|&b| u8::from(b & 0xc0 != 0x80) + u8::from(b >= 0xf0)).sum::<u8>() as usize
    }).sum()
}
