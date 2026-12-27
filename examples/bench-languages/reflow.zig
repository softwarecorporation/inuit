// One glyph per cluster. ID zero denotes a space, never missing ink.
const Cluster = extern struct { id: u32, advance: f32 };

export fn zig_reflow(input: [*]const Cluster, count: usize, metrics: *const [3]f32, out: [*]u32) void {
    const height, const ascent, const room = metrics.*;
    const limit = room + 0.01;
    var longest: f32 = 0;
    var word: f32 = 0;
    for (input[0..count]) |c| {
        word = if (c.id == 0) 0 else word + c.advance;
        longest = @max(longest, word);
    }
    var first: usize = 0;
    var lines: u32 = 0;
    var widest: f32 = 0;
    var dst: usize = 4;
    while (first < count) {
        var end = first;
        var after_space = first;
        var pen: f32 = 0;
        while (end < count) {
            const c = input[end];
            const next = pen + c.advance;
            if (end > first and next > limit) {
                if (c.id == 0) end += 1 else if (after_space > first) end = after_space;
                break;
            }
            pen = next;
            end += 1;
            if (c.id == 0) after_space = end;
        }
        const baseline = @as(f32, @floatFromInt(lines)) * height + ascent;
        pen = 0;
        for (input[first..end]) |c| {
            if (c.id != 0) {
                out[dst] = c.id;
                out[dst + 1] = @bitCast(pen);
                out[dst + 2] = @bitCast(baseline);
                dst += 3;
            }
            pen += c.advance;
        }
        if (input[end - 1].id == 0) pen -= input[end - 1].advance;
        widest = @max(widest, pen);
        lines += 1;
        first = end;
    }
    out[0] = lines;
    out[1] = @bitCast(widest);
    out[2] = @bitCast(longest);
    out[3] = @bitCast(@as(f32, @floatFromInt(lines)) * height);
}
