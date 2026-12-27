// The caller supplies production device-space edges and integer pixel bounds.
const Edge = [4]f32;
export fn zig_mask(edges: [*]const Edge, count: usize, bounds: *const [4]isize, out: [*]u8) usize {
    const left, const top, const w, const h = bounds.*;
    const width: usize = @intCast(w);
    var active: [32]Edge = undefined;
    var hits: [16]f32 = undefined;
    var dirs: [16]i32 = undefined;
    var row: [64]f32 = undefined;
    for (0..@intCast(h)) |j| {
        @memset(row[0..width], 0);
        const base = @as(f32, @floatFromInt(top)) + @as(f32, @floatFromInt(j));
        var n: usize = 0;
        for (edges[0..count]) |e| {
            if (@min(e[1], e[3]) > base + 0.875 or @max(e[1], e[3]) <= base + 0.125) continue;
            if (n == active.len) return 0;
            active[n] = e;
            n += 1;
        }
        for (0..4) |scan| {
            const y = base + (@as(f32, @floatFromInt(scan)) + 0.5) * 0.25;
            var found: usize = 0;
            for (active[0..n]) |edge| {
                const x0, const y0, const x1, const y1 = edge;
                if (y < @min(y0, y1) or y >= @max(y0, y1)) continue;
                if (found == hits.len) return 0;
                const x = x0 + ((y - y0) / (y1 - y0)) * (x1 - x0);
                var at = found;
                while (at > 0 and hits[at - 1] > x) : (at -= 1) {
                    hits[at] = hits[at - 1];
                    dirs[at] = dirs[at - 1];
                }
                hits[at] = x;
                dirs[at] = if (y0 < y1) 1 else -1;
                found += 1;
            }
            var winding: i32 = 0;
            var start: f32 = 0;
            for (hits[0..found], dirs[0..found]) |hit, dir| {
                const x = hit - @as(f32, @floatFromInt(left));
                if (winding == 0) start = x;
                winding += dir;
                if (winding != 0) continue;
                var i: usize = @intFromFloat(@max(start, 0));
                while (i < width) : (i += 1) {
                    const p: f32 = @floatFromInt(i);
                    if (p >= x) break;
                    row[i] += (@min(p + 1, x) - @max(p, start)) * 0.25;
                }
            }
        }
        for (row[0..width], 0..) |v, i| out[j * width + i] = @intFromFloat(@min(1, @max(0, v)) * 255 + 0.5);
    }
    return width * @as(usize, @intCast(h));
}
