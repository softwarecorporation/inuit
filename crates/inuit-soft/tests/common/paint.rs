//! The cases on which the distance of a point from the edge of a rounded
//! rectangle and the coverage of a pixel in Inauguration are compared with the
//! Rust: `distance` and `coverage` of this crate.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-paint.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-paint-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure.
//!
//! A length comes as the bits of a number of 32 bits and a rectangle or four
//! radii as four of them. The numbers are twenty-eight at the edges, points on
//! a small grid with rectangles and radii on a small set, and patterns of bits
//! from a fixed seed. The Rust does not say which of a positive and a negative
//! zero `max` and `min` give, so for the guest a case is left out when zeros of
//! different signs are among its numbers; on this Mac every case is compared.

use inuit_soft::{coverage, distance};

/// One call.
#[derive(Clone, Debug)]
pub enum Ask {
    /// A point, a rectangle and the radius of each corner.
    Distance(u32, u32, [u32; 4], [u32; 4]),
    /// A distance from the edge.
    Coverage(u32),
}

/// What the Rust gives for one call: the bits of a distance, or a count.
pub fn answer(ask: &Ask) -> u64 {
    match ask {
        Ask::Distance(px, py, rect, radii) => u64::from(distance(f32::from_bits(*px), f32::from_bits(*py), rect.map(f32::from_bits), radii.map(f32::from_bits)).to_bits()),
        Ask::Coverage(d) => u64::from(coverage(f32::from_bits(*d))),
    }
}

/// Every number a case is made of, as its bits.
// Read by the test of the guest alone.
#[allow(dead_code)]
pub fn numbers(ask: &Ask) -> Vec<u32> {
    match ask {
        Ask::Distance(px, py, rect, radii) => vec![*px, *py, rect[0], rect[1], rect[2], rect[3], radii[0], radii[1], radii[2], radii[3]],
        Ask::Coverage(d) => vec![*d],
    }
}

/// True when a case can be compared on two kinds of machine: no two of its
/// numbers are zeros of different signs, since the Rust does not say which of
/// them `max` and `min` give.
// Read by the test of the guest alone.
#[allow(dead_code)]
pub fn same_on_every_machine(ask: &Ask) -> bool {
    let zeros = |sign: u32| numbers(ask).iter().filter(|bits| *bits & 0x7fff_ffff == 0 && **bits >> 31 == sign).count();
    !(zeros(0) > 0 && zeros(1) > 0)
}

/// The numbers at the edges.
const EDGES: [u32; 28] = [
    0x0000_0000, 0x8000_0000, 0x3f80_0000, 0xbf80_0000, 0x3f00_0000, 0xbf00_0000, 0x4020_0000, 0xc020_0000, 0x3dcc_cccd,
    0x3eff_ffff, 0x4b00_0000, 0x4b80_0000, 0x0000_0001, 0x8000_0001, 0x0080_0000, 0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000,
    0xff80_0000, 0x7fc0_0000, 0xffc0_0000, 0x42c8_8000, 0xc2c6_0000, 0x4eff_ffff, 0x4f00_0000, 0xcf00_0000, 0xcf00_0001,
    0x4b7f_ffff,
];

/// A xorshift64 generator. Every run starts from the same seed.
struct Gen(u64);

impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Gives the cases to `visit` and says how many it gave. When `every` is above
/// 1, it gives one case in `every` of those drawn from the seed, and every
/// other case.
pub fn for_each(every: usize, mut visit: impl FnMut(&Ask)) -> usize {
    let mut random = Gen(0x517c_c1b7_2722_0a95);
    let mut given = 0;
    for d in EDGES {
        visit(&Ask::Coverage(d));
        given += 1;
    }
    // Isolate one axis where squaring the distance loses precision or overflows.
    for side in [0x1e80_0001, 0x1fff_ffff, 0x2000_0000, 0x5f7f_ffff, 0x5f80_0000] {
        visit(&Ask::Distance(side, 0, [0; 4], [0; 4]));
        visit(&Ask::Distance(0, side, [0; 4], [0; 4]));
        given += 2;
    }
    // The exact f32 transition can lie several ulps away from the real-number
    // half step. Check both adjacent inputs and the ideal step's neighbours.
    for level in 1..=255 {
        let (mut lo, mut hi) = (-0.5f32, 0.5f32);
        while lo.next_up() < hi {
            let mid = (lo + hi) * 0.5;
            if coverage(mid) >= level { lo = mid; } else { hi = mid; }
        }
        assert_eq!((coverage(lo), coverage(hi)), (level, level - 1));
        let tie = ((128.0 - f64::from(level)) / 255.0) as f32;
        for d in [lo, hi, tie.next_down(), tie, tie.next_up()] {
            visit(&Ask::Coverage(d.to_bits()));
            given += 1;
        }
        // A point on a 3:4:5 ray from the top-left corner's centre.
        let x = 8.0 - (8.0 + tie) * 0.6;
        let y = 8.0 - (8.0 + tie) * 0.8;
        let rect = [0., 0., 32., 24.];
        let radii = [8., 3., 7., 2.];
        for px in [x.next_down(), x, x.next_up()] {
            visit(&Ask::Distance(px.to_bits(), y.to_bits(), rect.map(f32::to_bits), radii.map(f32::to_bits)));
            visit(&Ask::Coverage(distance(px, y, rect, radii).to_bits()));
            given += 2;
        }
    }
    // A grid of points with rectangles and radii on a small set.
    let places = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0xc0a0_0000, 0x4120_0000, 0xbf00_0000];
    let sizes = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0x4100_0000, 0x41a0_0000, 0xc0a0_0000];
    let radii = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0x4040_0000, 0x42c6_0000, 0xc000_0000, 0x3f00_0000];
    let points = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0xbf80_0000, 0x4040_0000, 0xc0a0_0000, 0x4120_0000, 0xc120_0000];
    for x in places {
        for y in places {
            for w in sizes {
                for h in sizes {
                    for px in points {
                        for py in points {
                            for first in radii {
                                // So many points would make a long file: one in
                                // `every` is given, with the other radii drawn.
                                if random.below(every as u64) != 0 {
                                    random.next();
                                    continue;
                                }
                                let other = radii[random.below(7) as usize];
                                let corner = radii[random.below(7) as usize];
                                visit(&Ask::Distance(px, py, [x, y, w, h], [first, other, corner, other]));
                                given += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    for seen in 0..3_000_000u64 {
        if seen % every as u64 != 0 {
            random.next();
            continue;
        }
        let pattern = |random: &mut Gen| if random.below(3) == 0 { EDGES[random.below(28) as usize] } else { random.next() as u32 };
        let rect = [pattern(&mut random), pattern(&mut random), pattern(&mut random), pattern(&mut random)];
        let radii = [pattern(&mut random), pattern(&mut random), pattern(&mut random), pattern(&mut random)];
        visit(&Ask::Distance(pattern(&mut random), pattern(&mut random), rect, radii));
        visit(&Ask::Coverage(pattern(&mut random)));
        given += 2;
    }
    given
}
