fn before(text: []const u8, caret: usize) usize {
    var pos = caret - 1;
    while ((text[pos] & 0xc0) == 0x80) pos -= 1;
    return pos;
}

fn after(text: []const u8, caret: usize) usize {
    var pos = caret + 1;
    while (pos < text.len and (text[pos] & 0xc0) == 0x80) pos += 1;
    return pos;
}

fn replace(text: []const u8, start: usize, end: usize, inserted: []const u8, out: []u8) usize {
    const caret = start + inserted.len;
    @memcpy(out[0..start], text[0..start]);
    @memcpy(out[start..caret], inserted);
    @memcpy(out[caret..], text[end..]);
    return caret;
}

export fn zig_edit(text: *const [5]u8, inserted: *const [5]u8, out: *[20]u8) void {
    const first = out[0..7];
    const second = out[7..12];
    var caret = replace(text, 1, 4, inserted, first);
    out[14] = @intCast(caret);
    caret = before(first, caret);
    out[15] = @intCast(caret);
    caret = before(first, caret);
    out[16] = @intCast(caret);
    caret = after(first, caret);
    out[17] = @intCast(caret);
    caret = replace(first, before(first, caret), caret, "", second);
    out[18] = @intCast(caret);
    caret = replace(second, caret, after(second, caret), "", out[12..14]);
    out[19] = @intCast(caret);
}
