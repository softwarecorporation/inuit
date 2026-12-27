const m = @import("math.zig");
const painter = @import("paint.zig");
comptime {
    _ = @import("edit.zig");
    _ = @import("data.zig");
    _ = @import("springs.zig");
    _ = @import("layout.zig");
    _ = @import("mask.zig");
    _ = @import("discover.zig");
    _ = @import("reflow.zig");
    if (@sizeOf(painter.Record) != 64) @compileError("record layout");
}
const Point = extern struct { x: f32, y: f32, shape: u32 };
const Shape = extern struct { rect: [4]f32, radii: [4]f32 };
export fn zig_points(points: [*]const Point, count: usize, shapes: [*]const Shape, out: [*]u64) void {
    for (points[0..count], 0..) |p, i| {
        const s = shapes[p.shape];
        const d = m.distance(p.x, p.y, s.rect, s.radii);
        out[i] = (@as(u64, @as(u32, @bitCast(d))) << 32) | m.coverage(d);
    }
}
