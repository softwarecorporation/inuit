// Same parent-first companion nodes, viewport and text callback as layout.in.
const Node = extern struct {
    first: u32,
    end: u32,
    flags: u32,
    gap: f32,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,

    fn gaps(n: Node) f32 {
        return n.gap * @as(f32, @floatFromInt(n.end - n.first -| 1));
    }
};
const Rect = extern struct { x: f32, y: f32, w: f32, h: f32 };

// The production Inauguration solver takes one native word per f32 bit pattern.
const Share = extern struct {
    basis: usize,
    minimum: usize,
    factor: usize,

    fn weight(s: Share) f64 {
        return @as(f64, number(s.basis)) * number(s.factor);
    }
};

fn number(word: usize) f32 {
    return @bitCast(@as(u32, @truncate(word)));
}

export fn zig_shrink(view: [*]const f32, items: [*]Share, count: usize, out: [*]Rect, remainder: *usize) void {
    const children = items[0..count];
    const gap = view[2];
    var used: f32 = 0;
    for (children) |s| used += number(s.basis);
    var deficit = used - view[0] + gap * @as(f32, @floatFromInt(count - 1));
    if (deficit > 0.01) {
        while (true) {
            var total: f64 = 0;
            for (children) |s| total += s.weight();
            if (total == 0) break;
            const fraction = deficit / total;
            var frozen = false;
            for (children) |*s| {
                const available = number(s.basis) - number(s.minimum);
                if (s.factor != 0 and fraction * s.weight() >= available) {
                    deficit -= available;
                    s.basis = s.minimum;
                    s.factor = 0;
                    frozen = true;
                }
            }
            if (frozen) continue;
            for (children) |*s| {
                const less: f32 = @floatCast(fraction * s.weight());
                s.basis = @as(u32, @bitCast(number(s.basis) - less));
            }
            deficit = 0;
            break;
        }
        remainder.* = @as(u32, @bitCast(deficit));
    }
    out[0] = .{ .x = 0, .y = 0, .w = view[0], .h = view[1] };
    out[1] = out[0];
    var x: f32 = 0;
    for (children, 0..) |s, i| {
        const h = view[3 + i];
        const w = number(s.basis);
        out[2 + i] = .{ .x = x, .y = (view[1] - h) / 2, .w = w, .h = h };
        x += w + gap;
    }
}

const Measure = *const fn (*anyopaque, u64) callconv(.c) u64;
const row = 1;
const text = 2;
const spacer = 4;
const stretch = 8;
const center = 16;

fn size(measure: Measure, ctx: *anyopaque, index: usize, room: f32) [2]f32 {
    const bits = measure(ctx, (index << 32) | @as(u32, @bitCast(room)));
    return .{ @bitCast(@as(u32, @truncate(bits))), @bitCast(@as(u32, @truncate(bits >> 32))) };
}

export fn zig_layout(nodes: [*]const Node, count: usize, ctx: *anyopaque, measure: Measure, out: [*]Rect) void {
    out[0] = .{ .x = 0, .y = 0, .w = 780, .h = 1688 };
    // Resolve widths first. A row has one flexible spacer between its labels.
    for (nodes[0..count], 0..) |n, i| {
        const room = @max(0, out[i].w - (n.left + n.right));
        var used: f32 = 0;
        var flexible: ?usize = null;
        for (n.first..n.end) |j| {
            const child = nodes[j];
            var w = room;
            var h: f32 = 0;
            if (child.flags & text != 0) {
                const measured = size(measure, ctx, j, room);
                if (n.flags & stretch == 0) w = @min(room, measured[0]);
                h = if (n.flags & row != 0 and w != room) size(measure, ctx, j, w)[1] else measured[1];
            } else if (child.flags & spacer != 0) {
                flexible = j;
                w = 0;
            }
            out[j].w = w;
            out[j].h = h;
            used += w;
        }
        if (flexible) |j| out[j].w = @max(0, room - used - n.gaps());
    }

    // Stack measured heights from leaves to root, then place children forward.
    var index = count;
    while (index > 1) {
        index -= 1;
        const n = nodes[index];
        if (n.first == n.end) continue;
        var h: f32 = 0;
        for (out[n.first..n.end]) |r| h = if (n.flags & row != 0) @max(h, r.h) else h + r.h;
        if (n.flags & row == 0) h += n.gaps();
        out[index].h = h + (n.top + n.bottom);
    }
    out[nodes[0].first].h = out[0].h;
    for (nodes[0..count], 0..) |n, i| {
        const x = out[i].x + n.left;
        const y = out[i].y + n.top;
        const height = out[i].h - (n.top + n.bottom);
        var cursor: f32 = 0;
        for (out[n.first..n.end]) |*r| {
            if (n.flags & row != 0) {
                r.x = x + cursor;
                r.y = if (n.flags & center != 0) y + (height - r.h) / 2 else y;
                cursor += r.w + n.gap;
            } else {
                r.x = x;
                r.y = y + cursor;
                cursor += r.h + n.gap;
            }
        }
    }
}
