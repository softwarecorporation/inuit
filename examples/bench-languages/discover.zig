const mem = @import("std").mem;
const Record = @import("paint.zig").Record;
const Box = [4]u32;

fn extend(r: *const Record, box: *Box) void {
    const margin: f32 = if (r.op == 1) 0.5 else 0;
    const x, const y, const w, const h = r.rect;
    const cx, const cy, const cw, const ch = r.clip;
    const l = @floor(@max(x - margin, cx, 0));
    const t = @floor(@max(y - margin, cy, 0));
    const right = @ceil(@min(x + w + margin, cx + cw, 780));
    const bottom = @ceil(@min(y + h + margin, cy + ch, 1688));
    if (l < right and t < bottom) {
        box[0] = @min(box[0], @as(u32, @intFromFloat(l)));
        box[1] = @min(box[1], @as(u32, @intFromFloat(t)));
        box[2] = @max(box[2], @as(u32, @intFromFloat(right)));
        box[3] = @max(box[3], @as(u32, @intFromFloat(bottom)));
    }
}

export fn zig_discover(old: [*]const Record, n: usize, new: [*]const Record, m: usize, out: *Box) void {
    var box = Box{ 780, 1688, 0, 0 };
    for (0..@max(n, m)) |i| {
        if (i < n and i < m and mem.eql(u8, mem.asBytes(&old[i]), mem.asBytes(&new[i]))) continue;
        if (i < n) extend(&old[i], &box);
        if (i < m) extend(&new[i], &box);
    }
    out.* = if (box[2] == 0) @splat(0) else box;
}
