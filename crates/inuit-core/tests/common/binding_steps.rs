//! The cases on which the steps of a binding in Inauguration are compared with
//! the Rust, and what the Rust gives for each of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-binding.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-binding-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest.
//!
//! Both functions take any text, so the cases are every text of up to five
//! pieces from a small alphabet, every text of up to four pieces from a wider
//! one, every character of ASCII in the places that matter, every character of
//! whitespace in Unicode, every position around the largest word, long names
//! and paths, and texts from a fixed seed.

use inuit_core::lower::{is_path, parse_step};

/// What a word lent to the reading of a step holds when nothing was written to
/// it.
pub const UNWRITTEN: u64 = u64::MAX;

/// One text and what the Rust gives for it.
pub struct Case<'a> {
    /// The text, which is UTF-8.
    pub text: &'a str,
    /// What `parse_step` gives: 0 for no address, 1 for a name, 2 for a name
    /// with a position in brackets and 3 for a position on its own.
    pub kind: u64,
    /// What the word for the length of the name must hold afterwards: the
    /// length for 1, 2 and 3, and `UNWRITTEN` for 0.
    pub name: u64,
    /// What the word for the position must hold afterwards: the position for
    /// 2 and 3, and `UNWRITTEN` otherwise.
    pub position: u64,
    /// 1 when `is_path` says the text is a plain path, and 0 otherwise.
    pub path: u64,
}

impl Case<'_> {
    /// The text and the kind of its step, for a message.
    pub fn describe(&self) -> String {
        format!("{:?} read as a step of kind {}", self.text, self.kind)
    }
}

/// What the Rust gives for one text.
fn answer(text: &str) -> Case<'_> {
    let (kind, name, position) = match parse_step(text) {
        Some((name, None)) => (1, name.len() as u64, UNWRITTEN),
        Some((name, Some(at))) if name.is_empty() => (3, 0, at as u64),
        Some((name, Some(at))) => (2, name.len() as u64, at as u64),
        None => (0, UNWRITTEN, UNWRITTEN),
    };
    Case { text, kind, name, position, path: u64::from(is_path(text)) }
}

/// Calls `visit` with every case and says how many there were.
pub fn for_each(mut visit: impl FnMut(&Case)) -> usize {
    let mut cases = 0;
    let mut give = |text: &str| {
        visit(&answer(text));
        cases += 1;
    };

    // Every text of up to five pieces from ten: a letter, two digits, an
    // underscore, a dot, both brackets, a space and two characters of two bytes.
    const SHORT: [&str; 10] = ["a", "0", "9", "_", ".", "[", "]", " ", "é", "\u{a0}"];
    for length in 0..=5 {
        each(&SHORT, length, &mut |text| give(text));
    }

    // Every text of up to four pieces from eighteen: a capital, a letter at the
    // end of the alphabet, a digit, pieces of a step, whitespace of one, two
    // and three bytes, characters of three and four bytes, and a byte that is
    // zero.
    const WIDE: [&str; 18] = [
        "A", "z", "1", "_", ".", "[", "]", "\t", "\n", "-", "\u{85}", "\u{1680}", "\u{2028}", "\u{205f}", "\u{3000}",
        "文", "😀", "\0",
    ];
    for length in 0..=4 {
        each(&WIDE, length, &mut |text| give(text));
    }

    // Every character of ASCII on its own, before and after a letter, inside a
    // name and inside brackets.
    for byte in 0..=0x7fu8 {
        let letter = char::from_u32(u32::from(byte)).unwrap();
        for text in [
            letter.to_string(),
            format!("{letter}b"),
            format!("b{letter}"),
            format!("b{letter}c"),
            format!("b[{letter}]"),
            format!("{letter}.b"),
            format!("b.{letter}"),
        ] {
            give(&text);
        }
    }

    // Every character of whitespace in Unicode, on its own, around a name and
    // a path, inside a step, inside brackets and in every number of copies.
    // Every character that the Rust treats as whitespace comes from the Rust.
    let spaces_of_rust: Vec<char> = (0..=0x10ffff).filter_map(char::from_u32).filter(|space| space.is_whitespace()).collect();
    assert_eq!(spaces_of_rust.len(), 25);
    for space in spaces_of_rust {
        let spaces = space.to_string().repeat(3);
        for text in [
            space.to_string(),
            format!("{space}b"),
            format!("b{space}"),
            format!("b{space}c"),
            format!("b.c{space}"),
            format!("{space}b.c"),
            format!("{space}b.c{space}"),
            format!("b[{space}4]"),
            format!("{spaces}"),
            format!("{spaces}b{spaces}"),
        ] {
            give(&text);
        }
    }

    // A 64-bit parser must not truncate positions to a 32-bit word.
    let mut numbers = vec![
        "0".to_owned(),
        "1".to_owned(),
        "9".to_owned(),
        "00".to_owned(),
        "01".to_owned(),
        "007".to_owned(),
        "10".to_owned(),
        "123456789".to_owned(),
        "2147483648".to_owned(),
        "4294967295".to_owned(),
        "4294967296".to_owned(),
        "0004294967297".to_owned(),
        "9999999999999999999".to_owned(),
        "18446744073709551614".to_owned(),
        "18446744073709551615".to_owned(),
        "18446744073709551616".to_owned(),
        "184467440737095516150".to_owned(),
        "1844674407370955160".to_owned(),
        "1844674407370955161".to_owned(),
        "99999999999999999999".to_owned(),
        "1000000000000000000000".to_owned(),
        "000000000000000000001".to_owned(),
    ];
    for last in 0..=9 {
        numbers.push(format!("1844674407370955160{last}"));
        numbers.push(format!("1844674407370955161{last}"));
    }
    for zeros in 1..=4 {
        numbers.push(format!("{}18446744073709551615", "0".repeat(zeros)));
        numbers.push(format!("{}18446744073709551616", "0".repeat(zeros)));
    }
    for number in &numbers {
        for text in [
            number.clone(),
            format!("b[{number}]"),
            format!("[{number}]"),
            format!("b[{number}]x"),
            format!("b[{number}]]"),
            format!("b[{number}"),
            format!("b[{number}]c]"),
            format!("b[{number}][0]"),
            format!("_[{number}]"),
            format!("1[{number}]"),
            format!("c.{number}"),
            format!("c.{number}.d"),
            format!("{number}.c"),
            format!("b.c[{number}].d"),
        ] {
            give(&text);
        }
    }

    // Names and paths longer than a word of eight bytes, and a path of many steps.
    for length in [1, 2, 3, 7, 8, 9, 15, 16, 17, 31, 32, 63, 64, 100, 255, 256, 1000] {
        let name = "a".repeat(length);
        give(&name);
        give(&format!("{name}[1]"));
        give(&format!("{name}."));
        give(&format!(".{name}"));
    }
    for steps in [1, 2, 50, 200, 1000] {
        let path = "ab[12].".repeat(steps);
        give(&path);
        give(&format!("{path}c"));
        give(&format!(" {path}0 "));
        give(&format!("{}.", "9".repeat(steps)));
    }

    // Texts from a fixed seed.
    const PIECES: [&str; 35] = [
        "a", "B", "z", "_", "__", "0", "1", "9", "08", "18446744073709551615", "18446744073709551616", ".", "..",
        "[", "]", "[]", "[0]", "[00]", "[18446744073709551616]", " ", "  ", "\t", "\n", "\u{a0}", "\u{2028}", "\u{3000}",
        "é", "文", "😀", "-", "+", ":", "\\\"", "\0", "$",
    ];
    let mut seed = 0x517c_c1b7_2722_0a95u64;
    let mut next = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 32) as usize % limit
    };
    for _ in 0..150_000 {
        let mut text = String::new();
        for _ in 0..=next(12) {
            text.push_str(PIECES[next(PIECES.len())]);
        }
        give(&text);
    }
    cases
}

/// Calls `give` with every text of `length` pieces, and with the empty text.
fn each(pieces: &[&str], length: usize, give: &mut dyn FnMut(&str)) {
    fn walk(pieces: &[&str], left: usize, text: &mut String, give: &mut dyn FnMut(&str)) {
        if left == 0 {
            give(text);
            return;
        }
        for piece in pieces {
            text.push_str(piece);
            walk(pieces, left - 1, text, give);
            text.truncate(text.len() - piece.len());
        }
    }
    let mut text = String::new();
    walk(pieces, length, &mut text, give);
}
