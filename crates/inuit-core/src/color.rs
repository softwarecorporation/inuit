//! Colours as one 32-bit word, and the Crepuscularity notation for them.

/// A colour with red, green, blue and alpha channels of 8 bits each, in that
/// order: `0xRRGGBBAA`. Alpha of 255 is opaque and 0 is invisible.
pub type Color = u32;

/// A colour from channels of 0 to 255.
pub const fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Color {
    ((red as u32) << 24) | ((green as u32) << 16) | ((blue as u32) << 8) | alpha as u32
}

/// The alpha channel, from 0 to 255.
pub const fn alpha(color: Color) -> u8 {
    color as u8
}

/// Reads a colour written as `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
///
/// Crepuscularity writes colours in View IR in this notation. `transparent`
/// is clear. Any other name, such as `red`, is not read: Inuit would have to
/// keep a table of names in step with Crepuscularity, so the caller reports it
/// and uses its own default.
pub fn from_hex(text: &str) -> Option<Color> {
    if text.eq_ignore_ascii_case("transparent") {
        return Some(0);
    }
    let digits = text.strip_prefix('#')?.as_bytes();
    if digits.iter().any(|d| !d.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |d: u8| (d as char).to_digit(16).unwrap_or(0) as u8;
    let pair = |a: u8, b: u8| digit(a) * 16 + digit(b);
    let wide = |d: u8| digit(d) * 17;
    match digits {
        [r, g, b] => Some(rgba(wide(*r), wide(*g), wide(*b), 255)),
        [r, g, b, a] => Some(rgba(wide(*r), wide(*g), wide(*b), wide(*a))),
        [r1, r2, g1, g2, b1, b2] => {
            Some(rgba(pair(*r1, *r2), pair(*g1, *g2), pair(*b1, *b2), 255))
        }
        [r1, r2, g1, g2, b1, b2, a1, a2] => Some(rgba(
            pair(*r1, *r2),
            pair(*g1, *g2),
            pair(*b1, *b2),
            pair(*a1, *a2),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_notations_and_transparent() {
        assert_eq!(from_hex("#abc"), Some(rgba(0xaa, 0xbb, 0xcc, 255)));
        assert_eq!(from_hex("#abcd"), Some(rgba(0xaa, 0xbb, 0xcc, 0xdd)));
        assert_eq!(from_hex("#e4e4e7"), Some(rgba(0xe4, 0xe4, 0xe7, 255)));
        assert_eq!(from_hex("#e4e4e780"), Some(rgba(0xe4, 0xe4, 0xe7, 0x80)));
        assert_eq!(from_hex("transparent"), Some(0));
    }

    #[test]
    fn names_and_malformed_values_are_not_colours() {
        assert_eq!(from_hex("red"), None);
        assert_eq!(from_hex("#12345"), None);
        assert_eq!(from_hex("#zzzzzz"), None);
        assert_eq!(from_hex("e4e4e7"), None);
    }
}
