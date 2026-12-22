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

// The editing and masking APIs take valid UTF-8. The raw guest entry checks
// it with inuit_valid_utf8 before calling any of these operations.
unsafe fn valid_text<'a>(text: *const u8, len: usize) -> &'a str {
    if len == 0 {
        return "";
    }
    unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(text, len)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_utf8_floor(text: *const u8, len: usize, at: usize) -> usize {
    unsafe { valid_text(text, len) }.floor_char_boundary(at)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_utf8_ceil(text: *const u8, len: usize, at: usize) -> usize {
    unsafe { valid_text(text, len) }.ceil_char_boundary(at)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_utf16_len(text: *const u8, len: usize) -> usize {
    unsafe { valid_text(text, len) }.encode_utf16().count()
}
