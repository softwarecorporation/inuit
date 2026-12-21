//! The decimal strings on which the reader of decimals in Inauguration is
//! compared with the Rust, which reads a string to a number of 32 bits with
//! `parse`. The Rust is the measure: the caller asks it for each string and
//! compares the bits it gives with the bits the port gives.
//!
//! The strings are every string of one to four characters over a small
//! alphabet and a list written by hand; every number of up to three digits
//! with a point in every place, a sign and an exponent; the exact decimal
//! expansion of numbers that lie halfway between two numbers of 32 bits, and
//! strings just above and just below each of them; the whole numbers around
//! five powers of two; long numbers and numbers with long runs of zeros; and
//! 300,000 numbers of 32 bits from the seed, as the Rust prints them. The
//! expansions are written with digits held in a vector, never by formatting a
//! float. Every case drawn at random comes from a generator with a fixed seed,
//! so that runs repeat.

use std::fmt::Write as _;

/// Gives decimal strings to `visit` and says how many it gave. When `every` is above 1,
/// it gives one case in `every` of those drawn from the seed, and every other case.
pub fn for_each(every: usize, visit: impl FnMut(&str)) -> usize {
    let powers_of_two = powers(2, 128);
    let powers_of_five = powers(5, 150);
    let mut out = Out { every, choosing: Gen(CHOICE), given: 0, random: Gen(SEED), visit };
    short_strings(&mut out);
    hand_written(&mut out);
    every_number(&mut out);
    midpoints(&mut out, &powers_of_two, &powers_of_five);
    near_powers_of_two(&mut out, &powers_of_two);
    long_strings(&mut out);
    printed(&mut out);
    out.given
}

/// The seed of the generator, which is never zero.
const SEED: u64 = 0x243F_6A88_85A3_08D3;

/// The seed of the generator that chooses which case is given when only one in
/// `every` is. It is another stream, so that the cases themselves do not
/// depend on `every`.
const CHOICE: u64 = 0xB7E1_5162_8AED_2A6B;

/// A xorshift64 generator. Every run starts from the same seed.
struct Gen(u64);

impl Gen {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A number from zero to one less than `n`.
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// What the groups write through. A case drawn from the seed is given once in
/// `every`, and which ones is left to chance, so that the place of a string
/// among its neighbours in a group does not decide: the strings around one
/// midpoint would otherwise always be passed over together. A case that is
/// fixed is always given.
struct Out<V> {
    every: usize,
    choosing: Gen,
    given: usize,
    random: Gen,
    visit: V,
}

impl<V: FnMut(&str)> Out<V> {
    /// Gives a case drawn from the seed, when chance takes it.
    fn give(&mut self, s: &str) {
        let keep = self.every <= 1 || self.choosing.below(self.every as u64) == 0;
        if keep {
            self.given += 1;
            (self.visit)(s);
        }
    }

    /// Gives a case that is fixed.
    fn give_fixed(&mut self, s: &str) {
        self.given += 1;
        (self.visit)(s);
    }
}

/// Four digits, the point, the letter of an exponent in both cases, both signs
/// and four letters of `inf` and `nan`.
const ALPHABET: &[u8; 13] = b"0159.eE+-afin";

/// Every string of one to four characters over the alphabet. The strings with
/// a space are in the list written by hand.
fn short_strings<V: FnMut(&str)>(out: &mut Out<V>) {
    let mut s = String::new();
    for length in 1..=4usize {
        for mut remaining in 0..13usize.pow(length as u32) {
            s.clear();
            for _ in 0..length {
                s.push(ALPHABET[remaining % 13] as char);
                remaining /= 13;
            }
            out.give_fixed(&s);
        }
    }
}

/// The strings that the alphabet does not reach, with the forms that a reader
/// must refuse and the exponents that saturate in both directions.
const HAND: &[&str] = &[
    "", " ", " 1", "1 ", "1\t", "inf", "Inf", "INF", "iNf", "infinity", "INFINITY", "Infinity",
    "infin", "infinit", "infs", "nan", "NaN", "NAN", "nanos", "+nan", "-nan", "+inf", "-inf",
    "-infinity", "+infinity", "1_000", "0x1p3", "1,5", "1.2.3", "--1", "++1", "1e+", "1e-", "1e",
    ".e5", "e5", ".", "+", "-", "1e05", "1e00000000000000000000005", "1e9223372036854775807",
    "1e9223372036854775808", "1e-9223372036854775808", "1e-9223372036854775809",
    "1e99999999999999999999999999999999999999", "1e-99999999999999999999999999999999999999",
];

fn hand_written<V: FnMut(&str)>(out: &mut Out<V>) {
    for s in HAND {
        out.give_fixed(s);
    }
}

/// The exponents that the numbers of three digits at most take. Each form of a
/// number takes nine of them, drawn from the seed, so that every exponent is
/// used with many numbers without every exponent going with every number.
const EXPONENTS: [&str; 27] = [
    "e0", "e1", "e-1", "e7", "e-7", "e8", "e-8", "e9", "e-9", "e10", "e-10", "e23", "e-23", "e24",
    "e-24", "e38", "e-38", "e39", "e-39", "e45", "e-45", "e46", "e-46", "e-47", "e47", "e50",
    "e-50",
];

/// Every number written with one, two and three digits, each with a point in
/// every place and without one, each with a leading sign and without one, and
/// each without an exponent or with one of nine drawn for it.
fn every_number<V: FnMut(&str)>(out: &mut Out<V>) {
    for number in 0..=999u32 {
        let digits = number.to_string();
        for point in 0..=digits.len() {
            one_form(out, &digits, Some(point));
        }
        one_form(out, &digits, None);
    }
}

/// One form of a number, with and without a sign and with and without each of
/// nine exponents.
fn one_form<V: FnMut(&str)>(out: &mut Out<V>, digits: &str, point: Option<usize>) {
    let mut order: [usize; 27] = std::array::from_fn(|i| i);
    for i in 0..9 {
        let other = i + out.random.below((27 - i) as u64) as usize;
        order.swap(i, other);
    }
    let mut s = String::new();
    for sign in ["", "+", "-"] {
        for form in 0..=9 {
            s.clear();
            s.push_str(sign);
            match point {
                Some(at) => {
                    s.push_str(&digits[..at]);
                    s.push('.');
                    s.push_str(&digits[at..]);
                }
                None => s.push_str(digits),
            }
            if form > 0 {
                s.push_str(EXPONENTS[order[form - 1]]);
            }
            out.give(&s);
        }
    }
}

/// The exponents around which half of the midpoints are drawn: the integers,
/// the numbers from one to eight, the smallest normals, the subnormals and the
/// largest numbers.
const CENTRES: [i32; 7] = [0, -23, -24, -126, -149, -150, 103];

/// The exponent of a midpoint: half of them near one of the centres and half
/// anywhere from -150 to 103.
fn draw_exponent(random: &mut Gen) -> i32 {
    if random.below(2) == 0 {
        let centre = CENTRES[random.below(7) as usize];
        (centre + random.below(9) as i32 - 4).clamp(-150, 103)
    } else {
        random.below(254) as i32 - 150
    }
}

/// The midpoints between two numbers of 32 bits: (2s + 1) times 2 to the power
/// e, for s from zero to 2^24 - 1 and e from -150 to 103, so that each is
/// positive and below 2^128. Each gives its expansion, a string one unit in
/// its last place above it and one below it, and a string a digit far beyond
/// its last place above it and one below it. One in twenty gives the five again
/// with a leading minus.
fn midpoints<V: FnMut(&str)> (
    out: &mut Out<V>,
    powers_of_two: &[Vec<u8>],
    powers_of_five: &[Vec<u8>],
) {
    let mut digits = Vec::new();
    let mut lower = Vec::new();
    for i in 0..40_000 {
        let s = out.random.below(1 << 24) as u32;
        let e = draw_exponent(&mut out.random);
        digits.clear();
        digits.extend_from_slice(if e >= 0 {
            &powers_of_two[e as usize]
        } else {
            &powers_of_five[(-e) as usize]
        });
        mul_small(&mut digits, 2 * s + 1);
        let exact = expand(&digits, e);
        lower.clear();
        lower.extend_from_slice(&digits);
        sub_small(&mut lower, 1);
        let below = expand(&lower, e);
        five(out, &exact, &below, e < 0, "");
        if i % 20 == 0 {
            five(out, &exact, &below, e < 0, "-");
        }
    }
}

/// Sixty zeros and then a one.
const FAR_ABOVE: &str = "0000000000000000000000000000000000000000000000000000000000001";

/// Fifty-nine nines.
const FAR_BELOW: &str = "99999999999999999999999999999999999999999999999999999999999";

/// The five strings of one midpoint. `pointed` says that the expansion has a
/// point, which is added otherwise. The second string appends a one at a new
/// last place with a zero before it; the third takes a one from the last place;
/// the fourth and the fifth put a digit far beyond the last place, above and
/// below.
fn five<V: FnMut(&str)>(out: &mut Out<V>, exact: &str, below: &str, pointed: bool, sign: &str) {
    let mut s = String::new();
    s.push_str(sign);
    s.push_str(exact);
    out.give(&s);
    for (base, tail) in [(exact, "01"), (below, ""), (exact, FAR_ABOVE), (below, FAR_BELOW)] {
        s.clear();
        s.push_str(sign);
        s.push_str(base);
        if !tail.is_empty() && !pointed {
            s.push('.');
        }
        s.push_str(tail);
        out.give(&s);
    }
}

/// Every whole number from twenty below to twenty above each of five powers of
/// two, written plain and with five fractions appended.
fn near_powers_of_two<V: FnMut(&str)>(out: &mut Out<V>, powers_of_two: &[Vec<u8>]) {
    let mut s = String::new();
    for power in [23usize, 24, 25, 126, 128] {
        for around in -20i32..=20 {
            let mut digits = powers_of_two[power].clone();
            if around < 0 {
                sub_small(&mut digits, (-around) as u32);
            } else {
                add_small(&mut digits, around as u32);
            }
            let whole = expand(&digits, 0);
            for fraction in ["", ".0", ".5", ".25", ".75", ".99999999999999999999"] {
                s.clear();
                s.push_str(&whole);
                s.push_str(fraction);
                out.give(&s);
            }
        }
    }
}

/// Numbers with many significant digits and an exponent from -60 to 40, so
/// that some are near one, some near the largest and the smallest numbers and
/// some overflow or underflow; numbers with a long run of zeros after the
/// point; and numbers that end with a long run of zeros, as a whole number or
/// after the point.
fn long_strings<V: FnMut(&str)>(out: &mut Out<V>) {
    let mut s = String::new();
    for _ in 0..20_000 {
        let length = 40 + out.random.below(1161) as usize;
        s.clear();
        push_digit(out, &mut s, false);
        s.push('.');
        for _ in 1..length {
            push_digit(out, &mut s, true);
        }
        let e = out.random.below(101) as i32 - 60;
        let _ = write!(s, "e{e}");
        out.give(&s);
    }
    for _ in 0..2_000 {
        let zeros = 100 + out.random.below(601) as usize;
        let length = 1 + out.random.below(1200) as usize;
        s.clear();
        s.push_str("0.");
        for _ in 0..zeros {
            s.push('0');
        }
        push_digit(out, &mut s, false);
        for _ in 1..length {
            push_digit(out, &mut s, true);
        }
        out.give(&s);
    }
    for i in 0..2_000 {
        let zeros = 100 + out.random.below(601) as usize;
        let length = 1 + out.random.below(9) as usize;
        s.clear();
        push_digit(out, &mut s, false);
        for _ in 1..length {
            push_digit(out, &mut s, true);
        }
        if i % 2 == 1 {
            s.push('.');
            push_digit(out, &mut s, true);
            for _ in 1..length {
                push_digit(out, &mut s, true);
            }
        }
        for _ in 0..zeros {
            s.push('0');
        }
        out.give(&s);
    }
}

/// Appends a digit drawn from the seed, from one to nine when `zero` is false
/// and from zero to nine otherwise.
fn push_digit<V: FnMut(&str)>(out: &mut Out<V>, s: &mut String, zero: bool) {
    let d = out.random.below(if zero { 10 } else { 9 });
    s.push((b'0' + if zero { d as u8 } else { 1 + d as u8 }) as char);
}

/// Patterns of 32 bits from the seed, each turned into a number and written as
/// the Rust writes it, so that reading it back must give the same bits. The
/// numbers that are not finite are left out.
fn printed<V: FnMut(&str)>(out: &mut Out<V>) {
    let mut s = String::new();
    let mut given = 0;
    while given < 300_000 {
        let bits = (out.random.next() >> 32) as u32;
        let value = f32::from_bits(bits);
        if !value.is_finite() {
            continue;
        }
        s.clear();
        let _ = write!(s, "{value:e}");
        out.give(&s);
        given += 1;
    }
}

/// Multiplies a number in base ten, with its least significant digit first, by
/// a number that fits in 32 bits.
fn mul_small(digits: &mut Vec<u8>, by: u32) {
    let mut carry = 0u64;
    for d in digits.iter_mut() {
        let value = *d as u64 * by as u64 + carry;
        *d = (value % 10) as u8;
        carry = value / 10;
    }
    while carry > 0 {
        digits.push((carry % 10) as u8);
        carry /= 10;
    }
}

/// Adds a number that fits in 32 bits to a number in base ten.
fn add_small(digits: &mut Vec<u8>, mut by: u32) {
    let mut carry = 0u32;
    for d in digits.iter_mut() {
        let value = *d as u32 + by % 10 + carry;
        *d = (value % 10) as u8;
        carry = value / 10;
        by /= 10;
    }
    while by > 0 || carry > 0 {
        let value = by % 10 + carry;
        digits.push((value % 10) as u8);
        carry = value / 10;
        by /= 10;
    }
}

/// Takes a number that fits in 32 bits from a number in base ten that is at
/// least as large.
fn sub_small(digits: &mut [u8], mut by: u32) {
    for d in digits.iter_mut() {
        let mut value = *d as i32 - (by % 10) as i32;
        by /= 10;
        if value < 0 {
            value += 10;
            by += 1;
        }
        *d = value as u8;
    }
}

/// The powers of `base` from the zeroth to the `count`th, each in base ten with
/// its least significant digit first.
fn powers(base: u32, count: usize) -> Vec<Vec<u8>> {
    let mut all = Vec::with_capacity(count + 1);
    let mut digits = vec![1u8];
    for _ in 0..=count {
        all.push(digits.clone());
        mul_small(&mut digits, base);
    }
    all
}

/// Writes a number in base ten with its digits the right way round. When `e` is
/// zero or more, the number is the whole of it. When `e` is below zero, the
/// digits hold the number times ten to the power of `-e`, and the point takes
/// that many places from the right.
fn expand(digits: &[u8], e: i32) -> String {
    let mut s = String::new();
    let whole = if e >= 0 {
        digits.len()
    } else {
        digits.len().saturating_sub((-e) as usize)
    };
    if whole == 0 {
        s.push_str("0.");
        for _ in 0..((-e) as usize - digits.len()) {
            s.push('0');
        }
    }
    for (place, d) in digits.iter().rev().enumerate() {
        if place == whole && whole > 0 {
            s.push('.');
        }
        s.push((b'0' + d) as char);
    }
    s
}
