//! The pairs of numbers of 32 bits on which the arithmetic of these numbers in
//! Inauguration is compared with the Rust.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-soft.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-soft-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure: its own `+`, `-`,
//! `*`, `/`, `max` and `min` on numbers of 32 bits give the expected bits, and
//! so does `sqrt` on each number of a pair.
//!
//! The pairs are every pair of twenty-eight numbers at the edges, every pair of
//! a smaller set that surrounds the smallest and the largest numbers with a
//! leading one and the two infinities, and, from a fixed seed, patterns of
//! bits, a number with one a few steps away of either sign, and numbers whose
//! powers of two lie within thirty of each other, where a difference can leave
//! little or a product can land on the smallest numbers.
//!
//! The sign and the payload of a NaN that an operation makes, or that it
//! carries through itself, are not fixed by IEEE 754, and the Rust gives
//! different bits for them on Arm and on x86_64. So, when `nan_results` is
//! false, an operation whose result is a NaN is left out. The Rust also does
//! not say which of a positive and a negative zero `max` and `min` give, so
//! those two are left out for a pair of zeros of different signs.

/// One pair of numbers, as their bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub left: u32,
    pub right: u32,
}

/// How many operations each pair is asked of: `+`, `-`, `*`, `/`, `max` and
/// `min` on the pair, and `sqrt` on each of its two numbers.
pub const OPERATIONS: usize = 8;

/// What the Rust gives for the five operations on a pair, or `None` for one
/// that is left out when `nan_results` is false.
pub fn answers(pair: &Pair, nan_results: bool) -> [Option<u32>; OPERATIONS] {
    let (left, right) = (f32::from_bits(pair.left), f32::from_bits(pair.right));
    let nan = |value: f32| value.is_nan() && !nan_results;
    let mixed_zeroes = (left == 0.0 && right == 0.0 && left.is_sign_negative() != right.is_sign_negative()) && !nan_results;
    [
        (!nan(left + right)).then(|| (left + right).to_bits()),
        (!nan(left - right)).then(|| (left - right).to_bits()),
        (!nan(left * right)).then(|| (left * right).to_bits()),
        (!nan(left / right)).then(|| (left / right).to_bits()),
        (!nan(left.max(right)) && !mixed_zeroes).then(|| left.max(right).to_bits()),
        (!nan(left.min(right)) && !mixed_zeroes).then(|| left.min(right).to_bits()),
        (!nan(left.sqrt())).then(|| left.sqrt().to_bits()),
        (!nan(right.sqrt())).then(|| right.sqrt().to_bits()),
    ]
}

/// The numbers at the edges.
const EDGES: [u32; 28] = [
    0x0000_0000,
    0x8000_0000,
    0x3f80_0000,
    0xbf80_0000,
    0x3f00_0000,
    0xbf00_0000,
    0x4020_0000,
    0xc020_0000,
    0x3dcc_cccd,
    0x3eff_ffff,
    0x4b00_0000,
    0x4b80_0000,
    0x0000_0001,
    0x8000_0001,
    0x0080_0000,
    0x7f7f_ffff,
    0xff7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0xffc0_0000,
    0x42c8_8000,
    0xc2c6_0000,
    0x4eff_ffff,
    0x4f00_0000,
    0xcf00_0000,
    0xcf00_0001,
    0x4b7f_ffff,
];

/// The powers of two around the smallest and the largest numbers with a leading
/// one and the two infinities.
const POWERS: [u32; 10] = [0, 1, 2, 125, 126, 127, 128, 253, 254, 255];

/// The digits that go with them.
const DIGITS: [u32; 6] = [0, 1, 2, 0x3f_ffff, 0x40_0000, 0x7f_ffff];

/// A source of numbers from a fixed seed.
struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn any(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// The number `by` steps from `bits`, which must be finite and not a NaN.
    fn steps(bits: u32, by: i64) -> u32 {
        let magnitude = u64::from(bits & 0x7fff_ffff);
        let moved = magnitude as i64 + by;
        if moved <= 0 || moved >= 0x007f_8000 {
            return bits;
        }
        (bits & 0x8000_0000) | moved as u32
    }
}

/// Gives the pairs to `visit` and says how many it gave. When `every` is above
/// 1, it gives one pair in `every` of those drawn from the seed, and every
/// other pair.
pub fn for_each(every: usize, mut visit: impl FnMut(&Pair)) -> usize {
    let mut pairs = 0;
    let mut give = |pair: &Pair| {
        visit(pair);
        pairs += 1;
    };
    for left in EDGES {
        for right in EDGES {
            give(&Pair { left, right });
        }
    }
    for power in POWERS {
        for sign in [0, 0x8000_0000] {
            for digits in DIGITS {
                let left = sign | (power << 23) | if digits == 0x7f_ffff { 0 } else { digits };
                for other_power in POWERS {
                    for other_sign in [0, 0x8000_0000] {
                        for other_digits in DIGITS {
                            let right = other_sign | (other_power << 23) | if other_digits == 0x7f_ffff { 0 } else { other_digits };
                            give(&Pair { left, right });
                        }
                    }
                }
            }
        }
    }
    let mut seed = Seed(0x517c_c1b7_2722_0a95);
    for seen in 0..5_000_000u64 {
        if seen % every as u64 != 0 {
            seed.next();
            continue;
        }
        let kind = seed.any(3);
        let left = seed.next() as u32;
        let right = if kind == 0 {
            seed.next() as u32
        } else {
            let near = Seed::steps(left, seed.any(7) as i64 - 3);
            if kind == 1 {
                near ^ 0x8000_0000
            } else {
                let power = (i64::from(near >> 23) + seed.any(61) as i64 - 30).clamp(0, 255) as u32;
                (near & 0x807f_ffff) | (power << 23)
            }
        };
        give(&Pair { left, right });
    }
    pairs
}
