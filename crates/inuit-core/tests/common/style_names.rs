//! The class names on which the readers of a leading, a border and a radius
//! in Inauguration are compared with the Rust.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-style.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-style-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure: `leading`,
//! `border_width`, `border` and `rounding` in `inuit_core::lower` give what each
//! class names, or that it names nothing of their kind.
//!
//! Every class is asked of all four readers. The classes are every string of
//! up to three characters over an alphabet of the letters, digits and signs
//! that the names use, alone and after `leading-`, `border-` and `rounded-`; a
//! list written by hand; a decimal drawn from a fixed seed in square brackets,
//! with and without `px`, and plain, after each of the three; every side and
//! corner with every size of the two scales; and longer names drawn from the
//! seed. A decimal that lies exactly halfway between two numbers of 32 bits and
//! one that is far below the smallest are among them, since the readers stand
//! on the reader of decimals.

use inuit_core::lower::{Leading, border, border_width, leading, rounding};

/// The reader a case asks: 0 `leading`, 1 `border_width`, 2 `border`,
/// 3 `rounding`.
pub const LEADING: u8 = 0;
pub const BORDER_WIDTH: u8 = 1;
pub const BORDER: u8 = 2;
pub const ROUNDING: u8 = 3;

/// One call: a reader and a class.
#[derive(Clone, Debug)]
pub struct Case {
    pub function: u8,
    pub class: String,
}

/// What the Rust gives for one call: 1 when the class is read, and then two
/// words, or 0 and nothing written. For a leading the first word is 1 for a
/// number of points and 2 for a multiple of the size of the font, and the
/// second is the 32 bits of the number. For a border and a radius the first
/// word is the sides or the corners as a bit each, and the second is the 32
/// bits of the number. For a width the first word is the 32 bits of the number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    pub code: u8,
    pub first: u64,
    pub second: u64,
}

const NOTHING: Read = Read { code: 0, first: 0, second: 0 };

/// What the Rust gives for one call.
pub fn answer(case: &Case) -> Read {
    let bits = |value: f32| u64::from(value.to_bits());
    match case.function {
        LEADING => match leading(&case.class) {
            Some(Leading::Points(value)) => Read { code: 1, first: 1, second: bits(value) },
            Some(Leading::Multiple(value)) => Read { code: 1, first: 2, second: bits(value) },
            None => NOTHING,
        },
        BORDER_WIDTH => match border_width(&case.class) {
            Some(value) => Read { code: 1, first: bits(value), second: 0 },
            None => NOTHING,
        },
        BORDER => match border(&case.class) {
            Some((sides, value)) => Read { code: 1, first: u64::from(sides), second: bits(value) },
            None => NOTHING,
        },
        _ => match rounding(&case.class) {
            Some((corners, value)) => Read { code: 1, first: u64::from(corners), second: bits(value) },
            None => NOTHING,
        },
    }
}

/// The seed of the generator, which is never zero.
const SEED: u64 = 0x243F_6A88_85A3_08D3;

/// The seed of the generator that chooses which case drawn from the seed is
/// given when only one in `every` is.
const CHOICE: u64 = 0xB7E1_5162_8AED_2A6B;

/// The letters, digits and signs that the names of the classes use.
const ALPHABET: &[u8; 32] = b"abdefghilmnoprstuxy01234589-.[]+";

/// The classes that the other groups do not reach.
const HAND: &[&str] = &[
    "", "border", "rounded", "leading", "leading-", "border-", "rounded-", "leading-none",
    "leading-tight", "leading-snug", "leading-normal", "leading-relaxed", "leading-loose",
    "leading-px", "leading-0", "leading-2", "leading-3", "leading-4", "leading-5", "leading-pxpx",
    "leading-[2px]", "leading-[2]", "leading-[1.5]", "leading-[1.5px]", "leading-[px]", "leading-[nan]",
    "leading-[inf]", "leading-[-1]", "leading-[0.5000000298023223876953125000]", "leading-[0.5000000298023223876953124]",
    "border-0", "border-2", "border-4", "border-8", "border-1", "border-3", "border-px",
    "border-[2px]", "border-[0px]", "border-[-1px]", "border-[-0px]", "border-[+2px]", "border-[nan]",
    "border-[inf]", "border-[]", "border-[", "border-t-", "border-x-", "border-y", "border-s-0",
    "border-e-8", "border-[1-2]", "border-dashed", "border--", "border---", "Border", "BORDER-2",
    "rounded-none", "rounded-sm", "rounded-md", "rounded-lg", "rounded-xl", "rounded-2xl", "rounded-3xl",
    "rounded-full", "rounded-s", "rounded-t", "rounded-t-l", "rounded-tl-lg", "rounded-t-2xl",
    "rounded-br-[8px]", "rounded-[8px]", "rounded-[-1]", "rounded-[]", "rounded-3x", "rounded-4xl",
    "rounded-[0.5000000298023223876953125000]", "rounded-[0.5000000298023223876953124]",
];

/// The sides a border names, with two that name none, and the corners a radius
/// names.
const SIDES: [&str; 14] = ["", "t", "r", "b", "l", "x", "y", "s", "e", "tl", "tr", "br", "bl", "tt"];

/// The sizes of the two scales, and forms near them.
const SIZES: [&str; 31] = [
    "", "0", "1", "2", "3", "4", "8", "16", "px", "[]", "[", "]", "[2px]", "[0]", "[-1px]", "[-0px]",
    "[0.5]", "[nan]", "[inf]", "[+2px]", "none", "sm", "md", "lg", "xl", "2xl", "3xl", "full", "px2",
    "2xlx", "fulll",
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

    /// A number from zero to one less than `n`.
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// What the groups write through. A class drawn from the seed is given once in
/// `every`, and which ones is left to a second generator, so that the place of
/// a class among its neighbours does not decide.
struct Out<V> {
    every: usize,
    choosing: Gen,
    random: Gen,
    given: usize,
    visit: V,
}

impl<V: FnMut(&Case)> Out<V> {
    /// Asks every reader about a class that is always given.
    fn fixed(&mut self, class: &str) {
        for function in [LEADING, BORDER_WIDTH, BORDER, ROUNDING] {
            self.given += 1;
            (self.visit)(&Case { function, class: class.to_owned() });
        }
    }

    /// Asks every reader about a class drawn from the seed, when chance takes
    /// it.
    fn drawn(&mut self, class: &str) {
        if self.every <= 1 || self.choosing.below(self.every as u64) == 0 {
            self.fixed(class);
        }
    }
}

/// Gives the cases to `visit` and says how many it gave. When `every` is above
/// 1, it gives one case in `every` of those drawn from the seed, and every
/// other case.
pub fn for_each(every: usize, visit: impl FnMut(&Case)) -> usize {
    let mut out = Out { every, choosing: Gen(CHOICE), random: Gen(SEED), given: 0, visit };
    let mut class = String::new();

    // Every string of up to three characters, alone and after each of the three
    // beginnings.
    for length in 0..=3usize {
        for mut remaining in 0..32usize.pow(length as u32) {
            class.clear();
            for _ in 0..length {
                class.push(ALPHABET[remaining % 32] as char);
                remaining /= 32;
            }
            let bare = class.clone();
            out.drawn(&bare);
            for start in ["leading-", "border-", "rounded-"] {
                class.insert_str(0, start);
                out.drawn(&class);
                class.replace_range(..start.len(), "");
            }
        }
    }
    for class in HAND {
        out.fixed(class);
    }
    // Every side and corner with every size.
    for start in ["border-", "rounded-"] {
        for side in SIDES {
            for size in SIZES {
                class.clear();
                class.push_str(start);
                class.push_str(side);
                if !side.is_empty() {
                    class.push('-');
                }
                class.push_str(size);
                out.fixed(&class);
            }
        }
    }
    // A decimal in square brackets, with and without `px`, and plain.
    for _ in 0..40_000 {
        let decimal = decimal(&mut out.random);
        for class in [
            format!("leading-[{decimal}]"),
            format!("leading-[{decimal}px]"),
            format!("leading-{decimal}"),
            format!("border-[{decimal}px]"),
            format!("border-[{decimal}]"),
            format!("border-{decimal}"),
            format!("border-t-[{decimal}px]"),
            format!("rounded-[{decimal}]"),
            format!("rounded-[{decimal}px]"),
            format!("rounded-tl-[{decimal}px]"),
        ] {
            out.drawn(&class);
        }
    }
    // Longer names drawn from the seed.
    for _ in 0..40_000 {
        let length = 3 + out.random.below(14) as usize;
        class.clear();
        for _ in 0..length {
            class.push(ALPHABET[out.random.below(32) as usize] as char);
        }
        let bare = class.clone();
        out.drawn(&bare);
        for start in ["leading-", "border-", "rounded-"] {
            class.insert_str(0, start);
            out.drawn(&class);
            class.replace_range(..start.len(), "");
        }
    }
    out.given
}

/// A decimal drawn from the seed: digits with a point and an exponent in
/// about one of three, and about one in sixteen a word that is not a number or
/// an empty text.
fn decimal(random: &mut Gen) -> String {
    if random.below(16) == 0 {
        return ["", "inf", "nan", "-inf", "Infinity"][random.below(5) as usize].to_owned();
    }
    let mut text = String::new();
    text.push(['+', '-', ' '][random.below(3) as usize]);
    let digits = 1 + random.below(7) as usize;
    let point = random.below(digits as u64 + 2) as usize;
    for i in 0..digits {
        if i == point {
            text.push('.');
        }
        text.push((b'0' + random.below(10) as u8) as char);
    }
    if point == digits {
        text.push('.');
    }
    if random.below(3) != 0 {
        text.push('e');
        // About one in ten is far out, where the number comes near the
        // smallest and the largest ones of 32 bits.
        let far = random.below(10) == 0;
        let exponent = if far { random.below(81) as i64 - 50 } else { random.below(21) as i64 - 10 };
        text.push_str(&exponent.to_string());
    }
    text.trim_start().to_owned()
}
