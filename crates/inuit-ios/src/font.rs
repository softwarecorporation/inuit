//! The font of the phone, when a program gives none.
//!
//! Inuit reads a font with its own reader, from the bytes of a TrueType or
//! OpenType file. On iOS and Mac Catalyst the file of the system font is found
//! through CoreText, which is the font service of the system. The outlines of
//! the system font do not open in Inuit's reader, on macOS and alike on iOS, so
//! Inuit then takes the next font file of the system whose outlines it can read.
//! In both cases Inuit still makes the glyph masks itself.

use inuit_text::Face;
use objc2_core_foundation::{CFString, CFURL};
use objc2_core_text::{kCTFontURLAttribute, CTFont};

/// The font files that are read when the system font cannot be, in the order
/// they are tried. The first three are on iOS, and the last two are on macOS,
/// which a Mac running Mac Catalyst has.
const FALLBACK: [&str; 5] = [
    "/System/Library/Fonts/Core/Helvetica.ttc",
    "/System/Library/Fonts/Core/NewYork.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/CoreUI/SFUIRounded.ttf",
];

/// The default font of the phone: its bytes, and the face of it that draws.
///
/// The system font is taken only when its outlines can be read. A font is asked
/// for from CoreText first, and then the files of [`FALLBACK`] are read in
/// order, so the screen is drawn with a font of the phone and not with nothing.
pub fn system_font() -> Result<(Vec<u8>, u32), String> {
    if let Some(path) = system_font_file() {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Some(face) = upright_face(&bytes, 0) {
                return Ok((bytes, face));
            }
        }
    }
    for path in FALLBACK {
        let Ok(bytes) = std::fs::read(path) else { continue };
        if let Some(face) = upright_face(&bytes, 0) {
            return Ok((bytes, face));
        }
    }
    Err("no font of the phone could be read; give Inuit a TrueType or OpenType file".into())
}

/// The file of the system font, as CoreText names it.
fn system_font_file() -> Option<String> {
    let name = CFString::from_str(".AppleSystemUIFont");
    // SAFETY: the name is a valid string, the size is finite, and a null matrix
    // asks for no transform.
    let font = unsafe { CTFont::with_name(&name, 17.0, std::ptr::null()) };
    // SAFETY: the font is valid and the attribute is a static string CoreText defines.
    let url = unsafe { font.attribute(kCTFontURLAttribute) }?;
    let url = url.downcast::<CFURL>().ok()?;
    let path = url.path()?;
    Some(path.to_string())
}

/// The first face of a font file from `from` on that stands upright and whose
/// outlines the reader of Inuit can open.
fn upright_face(data: &[u8], from: u32) -> Option<u32> {
    (from..from + 8).find(|index| Face::new(data, *index, 400).is_ok_and(|face| !face.is_italic() && face.has_outlines()))
}
