//! The structures and the codes of `include/inuit_ios.h` are the ones the
//! library is built with.
//!
//! The header is read as text and laid out as a C compiler lays it out, with
//! the sizes of the types of this build. A change to the header that the code
//! does not follow, or the other way round, fails here.

use core::mem::{align_of, offset_of, size_of};

use inuit_ios::interface::{Font, Fonts, Rect, BAD_DATA, DRAWN, UNCHANGED};

const HEADER: &str = include_str!("../include/inuit_ios.h");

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
                "float" | "uint32_t" => (4, 4),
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
    agrees::<Rect>("inuit_rect", &[("x", offset_of!(Rect, x)), ("y", offset_of!(Rect, y)), ("width", offset_of!(Rect, width)), ("height", offset_of!(Rect, height))]);
    agrees::<Font>("inuit_font", &[("file", offset_of!(Font, file)), ("length", offset_of!(Font, length)), ("face", offset_of!(Font, face))]);
    agrees::<Fonts>("inuit_fonts", &[("sans", offset_of!(Fonts, sans)), ("bold", offset_of!(Fonts, bold)), ("mono", offset_of!(Fonts, mono))]);
}

#[test]
fn the_codes_match_the_header() {
    for (name, value) in [("INUIT_DRAWN", DRAWN), ("INUIT_UNCHANGED", UNCHANGED), ("INUIT_BAD_DATA", BAD_DATA)] {
        let at = HEADER.find(&format!("{name} = ")).unwrap_or_else(|| panic!("the header has no {name}"));
        let written: i32 = HEADER[at + name.len() + 3..].split(|c: char| !c.is_ascii_digit() && c != '-').next().unwrap().parse().expect("a number");
        assert_eq!(written, value, "the value of {name} in the header");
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
        .filter(|line| {
            line.starts_with("inuit_view *inuit_ios_") || line.starts_with("void inuit_ios_") || line.starts_with("int inuit_ios_")
        })
        .map(|line| line.split('(').next().unwrap().rsplit(' ').next().unwrap().trim_start_matches('*'))
        .collect();
    assert_eq!(declared.len(), 4, "the header declares four functions: {declared:?}");
    for name in declared {
        assert!(interface.contains(&format!("fn {name}(")), "the interface defines {name}");
    }
}
