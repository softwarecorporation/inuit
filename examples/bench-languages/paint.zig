const m = @import("math.zig");

pub const Record = extern struct {
    op: u32,
    color: u32,
    rect: [4]f32,
    clip: [4]f32,
    detail: [4]f32,
    extra: u32,
    border: f32,
};

fn blend(pixel: *u32, color: u32, strength: u32) void {
    const a = (color & 255) * strength / 255;
    if (a == 0) return;
    if (a == 255) {
        pixel.* = (color >> 8) | 0xff000000;
        return;
    }
    var result: u32 = 0xff000000;
    inline for (.{ 0, 8, 16 }) |shift| {
        const src = (color >> (shift + 8)) & 255;
        const dst = (pixel.* >> shift) & 255;
        result |= ((src * a + dst * (255 - a) + 127) / 255) << shift;
    }
    pixel.* = result;
}

fn edge(px: f32, py: f32, r: *const Record, inset: f32) u32 {
    const hw, const hh = .{ r.rect[2] * 0.5, r.rect[3] * 0.5 };
    const mx, const my = .{ r.rect[0] + hw, r.rect[1] + hh };
    const i: usize = if (px < mx) (if (py < my) 0 else 3) else (if (py < my) 1 else 2);
    const radius = @max(0, @min(r.detail[i], hw, hh));
    const dx = @abs(px - mx) - (hw - radius);
    const dy = @abs(py - my) - (hh - radius);
    const flat = @min(0, @max(dx, dy));
    const squared = @max(dx, 0) * @max(dx, 0) + @max(dy, 0) * @max(dy, 0);
    const whole = radius - 0.5 - inset - flat - 0.001;
    if (whole >= 0 and squared <= whole * whole) return 255;
    const empty = radius + 0.5 + 0.5 / 255.0 + 0.001 - inset - flat;
    if (squared >= empty * empty) return 0;
    return m.coverage(m.distance(px, py, r.rect, r.detail) + inset);
}

fn reach(radius: f32, inset: f32, cy: f32, centre: f32) f32 {
    const short = radius - inset - 0.5;
    const away = cy - centre;
    return short * short - away * away;
}

fn centreOf(p: usize) f32 {
    return @as(f32, @floatFromInt(p)) + 0.5;
}

fn solid(r: *const Record, px: usize, cy: f32, inset: f32) bool {
    const cx = centreOf(px);
    return cx >= r.clip[0] and cx < r.clip[0] + r.clip[2] and edge(cx, cy, r, inset) == 255;
}

export fn zig_paint(records: [*]const Record, count: usize, pixels: [*]u32, masks: [*]const u8, side: usize) void {
    for (records[0..count]) |*r| {
        if (r.op != 1 and r.op != 2) continue;
        const x, const y, const w, const h = r.rect;
        const cl, const ct, const cw, const ch = r.clip;
        const margin: f32 = if (r.op == 1) 0.5 else 0;
        const x0: usize = @intFromFloat(@min(780, @max(0, x - margin, cl)));
        const y0: usize = @intFromFloat(@min(1688, @max(0, y - margin, ct)));
        const x1: usize = @intFromFloat(@ceil(@max(0, @min(780, x + w + margin, cl + cw))));
        const y1: usize = @intFromFloat(@ceil(@max(0, @min(1688, y + h + margin, ct + ch))));
        if (x0 >= x1 or y0 >= y1) continue;
        if (r.op == 2) {
            const page = masks + r.extra * side * side;
            const dx = @as(isize, @intFromFloat(r.detail[0])) - @as(isize, @intFromFloat(x));
            const dy = @as(isize, @intFromFloat(r.detail[1])) - @as(isize, @intFromFloat(y));
            for (y0..y1) |py| {
                const cy = centreOf(py);
                const sy = dy + @as(isize, @intCast(py));
                if (cy < ct or cy >= ct + ch or sy < 0 or sy >= side) continue;
                const src = page + @as(usize, @intCast(sy)) * side;
                const row = pixels + py * 780;
                for (x0..x1) |px| {
                    const cx = centreOf(px);
                    const sx = dx + @as(isize, @intCast(px));
                    if (cx < cl or cx >= cl + cw or sx < 0 or sx >= side) continue;
                    const mask: u32 = src[@intCast(sx)];
                    if (mask == 0) continue;
                    // inuit-soft scales the mask by alpha before blend applies alpha again.
                    blend(&row[px], r.color, mask * (r.color & 255) / 255);
                }
            }
            continue;
        }
        const inset = @max(0, r.border);
        const d = r.detail;
        const widest = @max(0, d[0], d[1], d[2], d[3]);
        const limit = @max(0, @min(w, h) * 0.5);
        const radius = @min(widest, limit);
        for (y0..y1) |py| {
            const cy = centreOf(py);
            if (cy < ct or cy >= ct + ch) continue;
            const row = pixels + py * 780;
            const straight = cy >= y + radius and cy <= y + h - radius;
            const pad = if (straight) inset else @max(inset, widest);
            const left: usize = @intFromFloat(@ceil(@min(780, @max(0, x + pad, cl))));
            const right: usize = @intFromFloat(@max(0, @min(780, x + w - pad, cl + cw)));
            var start = x1;
            var end = x1;
            if ((r.color & 255) == 255 and right >= left + 8 and solid(r, left, cy, inset) and solid(r, right - 1, cy, inset)) {
                start = left;
                end = right;
                if (!straight) {
                    const upper = cy < y + h * 0.5;
                    const lr = @max(0, @min(limit, if (upper) d[0] else d[3]));
                    const rr = @max(0, @min(limit, if (upper) d[1] else d[2]));
                    const l = reach(lr, inset, cy, if (upper) y + lr else y + h - lr);
                    const b = reach(rr, inset, cy, if (upper) y + rr else y + h - rr);
                    if (l > 0) {
                        const at = @as(usize, @intFromFloat(@min(780, @max(0, @ceil(x + lr + m.sqrt(l)) + 1))));
                        if (at < start and solid(r, at, cy, inset)) start = at;
                    }
                    if (b > 0) {
                        const at = @as(usize, @intFromFloat(@min(780, @max(0, @floor(x + w - rr - m.sqrt(b)) - 1))));
                        if (at > end and solid(r, at - 1, cy, inset)) end = at;
                    }
                }
                const pixel = r.color >> 8 | 0xff000000;
                var pos = start;
                while (pos + 16 <= end) : (pos += 16) {
                    row[pos..][0..16].* = @as(@Vector(16, u32), @splat(pixel));
                }
                @memset(row[pos..end], pixel);
            }
            inline for (.{ x0, end }, .{ start, x1 }) |lo, hi| {
                for (lo..hi) |px| {
                    const cx = centreOf(px);
                    if (cx < cl or cx >= cl + cw) continue;
                    const fill = edge(cx, cy, r, 0);
                    if (fill == 0) continue;
                    const inner = if (inset > 0) edge(cx, cy, r, inset) else fill;
                    if (inner > 0) blend(&row[px], r.color, inner);
                    if (inner < fill) blend(&row[px], r.extra, fill - inner);
                }
            }
        }
    }
}
