//! The structures and the codes of `include/inuit_android.h` are the ones the
//! library is built with.
//!
//! The header is read as text and laid out as a C compiler lays it out, with
//! the sizes of the types of this build. A change to the header that the code
//! does not follow, or the other way round, fails here.

use core::mem::{align_of, offset_of, size_of};

use inuit_android::interface::{
    Font, Fonts, BAD_DATA, DRAWN, KEY_BACKSPACE, KEY_DELETE, KEY_DOWN, KEY_END, KEY_ENTER, KEY_ESCAPE, KEY_EXTEND, KEY_LEFT, KEY_RIGHT, KEY_SELECT_ALL, KEY_START, KEY_TAB,
    KEY_UP, UNCHANGED,
};

const HEADER: &str = include_str!("../include/inuit_android.h");

/// The fields of a structure of the header, in the order it declares them, each
/// with the bytes it takes and its alignment.
fn fields(name: &str) -> Vec<(String, usize, usize)> {
    let start = HEADER
        .find(&format!("typedef struct {name} {{"))
        .unwrap_or_else(|| panic!("the header has no structure {name}"));
    let body = &HEADER[start..];
    let body = &body[body.find('{').expect("the structure opens")..];
    let end = body.find("} ").expect("the structure ends");
    let body = &body[..end];
    body.lines()
        .filter_map(|line| {
            let line = line.trim().trim_end_matches(';');
            // A comment line names no field.
            if line.starts_with('/') || line.starts_with('*') || line.is_empty() {
                return None;
            }
            if let Some(name) = line.strip_prefix("const uint8_t *") {
                return Some((name.to_owned(), size_of::<*const u8>(), align_of::<*const u8>()));
            }
            let (ty, name) = line.split_once(char::is_whitespace)?;
            let (bytes, alignment) = match ty {
                "uint32_t" => (4, 4),
                "size_t" => (size_of::<usize>(), align_of::<usize>()),
                "inuit_font" => (size_of::<Font>(), align_of::<Font>()),
                _ => panic!("a type of the header this test does not know: {ty}"),
            };
            Some((name.to_owned(), bytes, alignment))
        })
        .collect()
}

/// Lays the fields of a structure out as C does and compares the result with
/// the size and the offsets of the Rust structure.
fn agrees<T>(name: &str, offsets: &[(&str, usize)]) {
    let fields = fields(name);
    assert_eq!(
        fields.iter().map(|(field, _, _)| field.as_str()).collect::<Vec<_>>(),
        offsets.iter().map(|(field, _)| *field).collect::<Vec<_>>(),
        "the fields of {name}, in the order the header declares them"
    );
    let mut at: usize = 0;
    let mut largest: usize = 1;
    for ((_, bytes, alignment), (field, offset)) in fields.iter().zip(offsets) {
        at = at.div_ceil(*alignment) * *alignment;
        assert_eq!(at, *offset, "{name}.{field} is at another byte in the header");
        at += bytes;
        largest = largest.max(*alignment);
    }
    assert_eq!(at.div_ceil(largest) * largest, size_of::<T>(), "the size of {name} in the header");
}

#[test]
fn the_structures_match_the_header() {
    agrees::<Font>("inuit_font", &[("file", offset_of!(Font, file)), ("length", offset_of!(Font, length)), ("face", offset_of!(Font, face))]);
    agrees::<Fonts>("inuit_fonts", &[("sans", offset_of!(Fonts, sans)), ("bold", offset_of!(Fonts, bold)), ("mono", offset_of!(Fonts, mono))]);
}

/// The number a constant of the header is written as, in decimal or in
/// hexadecimal.
fn written(name: &str) -> i32 {
    let at = HEADER.find(&format!("{name} = ")).unwrap_or_else(|| panic!("the header has no {name}"));
    let rest = &HEADER[at + name.len() + 3..];
    let negative = rest.starts_with('-');
    let digits = rest.strip_prefix('-').unwrap_or(rest);
    let (radix, digits) = match digits.strip_prefix("0x") {
        Some(hex) => (16, hex),
        None => (10, digits),
    };
    let text: String = digits.chars().take_while(char::is_ascii_digit).collect();
    let number = i32::from_str_radix(&text, radix);
    number
        .map(|value| if negative { -value } else { value })
        .unwrap_or_else(|_| panic!("the value of {name} in the header is a number: {text}"))
}

#[test]
fn the_codes_match_the_header() {
    for (name, value) in [("INUIT_DRAWN", DRAWN), ("INUIT_UNCHANGED", UNCHANGED), ("INUIT_BAD_DATA", BAD_DATA)] {
        assert_eq!(written(name), value, "the value of {name} in the header");
    }
    for (name, value) in [
        ("INUIT_KEY_BACKSPACE", KEY_BACKSPACE),
        ("INUIT_KEY_DELETE", KEY_DELETE),
        ("INUIT_KEY_LEFT", KEY_LEFT),
        ("INUIT_KEY_RIGHT", KEY_RIGHT),
        ("INUIT_KEY_START", KEY_START),
        ("INUIT_KEY_END", KEY_END),
        ("INUIT_KEY_SELECT_ALL", KEY_SELECT_ALL),
        ("INUIT_KEY_ENTER", KEY_ENTER),
        ("INUIT_KEY_ESCAPE", KEY_ESCAPE),
        ("INUIT_KEY_TAB", KEY_TAB),
        ("INUIT_KEY_UP", KEY_UP),
        ("INUIT_KEY_DOWN", KEY_DOWN),
        ("INUIT_KEY_EXTEND", KEY_EXTEND),
    ] {
        assert_eq!(written(name), value, "the value of {name} in the header");
    }
}

#[test]
fn every_function_of_the_header_is_built() {
    let interface = include_str!("../src/capi.rs");
    // A declaration of the header starts with the type it gives back. A
    // comment mentions a function without a type in front of it.
    let declared: Vec<&str> = HEADER
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("inuit_view *inuit_android_") || line.starts_with("void inuit_android_") || line.starts_with("int inuit_android_"))
        .map(|line| line.split('(').next().unwrap().rsplit(' ').next().unwrap().trim_start_matches('*'))
        .collect();
    assert_eq!(declared.len(), 13, "the header declares thirteen functions: {declared:?}");
    for name in declared {
        assert!(interface.contains(&format!("fn {name}(")), "the interface defines {name}");
    }
}
