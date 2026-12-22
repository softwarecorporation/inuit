//! The cases on which the arithmetic of the springs in Inauguration is compared
//! with the Rust, and what the Rust gives for each of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-spring.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-spring-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure: the three functions
//! of `src/math.rs` and the arithmetic of `Spring::basis` and `Slot::sample`
//! are written out here as they are there, since they are private.
//!
//! The numbers come from the edges and from patterns of bits from a fixed seed.
//! The Rust does not say which NaN an operation makes, so a NaN in a result is
//! compared as a NaN.

use core::f64::consts::{FRAC_PI_2, LN_2};

/// One number: its bits.
pub type Bits = u64;

/// What a call gives: the bits of two numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given(pub [Bits; 2]);

/// True when two numbers are the same, a NaN being the same as any NaN.
#[allow(dead_code)]
pub fn same(first: f64, second: f64) -> bool {
    first.to_bits() == second.to_bits() || (first.is_nan() && second.is_nan())
}

/// True when what a call gave is what the Rust gives.
#[allow(dead_code)]
pub fn same_given(given: [f64; 2], expected: Given) -> bool {
    same(given[0], f64::from_bits(expected.0[0])) && same(given[1], f64::from_bits(expected.0[1]))
}

/// The square root of a number of zero or more, as `sqrt` does in the Rust.
pub fn sqrt(x: f64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    // Halving the biased exponent gives Newton's method a close first guess.
    let mut y = f64::from_bits((x.to_bits() >> 1) + (1023 << 51));
    for _ in 0..5 {
        y = (y + x / y) * 0.5;
    }
    y
}

/// exp(-x) for nonnegative x, as `decay` does in the Rust.
pub fn decay(x: f64) -> f64 {
    if x >= 708.0 {
        return 0.0;
    }
    // Strip off a power of two so the series sees at most half of ln(2).
    let n = (x / LN_2 + 0.5) as u64;
    let r = n as f64 * LN_2 - x;
    let mut sum = 1.0;
    for i in (1..=13).rev() {
        sum = 1.0 + r * sum / i as f64;
    }
    f64::from_bits((1023 - n) << 52) * sum
}

/// The sine and the cosine of a number, as `sin_cos` does in the Rust.
pub fn sin_cos(angle: f64) -> (f64, f64) {
    // Reduce to the nearest quadrant. Both series then need only |x| <= pi/4.
    let quadrant = (angle / FRAC_PI_2 + 0.5) as u32;
    let x = angle - quadrant as f64 * FRAC_PI_2;
    let mut sin = 1.0;
    let mut cos = 1.0;
    for i in (1..=8).rev() {
        let n = 2 * i;
        sin = 1.0 - x * x * sin / (n * (n + 1)) as f64;
        cos = 1.0 - x * x * cos / (n * (n - 1)) as f64;
    }
    let sin = x * sin;
    match quadrant % 4 {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// The two functions a spring is made of at `t` seconds after it was set, as
/// `Spring::basis` does in the Rust.
pub fn basis(stiffness: f64, half_damping: f64, root_gap: f64, t: f64) -> (f64, f64) {
    let a = half_damping;
    let b = root_gap;
    if b == 0.0 {
        let e = decay(a * t);
        (e, t * e)
    } else if stiffness < a * a {
        // Near a repeated root, subtracting two nearly equal exponentials
        // loses the velocity term. Use the series for sinh(bt)/b there.
        let z = b * t;
        if z < 1e-4 {
            let e = decay(a * t);
            return (e * (1.0 + z * z / 2.0), e * t * (1.0 + z * z / 6.0));
        }
        let slow = decay(stiffness / (a + b) * t);
        let fast = decay((a + b) * t);
        ((slow + fast) * 0.5, (slow - fast) * 0.5 / b)
    } else {
        let (sin, cos) = sin_cos(b * t);
        let e = decay(a * t);
        (e * cos, e * sin / b)
    }
}

/// The value and the velocity of a spring `t` seconds after it was set, as the
/// arithmetic of `Slot::sample` does in the Rust.
pub fn value(start_value: f64, start_velocity: f64, target: f64, stiffness: f64, half_damping: f64, root_gap: f64, t: f64) -> (f64, f64) {
    let (c, s) = basis(stiffness, half_damping, root_gap, t);
    let x = start_value - target;
    let v = start_velocity;
    let d = half_damping * s;
    let value = target + (c + d) * x + s * v;
    let velocity = (c - d) * v - stiffness * s * x;
    (value, velocity)
}

/// One call of one of the functions, as the bits of its numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// A number.
    Sqrt(Bits),
    /// A number.
    Decay(Bits),
    /// A number.
    SinCos(Bits),
    /// The stiffness, half the damping, the gap between the roots and the time.
    Basis([Bits; 4]),
    /// Where the spring started, its value and velocity, the target, the three of the spring and the time.
    Value([Bits; 7]),
}

/// The numbers at their edges.
pub const EDGES: [Bits; 20] = [
    0,
    1,
    1 << 63,
    0x3ff0_0000_0000_0000,
    0xbff0_0000_0000_0000,
    0x3fe0_0000_0000_0000,
    0x0010_0000_0000_0000,
    0x0000_0000_0000_0001,
    0x4086_2000_0000_0000,
    0x4086_1fff_ffff_ffff,
    0x7ff0_0000_0000_0000,
    0xfff0_0000_0000_0000,
    0x7ff8_0000_0000_0000,
    0x3ff9_21fb_5444_2d18,
    0x3f1a_36e2_eb1c_432d,
    0x4059_0000_0000_0000,
    0x4008_0000_0000_0000,
    0x3fd4_0000_0000_0000,
    0x4024_0000_0000_0000,
    0xc024_0000_0000_0000,
];

/// What the Rust gives for one call.
pub fn answer(ask: Ask) -> Given {
    let f = f64::from_bits;
    match ask {
        Ask::Sqrt(bits) => Given([sqrt(f(bits)).to_bits(), 0]),
        Ask::Decay(bits) => Given([decay(f(bits)).to_bits(), 0]),
        Ask::SinCos(bits) => {
            let (sin, cos) = sin_cos(f(bits));
            Given([sin.to_bits(), cos.to_bits()])
        }
        Ask::Basis([stiffness, half_damping, root_gap, t]) => {
            let (first, second) = basis(f(stiffness), f(half_damping), f(root_gap), f(t));
            Given([first.to_bits(), second.to_bits()])
        }
        Ask::Value([start_value, start_velocity, target, stiffness, half_damping, root_gap, t]) => {
            let (first, second) = value(f(start_value), f(start_velocity), f(target), f(stiffness), f(half_damping), f(root_gap), f(t));
            Given([first.to_bits(), second.to_bits()])
        }
    }
}

/// A xorshift64 generator. Every run starts from the same seed.
struct Gen(u64);

impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number from the edges in one case in three, and otherwise a pattern of bits.
    fn number(&mut self) -> Bits {
        if self.next() % 3 == 0 {
            EDGES[(self.next() % 20) as usize]
        } else {
            self.next()
        }
    }

    /// A small positive number, as the constants of a spring are.
    fn small(&mut self) -> Bits {
        if self.next() % 4 == 0 {
            EDGES[(self.next() % 20) as usize]
        } else {
            (self.next() % 0x0010_0000_0000_0000) | 0x3f80_0000_0000_0000
        }
    }
}

/// Gives the cases to `visit` and says how many it gave. When `every` is above
/// 1, it gives one case in `every` of those drawn from the seed, and every
/// other case.
pub fn for_each(every: usize, mut visit: impl FnMut(Ask)) -> usize {
    assert!(every > 0, "a test reads at least one case in one");
    let mut given = 0;
    for bits in EDGES {
        visit(Ask::Sqrt(bits));
        visit(Ask::Decay(bits));
        visit(Ask::SinCos(bits));
        given += 3;
    }
    // Springs that a program can ask for, at times from nothing to long after they rest.
    for stiffness in [4.0f64, 100.0, 0.5, 1e4] {
        for damping in [0.0f64, 1.0, 10.0, 40.0] {
            let a = damping * 0.5;
            let delta = stiffness - a * a;
            let gap = sqrt(delta.abs());
            for t in [0.0f64, 1e-6, 0.01, 0.25, 1.0, 16.0] {
                visit(Ask::Basis([stiffness.to_bits(), a.to_bits(), gap.to_bits(), t.to_bits()]));
                given += 1;
            }
        }
    }
    let mut random = Gen(0x517c_c1b7_2722_0a95);
    for seen in 0..300_000u64 {
        let ask = match seen % 5 {
            0 => Ask::Sqrt(random.number()),
            1 => Ask::Decay(random.number()),
            2 => Ask::SinCos(random.number()),
            3 => Ask::Basis([random.small(), random.small(), random.small(), random.number()]),
            _ => Ask::Value([random.number(), random.number(), random.number(), random.small(), random.small(), random.small(), random.number()]),
        };
        // Sample whole groups. Every fortieth index alone selects only sqrt.
        if (seen / 5) % every as u64 != 0 {
            continue;
        }
        visit(ask);
        given += 1;
    }
    given
}
