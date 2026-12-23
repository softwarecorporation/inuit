//! The cases on which the arithmetic that reads a number of JSON in
//! Inauguration is compared with the Rust, and what the Rust gives for each.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-number.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-number-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure.
//!
//! A case is a mantissa, a scale and a sign, as the reader of JSON keeps them
//! when it reads a number: the first digits as a whole number, the place of the
//! point as a power of ten, and whether a minus was read.

/// One call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case {
    pub mantissa: u64,
    pub scale: i32,
    pub negative: bool,
}

/// The raw binding accepts wider scales than the JSON reader. Even the
/// largest mantissa underflows to signed zero at the minimum scale.
pub const UNDERFLOW: [(u64, i64, bool, u64); 2] = [
    (1, i64::MIN, false, 0.0f64.to_bits()),
    (u64::MAX, i64::MIN, true, (-0.0f64).to_bits()),
];

/// What the Rust gives for one call: whether the number can be kept, and the
/// bits of the number when it can.
pub fn answer(case: Case) -> (bool, u64) {
    let mut value = case.mantissa as f64;
    for _ in 0..case.scale.unsigned_abs().min(400) {
        value = if case.scale > 0 { value * 10.0 } else { value / 10.0 };
    }
    if !value.is_finite() {
        return (false, 0);
    }
    (true, (if case.negative { -value } else { value }).to_bits())
}

/// The mantissas at their edges, among them numbers that lie halfway between
/// two numbers of 64 bits, where the one whose last bit is 0 is nearer.
pub const MANTISSAS: [u64; 29] = [
    0,
    1,
    2,
    9,
    10,
    1 << 52,
    (1 << 52) + 1,
    (1 << 53) - 1,
    1 << 53,
    (1 << 53) + 1,
    (1 << 53) + 3,
    1 << 54,
    (1 << 54) + 1,
    (1 << 54) + 3,
    (1 << 55) + 4,
    (1 << 55) + 12,
    (1 << 60) + 512,
    (1 << 62) + (1 << 8) + 1,
    1 << 63,
    u64::MAX,
    999_999_999_999_999_999,
    1_000_000_000_000_000_000,
    1_000_000_000_000_000_005,
    1_234_567_890_123_456_789,
    9_999_999_999_999_999_999,
    18_446_744_073_709_551_615,
    4_503_599_627_370_495,
    4_503_599_627_370_497,
    7_205_759_403_792_793_6,
];

/// The scales at their edges and around the turn of a sign.
const SCALES: [i32; 21] = [
    i32::MIN, -1_000_000, -400, -399, -344, -343, -342, -46, -23, -1, 0, 1, 7, 22, 45, 199, 300, 308, 309, 400, i32::MAX,
];

/// Gives whole numbers to `visit` and says how many it gave: the small ones,
/// every power of two with its neighbours, every number that lies halfway
/// between two numbers of 64 bits near the powers of two from 2^53, with its
/// neighbours, and patterns of bits from a fixed seed, a quarter of them with
/// few bits set around the place where the rounding decides. When `every` is
/// above 1, it gives one pattern in `every`, and every other case.
#[allow(dead_code)]
pub fn for_each_word(every: usize, mut visit: impl FnMut(u64)) -> usize {
    assert!(every > 0, "a test reads at least one case in one");
    let mut given = 0;
    for word in 0..=1024u64 {
        visit(word);
        given += 1;
    }
    for bit in 0..64 {
        for step in -4i64..=4 {
            visit((1u64 << bit).saturating_add_signed(step));
            given += 1;
        }
    }
    // Halfway between two numbers of 64 bits lies an odd multiple of the unit of the last place.
    for bit in 53..63 {
        let unit = 1u64 << (bit - 53);
        let starts = [1u64 << bit, (1u64 << bit) + (1u64 << (bit - 1)), (1u64 << (bit + 1)) - (1u64 << (bit - 2))];
        for start in starts {
            for odd in -9i128..=9 {
                for step in -1i128..=1 {
                    let word = (i128::from(start) + (2 * odd + 1) * i128::from(unit) + step).clamp(0, i128::from(u64::MAX));
                    visit(word as u64);
                    given += 1;
                }
            }
        }
    }
    let mut state = 0x243f_6a88_85a3_08d3_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for seen in 0..1_000_000u64 {
        let word = if seen % 4 == 0 {
            let places = next() % 12;
            (next() >> places) << places | next() & ((1u64 << places) - 1)
        } else {
            next()
        };
        if seen % every as u64 == 0 {
            visit(word);
            given += 1;
        }
    }
    given
}

/// Gives the cases to `visit` and says how many it gave. When `every` is above
/// 1, it gives one case in `every` of those drawn from the seed, and every
/// other case.
pub fn for_each(every: usize, mut visit: impl FnMut(Case)) -> usize {
    assert!(every > 0, "a test reads at least one case in one");
    let mut given = 0;
    for mantissa in MANTISSAS {
        for scale in SCALES {
            for negative in [false, true] {
                visit(Case { mantissa, scale, negative });
                given += 1;
            }
        }
    }
    // Every scale from 310 to 400 with a mantissa that grows to the limit of
    // the exponent, where one step more makes an infinity.
    for scale in 300..=400 {
        for mantissa in [1u64, 9, 1_000_000_000_000_000_000, 9_999_999_999_999_999_999] {
            for negative in [false, true] {
                visit(Case { mantissa, scale, negative });
                given += 1;
            }
        }
    }
    // Patterns of bits from a fixed seed.
    let mut state = 0x243f_6a88_85a3_08d3_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for seen in 0..400_000 {
        let mantissa = if next() % 4 == 0 { next() % 10_000_000_000_000_000_000 } else { next() };
        let scale = if next() % 4 == 0 { (next() % 2000) as i32 - 1000 } else { (next() % 40) as i32 - 20 };
        let case = Case { mantissa, scale, negative: next() % 2 == 1 };
        if seen % every == 0 {
            visit(case);
            given += 1;
        }
    }
    given
}
