//! The default font of the phone and fallbacks for missing glyphs.
//!
//! Inuit reads a font with its own reader, from the bytes of a TrueType or
//! OpenType file. On iOS and Mac Catalyst the file of the system font is found
//! through CoreText, which is the font service of the system. The outlines of
//! the system font do not open in Inuit's reader, on macOS and alike on iOS, so
//! Inuit then takes the next font file of the system whose outlines it can read.
//! In both cases Inuit still makes the glyph masks itself.

use std::sync::LazyLock;
use inuit_text::Face;
use objc2_foundation::{NSData, NSDataReadingOptions, NSString};
use objc2_core_foundation::{CFString, CFURL, CFURLPathStyle};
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
    if let Some(path) = font_file(".AppleSystemUIFont") {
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

/// The file of a system face, as CoreText names it.
fn font_file(name: &str) -> Option<String> {
    let name = CFString::from_str(name);
    // SAFETY: the name is a valid string, the size is finite, and a null matrix
    // asks for no transform.
    let font = unsafe { CTFont::with_name(&name, 17.0, std::ptr::null()) };
    // SAFETY: the font is valid and the attribute is a static string CoreText defines.
    let url = unsafe { font.attribute(kCTFontURLAttribute) }?;
    let url = url.downcast::<CFURL>().ok()?;
    // The simulator runtime's name contains a space, escaped in the URL.
    let path = url.file_system_path(CFURLPathStyle::CFURLPOSIXPathStyle)?;
    Some(path.to_string())
}

/// Share the system font mappings across screens. Some versions of PingFang
/// have outlines the reader cannot open; Hiragino also covers common Han.
pub fn add_fallbacks(host: &mut inuit::Host) -> Result<(), String> {
    static FONTS: LazyLock<Vec<(&'static [u8], u32)>> = LazyLock::new(|| {
        // The first faces of a collection can be subsets for small screens.
        // Check coverage as well as outlines before accepting a face.
        [("Helvetica", '\u{2006}'), ("PingFangSC-Regular", '汉'), ("HiraginoSans-W3", '拼'), ("AppleSDGothicNeo-Regular", '한')]
            .into_iter().filter_map(|(name, sample)| {
                let path = font_file(name)?;
                let data = NSData::dataWithContentsOfFile_options_error(&NSString::from_str(&path), NSDataReadingOptions::MappedIfSafe).ok()?;
                // SAFETY: the data is immutable and maps a read-only system file.
                let bytes = unsafe { data.as_bytes_unchecked() };
                let index = (0..32).find(|&i| Face::new(bytes, i, 400).is_ok_and(|face| {
                    !face.is_italic() && !face.is_bold() && face.glyph(sample) != 0 && face.has_outlines()
                }))?;
                // SAFETY: keep one immutable mapping for the lifetime of the process.
                let bytes = unsafe { Box::leak(Box::new(data)).as_bytes_unchecked() };
                Some((bytes, index))
            }).collect()
    });
    for &(bytes, index) in FONTS.iter() {
        host.borrow_fallback(bytes, index)?;
    }
    Ok(())
}

/// The first face of a font file from `from` on that stands upright and whose
/// outlines the reader of Inuit can open.
fn upright_face(data: &[u8], from: u32) -> Option<u32> {
    (from..from + 8).find(|index| Face::new(data, *index, 400).is_ok_and(|face| !face.is_italic() && face.has_outlines()))
}
