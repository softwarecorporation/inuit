//! Compare the freestanding x86_64 object of `inaug/data/number.in` with the
//! arithmetic that reads a number of JSON in the Rust, over the cases that the
//! Mac test reads too.
//!
//! `inaug/data/number.in` computes with numbers of 64 bits; the compiler computes
//! them for the guest in software. The harness calls `inuit-number-make` with
//! the same mantissa, scale and sign as the Rust and demands that whether the
//! number can be kept and every bit of it are the same. The mantissa is made a
//! number of 64 bits by `inuit-number-of-word` on the way, so that conversion
//! is compared here too. One case in forty of those drawn from the seed is
//! read, and every other case. Without the compiler `in`, without `clang` or
//! without an x86_64 runtime the test prints one line and passes.
//!
//! Kind 38 also calls `inuit-number-read` on text, checking the consumed length,
//! error offset and untouched output on failure. Its numeric expectations use
//! known mantissas and scales with the independent Rust arithmetic above.

/// The cases of the Mac test `inauguration-number.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/numbers.rs"]
mod numbers;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in forty.
const EVERY: usize = 40;

/// The cases of kind 23 for the harness: every call, with what the Rust gives.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(23u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    numbers::for_each(EVERY, |case| {
        let (kept, bits) = numbers::answer(case);
        bytes.extend(case.mantissa.to_le_bytes());
        bytes.extend(i64::from(case.scale).to_le_bytes());
        bytes.extend(u64::from(case.negative).to_le_bytes());
        bytes.extend(u64::from(kept).to_le_bytes());
        bytes.extend(bits.to_le_bytes());
        count += 1;
    });
    for (mantissa, scale, negative, bits) in numbers::UNDERFLOW {
        for word in [mantissa, scale as u64, u64::from(negative), 1, bits] {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

#[test]
fn guest_numbers_of_json_match_rust() {
    guest::compare("number", std::iter::once_with(cases).chain(std::iter::once_with(read_cases)));
}

/// Kind 38: source length, visible length, returned word, output bits, then
/// source bytes padded to eight. Hidden suffixes test the explicit length.
fn read_cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(38u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    let mut push = |text: &str, len: usize, returned: u64, bits: u64| {
        assert!(len <= text.len());
        for word in [text.len() as u64, len as u64, returned, bits] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(text.as_bytes());
        bytes.resize(bytes.len() + (8 - text.len() % 8) % 8, 0);
        count += 1;
    };
    // Parts are specified independently, not obtained by scanning the text.
    for (text, mantissa, scale) in [
        ("0", 0, 0),
        ("42", 42, 0),
        ("0.125", 125, -3),
        ("12.5e+2", 125, 1),
        ("125E-2", 125, -2),
        ("1e0002", 1, 2),
        ("1E+0", 1, 0),
        ("9007199254740993", 9_007_199_254_740_993, 0),
        ("12345678901234567899", 1_234_567_890_123_456_789, 1),
        ("1234567890123456789.999", 1_234_567_890_123_456_789, 0),
        ("0.00000000000000000000125", 125, -23),
        ("0.123456789012345678999", 1_234_567_890_123_456_789, -19),
        ("1e308", 1, 308),
        ("1e-323", 1, -323),
        ("1e-100000000000000000000", 1, -100_000),
        ("0e100000000000000000000", 0, 100_000),
    ] {
        for negative in [false, true] {
            let text = format!("{}{text}", if negative { "-" } else { "" });
            let (kept, bits) = numbers::answer(numbers::Case {
                mantissa,
                scale,
                negative,
            });
            assert!(kept, "{text}");
            push(&text, text.len(), text.len() as u64, bits);
        }
    }
    // The scanner stops before a delimiter; it does not parse the whole JSON.
    for suffix in [",", "]", "}", " ", "\n", "\t", "x", "\0"] {
        let text = format!("-12.5{suffix}");
        push(&text, text.len(), 5, (-12.5f64).to_bits());
    }
    // Every prefix of one number, even with valid bytes beyond the lent span.
    for (len, returned, bits) in [
        (0, !0u64, u64::MAX),
        (1, 1, 1.0f64.to_bits()),
        (2, 2, 12.0f64.to_bits()),
        (3, !3u64, u64::MAX),
        (4, 4, 12.5f64.to_bits()),
        (5, !5u64, u64::MAX),
        (6, !6u64, u64::MAX),
        (7, 7, 1250.0f64.to_bits()),
    ] {
        push("12.5e+2", len, returned, bits);
    }
    for (text, offset) in [
        ("", 0u64),
        ("-", 1),
        ("+1", 0),
        (".5", 0),
        (" 1", 0),
        ("NaN", 0),
        ("Infinity", 0),
        ("-Infinity", 1),
        ("\0", 0),
        ("01", 1),
        ("00", 1),
        ("-01", 2),
        ("00.1", 1),
        ("1.", 2),
        ("-0.", 3),
        ("1.x", 2),
        ("1e", 2),
        ("1E+", 3),
        ("1e-", 3),
        ("1e+x", 3),
        ("-1.2E-]", 6),
        ("1e+-2", 3),
        ("--1", 1),
        ("1e309", 5),
        ("-1e309,", 6),
        ("9e308]", 5),
        ("1e100000000000000000000", 23),
    ] {
        push(text, text.len(), !offset, u64::MAX);
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}
