//! The cases on which the arithmetic of a number of JSON in Inauguration is
//! compared with the arithmetic of the Rust, and the bits the Rust gives for
//! each of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-float.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-float-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure: its own arithmetic on
//! numbers of 64 bits gives the expected bits.
//!
//! The cases are every exponent with significands at their edges and from a
//! fixed seed, on both sides of zero; the neighbours of every power of ten and
//! of a tenth of each; every whole number up to 65,536 and the neighbours of
//! every power of two, with the values that lie halfway between two floats;
//! chains of multiplications and divisions by ten, as the reader of JSON makes
//! them; and millions of patterns of bits from the seed. A test that reads one
//! case in `every` gets every case of the chains whole and one of each group of
//! the rest.

/// One call of one of the four functions.
#[derive(Clone, Copy, Debug)]
pub enum Ask {
    /// A whole number is made a float of.
    FromWord(u64),
    /// A number is multiplied by ten.
    TimesTen(u64),
    /// A number is divided by ten.
    OverTen(u64),
    /// Whether a number is finite.
    Lives(u64),
}

/// One call, and the bits the Rust gives for it.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// The call.
    pub ask: Ask,
    /// The bits the Rust gives.
    pub expected: u64,
}

/// What the Rust gives for one call.
fn answer(ask: Ask) -> Case {
    let expected = match ask {
        Ask::FromWord(word) => (word as f64).to_bits(),
        Ask::TimesTen(bits) => (f64::from_bits(bits) * 10.0).to_bits(),
        Ask::OverTen(bits) => (f64::from_bits(bits) / 10.0).to_bits(),
        Ask::Lives(bits) => u64::from(f64::from_bits(bits).is_finite()),
    };
    Case { ask, expected }
}

/// A source of numbers from a fixed seed.
struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number below `limit`.
    fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }
}

/// Calls `visit` with the cases and says how many it gave. When `every` is
/// above 1, it gives one case in `every` of the groups that come from the seed.
pub fn for_each(every: usize, mut visit: impl FnMut(&Case)) -> usize {
    assert!(every > 0, "a test reads at least one case in one");
    let mut cases = 0;
    let mut seen = 0;
    fn ask(give: &mut dyn FnMut(&Case), ask: Ask) {
        give(&answer(ask));
    }
    let mut give = |case: &Case| {
        if seen % every == 0 {
            visit(case);
            cases += 1;
        }
        seen += 1;
    };

    // Every exponent with significands at their edges and from the seed, on
    // both sides of zero: the smallest and the largest subnormal numbers, the
    // smallest and the largest with a leading one, the two infinities, and
    // numbers that are not numbers, quiet and not.
    let mut seed = Seed(0x517c_c1b7_2722_0a95);
    let mut fractions = vec![0, 1, 2, 3, 1 << 51, (1 << 51) + 1, (1 << 52) - 2, (1 << 52) - 1];
    fractions.extend((0..9).map(|_| seed.below(1 << 52)));
    for exponent in 0..=2047u64 {
        for fraction in &fractions {
            for sign in [0, 1 << 63] {
                let bits = sign | (exponent << 52) | fraction;
                ask(&mut give, Ask::TimesTen(bits));
                ask(&mut give, Ask::OverTen(bits));
                ask(&mut give, Ask::Lives(bits));
                ask(&mut give, Ask::FromWord(bits));
            }
        }
    }

    // The neighbours of every power of ten and of a tenth of each, and of nine
    // times each, as the reader of JSON reaches them.
    for power in -330..=308 {
        for value in [10f64.powi(power), 10f64.powi(power) * 9.0] {
            let bits = value.to_bits();
            for step in 0..=4u64 {
                for bits in [bits.wrapping_add(step), bits.wrapping_sub(step), bits | (1 << 63)] {
                    ask(&mut give, Ask::TimesTen(bits));
                    ask(&mut give, Ask::OverTen(bits));
                }
            }
        }
    }

    // Every whole number up to 65,536, and the neighbours of every power of two.
    for word in 0..=1 << 16 {
        ask(&mut give, Ask::FromWord(word));
    }
    for bit in 0..64 {
        for step in 0..=4 {
            ask(&mut give, Ask::FromWord((1u64 << bit).wrapping_add(step)));
            ask(&mut give, Ask::FromWord((1u64 << bit).wrapping_sub(step)));
        }
    }
    // Values that lie halfway between two floats of the same size, and their
    // neighbours: the one with an even significand rounds down and the other
    // rounds up.
    for shift in 1..=11u32 {
        for index in 0..3000u64 {
            let halfway = (index << shift) | (1 << (shift - 1));
            for word in [halfway - 1, halfway, halfway + 1] {
                ask(&mut give, Ask::FromWord(word));
            }
        }
    }
    for _ in 0..1_000_000 {
        let word = if seed.below(2) == 0 { seed.next() } else { seed.next() & ((1 << seed.below(54)) - 1) };
        ask(&mut give, Ask::FromWord(word));
    }

    // Chains of multiplications and divisions by ten, as the reader of JSON
    // makes them: up to four hundred steps from a number of any size, so that
    // a chain may overflow to an infinity, pass through the subnormal numbers
    // and underflow to zero.
    for _ in 0..2_000 {
        let mut bits = seed.next();
        if seed.below(4) == 0 {
            // Start near the largest and the smallest numbers.
            let exponent = if seed.below(2) == 0 { 2046 - seed.below(80) } else { seed.below(80) };
            bits = (seed.next() & ((1 << 63) | ((1 << 52) - 1))) | (exponent << 52);
        }
        for _ in 0..400 {
            let case = if seed.below(2) == 0 { answer(Ask::TimesTen(bits)) } else { answer(Ask::OverTen(bits)) };
            give(&case);
            bits = case.expected;
        }
    }

    // Patterns of bits from the seed, over the whole range of the word.
    for _ in 0..4_000_000 {
        let bits = seed.next();
        ask(&mut give, Ask::TimesTen(bits));
        ask(&mut give, Ask::OverTen(bits));
    }
    for _ in 0..100_000 {
        ask(&mut give, Ask::Lives(seed.next()));
    }
    cases
}
