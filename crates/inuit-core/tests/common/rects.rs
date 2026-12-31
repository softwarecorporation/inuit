//! The cases on which the arithmetic of rectangles and of rounding in
//! Inauguration is compared with the Rust, and what the Rust gives for each of
//! them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-math.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-math-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure: its own arithmetic on
//! numbers of 32 bits gives the expected bits.
//!
//! Every function is asked with every one of a set of numbers at the edges,
//! two and three at a time where the function takes them, and then with
//! about fifteen million patterns of bits from a fixed seed. The numbers at the edges
//! are zero of both signs, one, a half, a quarter, a tenth, the numbers around
//! which rounding to a whole number or to 32 bits changes its mind, the
//! smallest and the largest numbers, the two infinities and numbers that are
//! not numbers.
//!
//! One kind of case is left out. The Rust does not promise which of a positive
//! and a negative zero `max` and `min` give, so two rectangles are not compared
//! when a zero of one sign meets a zero of the other sign at an edge.
//!
//! One kind of case is compared on one side only. The sign and the payload of
//! a NaN that an operation makes, or that it carries through itself, are not
//! fixed by IEEE 754, and the Rust gives different bits for them on Arm and on
//! x86_64: an infinity divided by an infinity gives `0x7fc00000` on the one and
//! `0xffc00000` on the other. So a case whose result is a NaN that was made is
//! compared only where the Rust and the port run on the same kind of machine.
//! A NaN that `clamp` hands back as it is is compared everywhere.

use inuit_core::math::{Rect, ceil, clamp, floor, round, sqrt};

/// One call of one of the twelve functions.
#[derive(Clone, Copy, Debug)]
pub enum Ask {
    /// A value is clamped between two others.
    Clamp([u32; 3]),
    Floor(u32),
    Ceil(u32),
    Round(u32),
    Sqrt(u32),
    /// The edge on the right of a rectangle.
    Right([u32; 2]),
    /// The edge at the bottom of a rectangle.
    Bottom([u32; 2]),
    /// Whether a rectangle has no area.
    Empty([u32; 2]),
    /// Whether a point is inside a rectangle: its corner, its size and the point.
    Contains([u32; 6]),
    /// The part two rectangles share: the corner and size of each.
    Meet([u32; 8]),
    /// A rectangle grown on every side: its corner, its size and the two amounts.
    Inflate([u32; 6]),
    /// A rectangle and its parent's measured and final device origins.
    Device([u32; 8]),
}

impl Ask {
    /// The 32 bits of every number the call takes.
    // Read by the test of the guest alone.
    #[allow(dead_code)]
    pub fn inputs(&self) -> &[u32] {
        match self {
            Ask::Clamp(values) => values,
            Ask::Floor(value) | Ask::Ceil(value) | Ask::Round(value) | Ask::Sqrt(value) => std::slice::from_ref(value),
            Ask::Right(values) | Ask::Bottom(values) | Ask::Empty(values) => values,
            Ask::Contains(values) | Ask::Inflate(values) => values,
            Ask::Meet(values) | Ask::Device(values) => values,
        }
    }
}

/// One call, and what the Rust gives for it.
#[derive(Clone, Debug)]
pub struct Case {
    /// The call.
    pub ask: Ask,
    /// The 32 bits of each result, in order: one number; 0 or 1 for a yes or a
    /// no; for two rectangles that meet a 1 and then four numbers; and four
    /// numbers for a rectangle grown.
    pub expected: Vec<u32>,
}

/// True when `a` and `b` are a zero of each sign, between which the Rust does
/// not say which is the larger or the smaller.
fn mixed_zeroes(a: f32, b: f32) -> bool {
    a == 0.0 && b == 0.0 && a.is_sign_negative() != b.is_sign_negative()
}

/// What the Rust gives for one call, or `None` for a call it leaves out: one
/// where a zero of each sign meets at an edge, or one whose result is a NaN
/// that was made when NaNs made are not compared.
fn answer(ask: Ask, nan_results: bool) -> Option<Case> {
    let f = f32::from_bits;
    let expected = match ask {
        Ask::Clamp([value, low, high]) => vec![clamp(f(value), f(low), f(high)).to_bits()],
        Ask::Floor(value) => vec![floor(f(value)).to_bits()],
        Ask::Ceil(value) => vec![ceil(f(value)).to_bits()],
        Ask::Round(value) => vec![round(f(value)).to_bits()],
        Ask::Sqrt(value) => vec![sqrt(f(value)).to_bits()],
        Ask::Right([x, w]) => vec![Rect::new(f(x), 0.0, f(w), 0.0).right().to_bits()],
        Ask::Bottom([y, h]) => vec![Rect::new(0.0, f(y), 0.0, f(h)).bottom().to_bits()],
        Ask::Empty([w, h]) => vec![u32::from(Rect::new(0.0, 0.0, f(w), f(h)).is_empty())],
        Ask::Contains([x, y, w, h, px, py]) => vec![u32::from(Rect::new(f(x), f(y), f(w), f(h)).contains(f(px), f(py)))],
        Ask::Meet([x, y, w, h, other_x, other_y, other_w, other_h]) => {
            let first = Rect::new(f(x), f(y), f(w), f(h));
            let second = Rect::new(f(other_x), f(other_y), f(other_w), f(other_h));
            for (a, b) in [(first.x, second.x), (first.y, second.y), (first.right(), second.right()), (first.bottom(), second.bottom())] {
                if mixed_zeroes(a, b) {
                    return None;
                }
            }
            match first.intersect(second) {
                Some(part) => vec![1, part.x.to_bits(), part.y.to_bits(), part.w.to_bits(), part.h.to_bits()],
                None => vec![0],
            }
        }
        Ask::Inflate([x, y, w, h, dx, dy]) => {
            let grown = Rect::new(f(x), f(y), f(w), f(h)).inflated(f(dx), f(dy));
            vec![grown.x.to_bits(), grown.y.to_bits(), grown.w.to_bits(), grown.h.to_bits()]
        }
        Ask::Device(values) => {
            let [x, y, w, h, px, py, left, top] = values.map(f);
            [left + (x - px).round(), top + (y - py).round(),
                (x + w).round() - x.round(), (y + h).round() - y.round()].map(f32::to_bits).to_vec()
        }
    };
    let made_nan = expected.iter().any(|bits| bits & 0x7f80_0000 == 0x7f80_0000 && bits & 0x007f_ffff != 0);
    if made_nan && !nan_results && !matches!(ask, Ask::Clamp(_)) {
        return None;
    }
    Some(Case { ask, expected })
}

/// The numbers at the edges, as their bits.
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

/// A source of numbers from a fixed seed.
struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A pattern of 32 bits.
    fn bits(&mut self) -> u32 {
        self.next() as u32
    }

    /// One of the numbers at the edges, or a pattern of bits.
    fn edge_or_bits(&mut self) -> u32 {
        if self.next() % 3 == 0 {
            EDGES[(self.next() % EDGES.len() as u64) as usize]
        } else {
            self.bits()
        }
    }
}

/// Every pair of different places among `n`.
fn pairs(n: usize) -> Vec<(usize, usize)> {
    (0..n).flat_map(|a| (a + 1..n).map(move |b| (a, b))).collect()
}

/// Calls `visit` with the cases and says how many it gave. When `every` is
/// above 1, it gives one case in `every` of those drawn from the seed and every
/// other case. When `nan_results` is false, a case whose result is a NaN that
/// was made is left out, for a comparison across two kinds of machine.
pub fn for_each(every: usize, nan_results: bool, mut visit: impl FnMut(&Case)) -> usize {
    assert!(every > 0, "a test reads at least one case in one");
    let mut cases = 0;
    let mut seen = 0;
    fn ask(visit: &mut dyn FnMut(&Case), cases: &mut usize, seen: &mut usize, every: usize, nan_results: bool, ask: Ask) {
        if let Some(case) = answer(ask, nan_results) {
            if *seen % every == 0 {
                visit(&case);
                *cases += 1;
            }
            *seen += 1;
        }
    }

    // Check both implementations against explicit answers, even when they agree.
    for (value, down, up, nearest) in [
        (0.5f32.next_down(), 0., 1., 0.),
        (0.5, 0., 1., 1.),
        (0.5f32.next_up(), 0., 1., 1.),
        (8_388_607.5, 8_388_607., 8_388_608., 8_388_608.),
        (8_388_609., 8_388_609., 8_388_609., 8_388_609.),
        (4_294_967_296., 4_294_967_296., 4_294_967_296., 4_294_967_296.),
        (f32::MAX, f32::MAX, f32::MAX, f32::MAX),
    ] {
        for (x, lo, hi, near) in [(value, down, up, nearest), (-value, -up, -down, -nearest)] {
            let bits = x.to_bits();
            for (ask, actual, expected) in [
                (Ask::Floor(bits), floor(x), lo),
                (Ask::Ceil(bits), ceil(x), hi),
                (Ask::Round(bits), round(x), near),
            ] {
                assert_eq!(actual.to_bits(), expected.to_bits(), "{ask:?}");
                visit(&Case { ask, expected: vec![expected.to_bits()] });
                cases += 1;
            }
        }
    }
    for value in EDGES {
        for single in [Ask::Floor, Ask::Ceil, Ask::Round, Ask::Sqrt] {
            ask(&mut visit, &mut cases, &mut seen, 1, nan_results, single(value));
        }
    }
    for [a, b] in EDGES.iter().flat_map(|a| EDGES.map(|b| [*a, b])) {
        ask(&mut visit, &mut cases, &mut seen, 1, nan_results, Ask::Right([a, b]));
        ask(&mut visit, &mut cases, &mut seen, 1, nan_results, Ask::Bottom([a, b]));
        ask(&mut visit, &mut cases, &mut seen, 1, nan_results, Ask::Empty([a, b]));
    }
    for values in EDGES.iter().flat_map(|a| EDGES.iter().flat_map(|b| EDGES.map(|c| [*a, *b, c]))) {
        ask(&mut visit, &mut cases, &mut seen, 1, nan_results, Ask::Clamp(values));
    }

    // Every pair of places in a call, with the others as they are in a
    // rectangle of the size of a unit at the origin.
    let places = |n: usize| pairs(n);
    for (a, b) in places(6) {
        for [x, y] in EDGES.iter().flat_map(|p| EDGES.map(|q| [*p, q])) {
            let mut values = [0, 0, 0x3f80_0000, 0x3f80_0000, 0x3f00_0000, 0x3f00_0000];
            values[a] = x;
            values[b] = y;
            ask(&mut visit, &mut cases, &mut seen, 1, nan_results, Ask::Contains(values));
            let mut grown = [0, 0, 0x3f80_0000, 0x3f80_0000, 0x3f00_0000, 0x3f00_0000];
            grown[a] = x;
            grown[b] = y;
            ask(&mut visit, &mut cases, &mut seen, 1, nan_results, Ask::Inflate(grown));
        }
    }
    for (a, b) in places(8) {
        for [x, y] in EDGES.iter().flat_map(|p| EDGES.map(|q| [*p, q])) {
            let mut values = [0, 0, 0x3f80_0000, 0x3f80_0000, 0x3f00_0000, 0x3f00_0000, 0x3f80_0000, 0x3f80_0000];
            values[a] = x;
            values[b] = y;
            ask(&mut visit, &mut cases, &mut seen, 1, nan_results, Ask::Meet(values));
        }
    }

    // Rounding a child offset is different from rounding its screen position.
    // Keep negative scroll offsets and both neighbors of the half-pixel tie.
    let steps = [0_f32, 0.5_f32.next_down(), 0.5, 0.5_f32.next_up(), 6.25, 7.8125, 262.5, 8_388_608.];
    for x in steps {
        for y in steps {
            for (px, py, left, top) in [(0., 0., 0., 0.), (6.25, -9.75, 7., -9.), (-1.5, 262.5, -2., 263.)] {
                let values = [x, -y, 25.625, 11.25, px, py, left, top];
                ask(&mut visit, &mut cases, &mut seen, 1, nan_results, Ask::Device(values.map(f32::to_bits)));
            }
        }
    }

    // Patterns of bits from the seed, and mixes of them with the numbers at the
    // edges.
    let mut seed = Seed(0x517c_c1b7_2722_0a95);
    for _ in 0..2_000_000 {
        let value = seed.bits();
        for single in [Ask::Floor, Ask::Ceil, Ask::Round, Ask::Sqrt] {
            ask(&mut visit, &mut cases, &mut seen, every, nan_results, single(value));
        }
    }
    for _ in 0..1_500_000 {
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Clamp([seed.bits(), seed.bits(), seed.bits()]));
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Meet([seed.bits(), seed.bits(), seed.bits(), seed.bits(), seed.bits(), seed.bits(), seed.bits(), seed.bits()]));
    }
    for _ in 0..750_000 {
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Right([seed.bits(), seed.bits()]));
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Bottom([seed.bits(), seed.bits()]));
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Empty([seed.bits(), seed.bits()]));
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Contains([seed.bits(), seed.bits(), seed.bits(), seed.bits(), seed.bits(), seed.bits()]));
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Inflate([seed.bits(), seed.bits(), seed.bits(), seed.bits(), seed.bits(), seed.bits()]));
    }
    // The numbers at the edges mixed with patterns of bits, where a rectangle
    // ends exactly on an edge of another and where it does not.
    for _ in 0..300_000 {
        let mix = |seed: &mut Seed| {
            let mut values = [0; 8];
            for value in &mut values {
                *value = seed.edge_or_bits();
            }
            values
        };
        let values = mix(&mut seed);
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Meet(values));
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Contains([values[0], values[1], values[2], values[3], values[4], values[5]]));
        ask(&mut visit, &mut cases, &mut seen, every, nan_results, Ask::Inflate([values[0], values[1], values[2], values[3], values[4], values[5]]));
    }
    cases
}
