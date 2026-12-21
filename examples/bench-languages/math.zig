pub fn sqrt(v: f32) f32 {
    if (!(v > 0)) return 0;
    const bits: u32 = @bitCast(v);
    var g: f32 = @bitCast((bits >> 1) +% 0x1fbd1df5);
    inline for (0..3) |_| g = (g + v / g) * 0.5;
    return g;
}

pub fn distance(px: f32, py: f32, rect: [4]f32, radii: [4]f32) f32 {
    const hw = rect[2] * 0.5;
    const hh = rect[3] * 0.5;
    const mx = rect[0] + hw;
    const my = rect[1] + hh;
    const corner: usize = if (px < mx) (if (py < my) @as(usize, 0) else 3) else (if (py < my) @as(usize, 1) else 2);
    const r = @max(0, @min(radii[corner], hw, hh));
    const a = @abs(px - mx) - (hw - r);
    const b = @abs(py - my) - (hh - r);
    const x = @max(a, 0);
    const y = @max(b, 0);
    return sqrt(x * x + y * y) + @min(@max(a, b), 0) - r;
}

pub fn coverage(d: f32) u32 {
    const v = (0.5 - d) * 255.0 + 0.5;
    if (v <= 0) return 0;
    if (v >= 255) return 255;
    return @intFromFloat(v);
}
