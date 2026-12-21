//! Text for Inuit, without a standard library.
//!
//! Text is laid out in two stages. Shaping turns each character into a glyph
//! and an advance, taken from the font's character map and horizontal metrics.
//! Line breaking then decides where each line ends: at a space when the next
//! word does not fit, and inside a word that is longer than a line.
//!
//! A glyph is drawn from a mask: one byte of coverage for each device pixel.
//! [`rasterize`] makes masks from the font's outlines, on a host or in a
//! guest, so the same font gives the same masks everywhere. An [`Atlas`] can
//! keep them for a host that has `alloc`.
//!
//! Shaping here is plain: it applies no ligatures, no pair kerning and no
//! marks. Text in Latin scripts reads correctly; scripts that need OpenType
//! shaping do not get it yet.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]

#[cfg(feature = "atlas")]
extern crate alloc;

use inuit_core::scratch::{Full, Scratch, ScratchVec};
use ttf_parser::GlyphId;

/// The font could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontError {
    /// The bytes are not a TrueType or OpenType font, or `index` names no face.
    BadFont,
}

/// The weight axis of a variable font.
const WEIGHT: ttf_parser::Tag = ttf_parser::Tag(u32::from_be_bytes(*b"wght"));

/// One face of a font file, read for its metrics.
///
/// A variable font is set to `weight`. A font that is not variable keeps its
/// own weight, whatever `weight` says.
///
/// All sizes are in ems: multiply by the font size in device pixels.
pub struct Face<'a> {
    face: ttf_parser::Face<'a>,
    per_unit: f32,
    ascent: f32,
    descent: f32,
    line_gap: f32,
}

impl<'a> Face<'a> {
    /// Reads face number `index` of a font file.
    pub fn new(data: &'a [u8], index: u32, weight: u16) -> Result<Self, FontError> {
        let mut face = ttf_parser::Face::parse(data, index).map_err(|_| FontError::BadFont)?;
        if face.is_variable() {
            let _ = face.set_variation(WEIGHT, f32::from(weight));
        }
        let per_unit = 1.0 / f32::from(face.units_per_em().max(1));
        let ascent = f32::from(face.ascender()) * per_unit;
        let descent = f32::from(face.descender()) * per_unit;
        let line_gap = f32::from(face.line_gap()) * per_unit;
        Ok(Self { face, per_unit, ascent, descent, line_gap })
    }

    /// The glyph for a character. Glyph 0 means the font has none.
    pub fn glyph(&self, ch: char) -> u16 {
        self.face.glyph_index(ch).map(|glyph| glyph.0).unwrap_or(0)
    }

    /// How far the pen moves after a glyph, in ems.
    pub fn advance(&self, glyph: u16) -> f32 {
        self.face.glyph_hor_advance(GlyphId(glyph)).map_or(0.0, |advance| f32::from(advance) * self.per_unit)
    }

    /// How far a glyph's ink starts from the pen, in ems.
    pub fn bearing(&self, glyph: u16) -> f32 {
        self.face
            .glyph_hor_side_bearing(GlyphId(glyph))
            .map_or(0.0, |bearing| f32::from(bearing) * self.per_unit)
    }

    /// The distance from the baseline to the top of a line, in ems.
    pub fn ascent(&self) -> f32 {
        self.ascent
    }

    /// The distance from the baseline to the bottom of a line, in ems. It is
    /// negative.
    pub fn descent(&self) -> f32 {
        self.descent
    }

    /// The height the font gives a line, in ems.
    pub fn line_height(&self) -> f32 {
        self.ascent - self.descent + self.line_gap
    }

    /// Device pixels in one font unit at a size of `px` pixels per em.
    pub(crate) fn scale(&self, px: f32) -> f32 {
        self.per_unit * px
    }

    /// Reads a glyph's outline through a builder.
    pub(crate) fn outline_glyph(&self, glyph: u16, builder: &mut impl ttf_parser::OutlineBuilder) {
        let _ = self.face.outline_glyph(GlyphId(glyph), builder);
    }

    /// True when the face is drawn with thick strokes, such as a bold face.
    pub fn is_bold(&self) -> bool {
        self.face.is_bold()
    }

    /// True when the face slants, such as an italic or oblique face.
    pub fn is_italic(&self) -> bool {
        !matches!(self.face.style(), ttf_parser::Style::Normal)
    }

    /// True when the font's outlines can be read: a font has outlines that
    /// this crate does not read, and then every glyph would be empty.
    pub fn has_outlines(&self) -> bool {
        self.face.glyph_bounding_box(GlyphId(self.glyph('R'))).is_some()
    }

    /// True when the font changed with `weight`, as a variable font does.
    pub fn is_variable(&self) -> bool {
        self.face.is_variable()
    }
}

/// One glyph on a line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The glyph in the font.
    pub glyph: u16,
    /// Where the glyph's pen starts, in device pixels from the left of the text.
    pub x: f32,
    /// The baseline of the glyph's line, in device pixels from the top of the text.
    pub baseline: f32,
}

/// Text that has been laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextLayout<'a> {
    /// The width of the widest line, in device pixels.
    pub width: f32,
    /// The height of the text, in device pixels.
    pub height: f32,
    /// The number of lines.
    pub lines: u32,
    /// The glyphs in reading order.
    pub glyphs: &'a [Placed],
}

/// One character after shaping.
#[derive(Clone, Copy, Debug, Default)]
struct Shaped {
    glyph: u16,
    advance: f32,
    x: f32,
    line: u32,
    space: bool,
    /// A line may end after this character when a word is too long for a line.
    soft: bool,
    /// A line always ends after this character.
    newline: bool,
}

/// Lays out `text` in a font of `px` device pixels per em.
///
/// A line is at most `max_width` device pixels wide. [`f32::INFINITY`] lets
/// every line grow. The height of a line is the height the font gives it.
pub fn layout<'a>(
    face: &Face<'_>,
    text: &str,
    px: f32,
    max_width: f32,
    scratch: &mut Scratch<'a>,
) -> Result<TextLayout<'a>, Full> {
    // A space moves the pen by the width of the space glyph, as every other
    // character does.
    let space_glyph = face.glyph(' ');
    let mut shaped = ScratchVec::<Shaped>::with_capacity(scratch, text.len())?;
    for ch in text.chars() {
        let newline = ch == '\n';
        let tab = ch == '\t';
        let space = ch == ' ' || tab;
        let control = ch.is_control() && !newline && !space;
        let glyph = if newline || control { 0 } else if space { space_glyph } else { face.glyph(ch) };
        let advance = if newline || control {
            0.0
        } else if tab {
            face.advance(space_glyph) * 4.0 * px
        } else {
            face.advance(glyph) * px
        };
        // A quote, a comma, a colon, a hyphen or a slash ends a piece of a long
        // word, so a line may break there.
        let soft = matches!(ch, '"' | ',' | ':' | '-' | '/');
        shaped.push(scratch, Shaped { glyph, advance, space, soft, newline, ..Shaped::default() })?;
    }

    let mut line = 0u32;
    let mut line_start = 0usize;
    let mut word_start = 0usize;
    let mut pen = 0.0f32;
    // The width of the current line up to its last character that is not a space.
    let mut ink = 0.0f32;
    let mut after_space = 0.0f32;
    // Where a long word may be cut: after its last mark, and the pen there.
    let mut cut: Option<(usize, f32)> = None;
    let mut widest = 0.0f32;
    for index in 0..shaped.len() {
        let item = shaped.as_slice()[index];
        if item.newline {
            widest = widest.max(ink);
            ink = 0.0;
            line += 1;
            pen = 0.0;
            line_start = index + 1;
            word_start = index + 1;
            cut = None;
            continue;
        }
        if pen + item.advance > max_width && index > line_start {
            if word_start > line_start {
                // The word moves to the next line whole, and the space before
                // it stays behind on the line above.
                for moved in shaped.as_mut_slice()[word_start..index].iter_mut() {
                    moved.line += 1;
                    moved.x -= after_space;
                }
                widest = widest.max(ink);
                line += 1;
                pen -= after_space;
                ink = pen;
                line_start = word_start;
                cut = None;
            } else if let Some((at, width)) = cut.filter(|(at, _)| *at > line_start && *at < index) {
                // The word is longer than a line, so it breaks after its last
                // mark, which keeps a quoted identifier whole where that fits.
                for moved in shaped.as_mut_slice()[at..index].iter_mut() {
                    moved.line += 1;
                    moved.x -= width;
                }
                widest = widest.max(width);
                line += 1;
                pen -= width;
                ink = pen;
                line_start = at;
                word_start = at;
                cut = None;
            } else {
                // The word is longer than a line, so it breaks here.
                widest = widest.max(ink);
                line += 1;
                pen = 0.0;
                ink = 0.0;
                line_start = index;
                word_start = index;
                cut = None;
            }
        }
        let item = &mut shaped.as_mut_slice()[index];
        item.x = pen;
        item.line = line;
        pen += item.advance;
        if item.space {
            word_start = index + 1;
            after_space = pen;
            cut = None;
        } else {
            ink = pen;
            if item.soft {
                cut = Some((index + 1, pen));
            }
        }
    }
    widest = widest.max(ink);

    let line_height = face.line_height() * px;
    let ascent = face.ascent() * px;
    let mut glyphs = ScratchVec::<Placed>::with_capacity(scratch, shaped.len())?;
    for item in shaped.into_slice() {
        if item.space || item.newline {
            continue;
        }
        glyphs.push(
            scratch,
            Placed { glyph: item.glyph, x: item.x, baseline: item.line as f32 * line_height + ascent },
        )?;
    }
    Ok(TextLayout { width: widest, height: (line + 1) as f32 * line_height, lines: line + 1, glyphs: glyphs.into_slice() })
}

/// Something that measures text for the layout engine.
pub trait TextMeasurer {
    /// Lays out text of `px` device pixels per em in the weight `weight`.
    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        weight: u16,
        max_width: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full>;

    /// The size of a picture in pixels, when the measurer knows it.
    fn image_size(&mut self, _name: &str) -> Option<(f32, f32)> {
        None
    }
}

/// Measures every text with one face.
pub struct SingleFace<'a, 'f>(pub &'f Face<'a>);

impl TextMeasurer for SingleFace<'_, '_> {
    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        _weight: u16,
        max_width: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        layout(self.0, text, px, max_width, scratch)
    }
}

pub mod raster;

#[cfg(feature = "atlas")]
pub mod atlas;

#[cfg(feature = "atlas")]
pub use atlas::{Atlas, AtlasPage};

/// A glyph's mask and where it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphMask {
    /// The page of the atlas that holds the mask. `NO_PAGE` means the glyph
    /// has no ink and draws nothing.
    pub page: u32,
    /// The top left of the mask in its page, in pixels.
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// The mask's left edge, in device pixels from the glyph's pen.
    pub left: i32,
    /// The mask's top edge, in device pixels above the baseline.
    pub top: i32,
}

impl GlyphMask {
    /// The page of a glyph with no ink.
    pub const NO_PAGE: u32 = u32::MAX;

    /// A mask for a glyph with no ink.
    pub const EMPTY: Self = Self {
        page: Self::NO_PAGE,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
        left: 0,
        top: 0,
    };

    /// True when the glyph draws nothing.
    pub fn is_empty(&self) -> bool {
        self.page == Self::NO_PAGE
    }
}

/// Something that gives the mask of a glyph.
pub trait MaskSource<'a> {
    /// The mask of a glyph in a font of `px` device pixels per em and a weight.
    /// Masks are kept in the arena for as long as it lives.
    fn mask(&mut self, glyph: u16, px: f32, weight: u16, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full>;
}

#[derive(Clone, Copy)]
/// One page of glyph masks.
pub struct MaskPage<'a> {
    pub width: u32,
    pub height: u32,
    /// One byte of coverage for each pixel, a row at a time.
    pub pixels: &'a [u8],
}

#[derive(Clone, Copy)]
/// One page of a picture: red, green, blue and alpha for each pixel.
pub struct RgbaPage<'a> {
    pub width: u32,
    pub height: u32,
    pub pixels: &'a [u8],
}

/// Reads a pixel of a page of a picture. Pixels outside the page are clear.
pub fn rgba(page: &RgbaPage<'_>, x: i32, y: i32) -> [u8; 4] {
    if x < 0 || y < 0 || x >= page.width as i32 || y >= page.height as i32 {
        return [0; 4];
    }
    let at = (y as usize * page.width as usize + x as usize) * 4;
    match page.pixels.get(at..at + 4) {
        Some(pixel) => [pixel[0], pixel[1], pixel[2], pixel[3]],
        None => [0; 4],
    }
}

/// Reads a pixel of a page. Pixels outside the page are clear.
pub fn sample(page: &MaskPage<'_>, x: i32, y: i32) -> u8 {
    if x < 0 || y < 0 || x >= page.width as i32 || y >= page.height as i32 {
        return 0;
    }
    let at = y as usize * page.width as usize + x as usize;
    match page.pixels.get(at) {
        Some(value) => *value,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inuit_core::scratch::Scratch;

    /// A font from the machine the tests run on. The tests are skipped where
    /// it is not there.
    fn font() -> Option<Vec<u8>> {
        std::fs::read("/System/Library/Fonts/Supplemental/Arial.ttf").ok()
    }

    #[test]
    fn metrics_come_from_the_font() {
        let Some(data) = font() else { return };
        let face = Face::new(&data, 0, 400).unwrap();
        assert!(face.glyph('A') > 0 && face.glyph('\u{1}') == 0);
        let advance = face.advance(face.glyph('A'));
        assert!(advance > 0.6 && advance < 0.8, "{advance}");
        assert!(face.ascent() > 0.8 && face.ascent() < 1.0);
        assert!(face.descent() < 0.0 && face.descent() > -0.3);
        assert!(face.line_height() > 1.0 && face.line_height() < 1.2);
    }

    #[test]
    fn text_keeps_to_its_width_and_breaks_inside_a_long_word() {
        let Some(data) = font() else { return };
        let face = Face::new(&data, 0, 400).unwrap();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        let one = layout(&face, "aaa bbb", 20.0, f32::INFINITY, &mut scratch).unwrap();
        assert_eq!((one.lines, one.glyphs.len()), (1, 6));
        let two = layout(&face, "aaa bbb", 20.0, one.width - 1.0, &mut scratch).unwrap();
        assert_eq!(two.lines, 2);
        assert!(two.glyphs.iter().take(3).all(|g| g.baseline < 20.0));
        assert!(two.glyphs.iter().skip(3).all(|g| g.baseline > 20.0));
        let long = layout(&face, "aaaaaaaaaaaaaaaaaaaa", 20.0, 60.0, &mut scratch).unwrap();
        assert!(long.width <= 60.0 + 14.0, "{}", long.width);
        assert_eq!(long.lines, 4);
    }

    #[test]
    fn a_space_moves_the_pen_by_the_width_of_the_space_glyph() {
        let Some(data) = font() else { return };
        let face = Face::new(&data, 0, 400).unwrap();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        // In Arial a space is 278 units of a thousand, an `n` is 556.
        let space = layout(&face, "n n", 100.0, f32::INFINITY, &mut scratch).unwrap().width
            - 2.0 * layout(&face, "n", 100.0, f32::INFINITY, &mut scratch).unwrap().width;
        assert!((space - 27.8).abs() < 0.3, "a space moves {space}");
    }

    #[test]
    fn a_long_word_breaks_after_its_marks() {
        let Some(data) = font() else { return };
        let face = Face::new(&data, 0, 400).unwrap();
        let mut buffer = [0u8; 8192];
        let mut scratch = Scratch::new(&mut buffer);
        // The line is 700 wide. The text is broken after its second quote, so
        // the identifier, with the quote that closes it, starts a line of its own.
        let laid = layout(&face, "\"id\":\"abcdefghij\"", 100.0, 700.0, &mut scratch).unwrap();
        let second: Vec<f32> = laid.glyphs.iter().filter(|g| g.baseline > 100.0).map(|g| g.x).collect();
        assert_eq!(laid.lines, 2, "{:?}", laid.glyphs);
        assert_eq!(second.first(), Some(&0.0));
        assert_eq!(second.len(), 11, "{second:?}");
    }

    #[test]
    fn a_glyph_has_ink_inside_its_box_and_none_outside() {
        let Some(data) = font() else { return };
        let face = Face::new(&data, 0, 400).unwrap();
        let mut buffer = [0u8; 16 * 1024];
        let mut scratch = Scratch::new(&mut buffer);
        let outline = raster::outline(&face, face.glyph('A'), 40.0, &mut scratch).unwrap();
        let mask = raster::rasterize(&outline, &mut scratch).unwrap();
        assert!(mask.width > 20 && mask.height > 25, "{} by {}", mask.width, mask.height);
        let ink: u32 = mask.pixels.iter().map(|p| u32::from(*p)).sum();
        assert!(ink > 45_000 && ink < 80_000, "ink {ink}");
        // The top-left pixel of an A is outside the glyph.
        assert_eq!(mask.pixels[0], 0);
    }

    #[test]
    #[cfg(feature = "atlas")]
    fn an_atlas_keeps_each_mask_once() {
        let Some(data) = font() else { return };
        let face = Face::new(&data, 0, 400).unwrap();
        let mut buffer = [0u8; 16 * 1024];
        let mut scratch = Scratch::new(&mut buffer);
        let mut atlas = atlas::Atlas::new(&data, 0, 128);
        let first = atlas.mask(face.glyph('A'), 20.0, 400, &mut scratch).unwrap();
        let again = atlas.mask(face.glyph('A'), 20.0, 400, &mut scratch).unwrap();
        assert_eq!(first, again);
    }
}

/// Glyph masks kept in the caller's arena, one page for each mask.
///
/// An [`Atlas`] needs `alloc`. This source needs none, so a guest with no
/// allocator uses it. A glyph is drawn once for each size it is asked for. The
/// masks are found by a linear search, which suits a screen's few hundred
/// glyphs. The face is one face: a font that is not variable gives every weight
/// the same glyphs.
pub struct ScratchMasks<'a, 'f> {
    face: &'f Face<'f>,
    pages: ScratchVec<'a, MaskPage<'a>>,
    keys: ScratchVec<'a, ((u16, u16), GlyphMask)>,
}

impl<'a, 'f> ScratchMasks<'a, 'f> {
    /// An empty source for one face. Its lists live in the arena.
    pub fn new(face: &'f Face<'f>, scratch: &mut Scratch<'a>) -> Result<Self, Full> {
        Ok(Self { face, pages: ScratchVec::new(scratch)?, keys: ScratchVec::new(scratch)? })
    }

    /// The pages drawn so far. Each mask has a page of its own.
    pub fn pages(&self) -> &[MaskPage<'_>] {
        self.pages.as_slice()
    }
}

impl<'a, 'f> MaskSource<'a> for ScratchMasks<'a, 'f> {
    fn mask(&mut self, glyph: u16, px: f32, _weight: u16, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        // The size is kept to a sixteenth of a pixel, so a glyph drawn twice
        // gives one mask.
        let key = (glyph, (px * 16.0 + 0.5) as u16);
        if let Some((_, held)) = self.keys.as_slice().iter().find(|(held, _)| *held == key) {
            return Ok(*held);
        }
        let outline = raster::outline(self.face, glyph, px, scratch)?;
        if outline.width == 0 || outline.height == 0 {
            return Ok(GlyphMask::EMPTY);
        }
        let mask = raster::rasterize(&outline, scratch)?;
        let page = self.pages.len() as u32;
        self.pages.push(scratch, MaskPage { width: mask.width, height: mask.height, pixels: mask.pixels })?;
        let packed = GlyphMask {
            page,
            x: 0,
            y: 0,
            width: mask.width,
            height: mask.height,
            left: mask.left,
            top: mask.top,
        };
        self.keys.push(scratch, (key, packed))?;
        Ok(packed)
    }
}
