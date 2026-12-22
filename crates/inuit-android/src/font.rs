//! The fonts of the system that lend a glyph when the fonts of a screen lack
//! one.
//!
//! A screen is drawn with the fonts a program gives it, or with the font of the
//! phone. Neither holds every character of every language: Geist has no
//! Chinese, and Roboto has no Japanese. For a character that none of them
//! draws, Inuit tries the fonts the system keeps for those languages, which are
//! under `/system/fonts` and need no SDK to read. Inuit still makes the glyph
//! masks itself. A file that a phone does not have is skipped.

use std::sync::LazyLock;

use inuit_text::Face;

/// A file of the system and a character that none of the earlier fonts draws,
/// in the order they are tried. The first is the collection of Noto for
/// Chinese, Japanese and Korean, and the second is the colour font of the emoji.
const FALLBACK: [(&str, char); 9] = [
    ("/system/fonts/NotoSansCJK-Regular.ttc", '你'),
    ("/system/fonts/NotoColorEmoji.ttf", '\u{1F600}'),
    ("/system/fonts/NotoNaskhArabic-Regular.ttf", '\u{0639}'),
    ("/system/fonts/NotoSansDevanagari-VF.ttf", '\u{0915}'),
    ("/system/fonts/NotoSansHebrew-Regular.ttf", '\u{05D0}'),
    ("/system/fonts/NotoSansBengali-VF.ttf", '\u{0995}'),
    ("/system/fonts/NotoSansThai-Regular.ttf", '\u{0E01}'),
    ("/system/fonts/NotoSansArmenian-VF.ttf", '\u{0531}'),
    ("/system/fonts/NotoSansEthiopic-VF.ttf", '\u{1200}'),
];

/// The faces of the collection for Chinese, Japanese and Korean, in the order
/// they are tried. The face for Simplified Chinese is the third of it.
const CJK: [u32; 8] = [2, 0, 1, 3, 4, 5, 6, 7];

/// Lends every font of the system that it can read to the host, after the
/// fonts the host already has. The files are read once for the program.
pub(crate) fn add_fallbacks(host: &mut inuit::Host) {
    static FONTS: LazyLock<Vec<(Vec<u8>, u32)>> = LazyLock::new(|| {
        FALLBACK
            .iter()
            .filter_map(|(path, sample)| {
                let bytes = std::fs::read(path).ok()?;
                let faces: &[u32] = if path.ends_with("NotoSansCJK-Regular.ttc") { &CJK } else { &[0] };
                // The first faces of a collection can be subsets for small
                // screens, so a face is taken only when it draws the character.
                let index = faces.iter().copied().find(|&index| {
                    Face::new(&bytes, index, 400).is_ok_and(|face| {
                        !face.is_italic() && !face.is_bold() && face.glyph(*sample) != 0 && (face.has_outlines() || face.has_colour())
                    })
                })?;
                Some((bytes, index))
            })
            .collect()
    });
    for (bytes, index) in FONTS.iter() {
        // A font that cannot be lent is left out: the screen is drawn with the
        // fonts the host has.
        let _ = host.borrow_fallback(bytes, *index);
    }
}
