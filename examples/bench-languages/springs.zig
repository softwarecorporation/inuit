const math = @import("std").math;

const Segment = extern struct {
    value: f64,
    velocity: f64,
    target: f64,
    stiffness: f64,
    half_damping: f64,
    root_gap: f64,
    seconds: f64,
    since: f64,
};

// Match inuit-anim/src/math.rs, including the order of rounding in each series.
fn decay(x: f64) f64 {
    if (x >= 708.0) return 0.0;
    const ln2: f64 = math.ln2;
    const n: u64 = @intFromFloat(x / ln2 + 0.5);
    const r = @as(f64, @floatFromInt(n)) * ln2 - x;
    var sum: f64 = 1.0;
    inline for (0..13) |i| sum = 1.0 + r * sum / (13 - i);
    return @as(f64, @bitCast((1023 - n) << 52)) * sum;
}

fn sinCos(angle: f64) [2]f64 {
    const half_pi: f64 = math.pi / 2.0;
    const quadrant: u32 = @intFromFloat(angle / half_pi + 0.5);
    const x = angle - @as(f64, @floatFromInt(quadrant)) * half_pi;
    var sin: f64 = 1.0;
    var cos: f64 = 1.0;
    inline for (0..8) |i| {
        const n = 2 * (8 - i);
        sin = 1.0 - x * x * sin / (n * (n + 1));
        cos = 1.0 - x * x * cos / (n * (n - 1));
    }
    sin = x * sin;
    return switch (quadrant % 4) {
        0 => .{ sin, cos },
        1 => .{ cos, -sin },
        2 => .{ -sin, -cos },
        else => .{ -cos, sin },
    };
}

fn basis(segment: *const Segment, t: f64) [2]f64 {
    const a = segment.half_damping;
    const b = segment.root_gap;
    if (b == 0.0) {
        const e = decay(a * t);
        return .{ e, t * e };
    }
    if (segment.stiffness < a * a) {
        const z = b * t;
        if (z < 1e-4) {
            const e = decay(a * t);
            return .{ e * (1.0 + z * z / 2.0), e * t * (1.0 + z * z / 6.0) };
        }
        const slow = decay(segment.stiffness / (a + b) * t);
        const fast = decay((a + b) * t);
        return .{ (slow + fast) * 0.5, (slow - fast) * 0.5 / b };
    }
    const sin, const cos = sinCos(b * t);
    const e = decay(a * t);
    return .{ e * cos, e * sin / b };
}

fn sample(segment: *const Segment, time: f64) [2]u64 {
    if (!math.isFinite(time) or time < segment.since) @trap();
    if (time >= segment.since + segment.seconds or (segment.value == segment.target and segment.velocity == 0.0))
        return .{ @bitCast(segment.target), 0 };
    if (time == segment.since) return .{ @bitCast(segment.value), @bitCast(segment.velocity) };
    const c, const s = basis(segment, time - segment.since);
    const x = segment.value - segment.target;
    const v = segment.velocity;
    const d = segment.half_damping * s;
    const value = segment.target + (c + d) * x + s * v;
    const velocity = (c - d) * v - segment.stiffness * s * x;
    if (!math.isFinite(value) or !math.isFinite(velocity)) @trap();
    return .{ @bitCast(value), @bitCast(velocity) };
}

const Frame = [1000][2]u64;

export fn zig_springs(segments: *const [1000]Segment, times: [*]const f64, count: usize, out: [*]Frame) void {
    for (times[0..count], out[0..count]) |time, *frame| {
        for (segments, frame) |*segment, *pair| pair.* = sample(segment, time);
    }
}
