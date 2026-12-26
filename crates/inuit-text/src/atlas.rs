//! An atlas that keeps glyph masks for a host with `alloc`.

use crate::raster::{self, Mask};
use crate::{Face, FontError, GlyphMask, MaskPage, MaskSource, Placed, BOLD_FROM};
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use inuit_core::scratch::{Full, Scratch};
use inuit_core::tree::{Family, FontAxes};

#[path = "colour.rs"]
mod colour;

// Cached glyphs keep their atlas page number until the host assembles a
// frame. Picture pages count from the high bit, apart from coverage pages.
const PICTURE: u32 = GlyphMask::PICTURE;

// BTreeMap needs an ordered key. Preserve absent coordinates separately from zero.
type AxisKey = [Option<i32>; 4];
type Key = (Family, u16, u16, u16, u16, AxisKey, u8);

fn key(family: Family, fallback: u16, glyph: u16, px: f32, weight: u16, axes: FontAxes, phase: u8) -> Key {
    // Sizes share a cache entry to a sixteenth of a pixel.
    (family, fallback, glyph, (px * 16.0 + 0.5) as u16, weight, axis_key(axes), phase)
}

// The line starts on a whole device pixel, so workers need only the relative pen.
fn phase(x: f32) -> u8 {
    (((x - inuit_core::math::floor(x)) * 4.) as u8).min(3)
}

fn outline<'a>(face: &Face<'_>, glyph: u16, px: f32, phase: u8, scratch: &mut Scratch<'a>) -> Result<raster::Outline<'a>, Full> {
    if phase == 0 || px <= 0. { return raster::outline(face, glyph, px, scratch); }
    let shift = ttf_parser::Transform::new_translate(f32::from(phase) * 0.25 / face.scale(px), 0.);
    raster::transformed_outline(face, glyph, px, shift, scratch)
}

/// One independent coverage mask. Workers never touch the atlas pages.
pub struct RasterJob<'a, 'f> {
    face: &'a Face<'f>,
    glyph: u16,
    result: &'a mut Pending,
}

struct Pending {
    px: f32,
    phase: u8,
    mask: Option<(Mask<'static>, Vec<u8>)>,
}

impl RasterJob<'_, '_> {
    /// A glyph that exhausts worker storage is retried by the normal scene pass.
    pub fn rasterize(&mut self, scratch: &mut Scratch<'_>) -> Result<(), Full> {
        let outline = outline(self.face, self.glyph, self.result.px, self.result.phase, scratch)?;
        let Mask { width, height, left, top, pixels } = raster::rasterize(&outline, scratch)?;
        self.result.mask = Some((Mask { width, height, left, top, pixels: &[] }, pixels.to_vec()));
        Ok(())
    }
}

/// Speculative masks for one scene. Only a request from the scene packs a
/// mask, preserving paint order even for cached runs and clipped text.
pub struct Prepared<'a, 'f> {
    atlas: &'a mut Atlas<'f>,
    pending: BTreeMap<Key, Pending>,
    align_baselines: bool,
}

impl Prepared<'_, '_> {
    /// Align text blocks and floor their baselines for this scene only.
    pub fn align_baselines(&mut self) { self.align_baselines = true; }

    /// Collect unique misses without retaining the layout or its arena.
    pub fn add(&mut self, placed: &Placed, px: f32, weight: u16, family: Family, axes: FontAxes) {
        // Bound speculative storage even for large documents. Later misses
        // are still drawn through the ordinary path.
        if placed.fallback != 0 || self.pending.len() >= 256 { return; }
        let phase = if self.atlas.quarter_pixels { phase(placed.x) } else { 0 };
        let key = key(family, 0, placed.glyph, px, weight, axes, phase);
        if !self.atlas.cache.contains_key(&key) {
            self.pending.entry(key).or_insert(Pending { px, phase, mask: None });
        }
    }

    /// Resolve faces before lending them to workers. Colour and fallback
    /// fonts stay on the ordinary path, including their picture numbering.
    pub fn run(&mut self, minimum: usize, work: impl FnOnce(&mut [RasterJob<'_, '_>])) {
        if self.pending.len() < minimum {
            self.pending.clear();
            return;
        }
        let indices: Vec<_> = self.pending.keys().map(|&(family, _, _, _, weight, axes, _)| {
            let [width, slant, optical_size, italic] = axes;
            self.atlas.face_index(family, weight, FontAxes { width, slant, optical_size, italic }).ok()
        }).collect();
        let mut jobs: Vec<_> = self.pending.iter_mut().zip(indices).filter_map(|((&(_, _, glyph, ..), result), index)| {
            let face = &self.atlas.faces.get(index?)?.1;
            if face.has_colour() { return None; }
            Some(RasterJob { face, glyph, result })
        }).collect();
        if jobs.len() >= minimum { work(&mut jobs); }
        self.pending.retain(|_, item| item.mask.is_some());
    }
}

impl<'a> MaskSource<'a> for Prepared<'_, '_> {
    fn install_path(&mut self, page: MaskPage<'a>, scratch: &mut Scratch<'a>) -> Result<u32, Full> {
        self.atlas.install_path(page, scratch)
    }

    fn mask(&mut self, glyph: u16, px: f32, weight: u16, family: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.atlas.mask(glyph, px, weight, family, scratch)
    }

    fn placed_mask(&mut self, placed: &Placed, px: f32, weight: u16, family: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.variable_mask(placed, px, weight, family, FontAxes::default(), scratch)
    }

    fn quarter_pixels(&self) -> bool { self.atlas.quarter_pixels }

    fn aligned_line_gap(&mut self, family: Family, weight: u16, axes: FontAxes) -> Option<f32> {
        if !self.align_baselines { return None; }
        let index = self.atlas.face_index(family, weight, axes).ok()?;
        Some(self.atlas.faces.get(index)?.1.line_gap)
    }

    fn variable_mask(&mut self, placed: &Placed, px: f32, weight: u16, family: Family, axes: FontAxes, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        let phase = if self.quarter_pixels() { phase(placed.x) } else { 0 };
        let id = (placed.fallback, placed.glyph, phase);
        if self.pending.is_empty() {
            return self.atlas.mask_in(id, px, weight, family, axes, scratch);
        }
        let key = key(family, placed.fallback, placed.glyph, px, weight, axes, phase);
        if let Some(pending) = self.pending.remove(&key)
            && pending.px == px && let Some((mask, pixels)) = pending.mask
            && !self.atlas.cache.contains_key(&key)
        {
            let packed = if pixels.is_empty() { GlyphMask::EMPTY } else {
                self.atlas.pack(&Mask { pixels: &pixels, ..mask })?
            };
            self.atlas.cache.insert(key, packed);
            return Ok(packed);
        }
        self.atlas.mask_in(id, px, weight, family, axes, scratch)
    }
}

fn axis_key(FontAxes { width, slant, optical_size, italic }: FontAxes) -> AxisKey {
    [width, slant, optical_size, italic]
}

/// One page of an atlas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasPage {
    pub width: u32,
    pub height: u32,
    /// One byte of coverage for each pixel, a row at a time.
    pub data: Vec<u8>,
    /// Changed when a glyph is written or a path mask changes, so that a
    /// backend can tell whether the page changed since the last frame.
    pub mark: u64,
}

/// Glyph masks packed into square pages and one dedicated page per path.
///
/// Each mask is kept once per font, glyph, size, weight, family, axes and phase. Masks
/// go into pages from left to right in rows, in the order they are first
/// drawn. The sans font draws text unless a font was registered for its
/// serif or monospace family.
pub struct Atlas<'f> {
    quarter_pixels: bool,
    pages: Vec<AtlasPage>,
    // Path and glyph pages can be interleaved. Never renumber cached glyphs.
    glyph_page: Option<usize>,
    path_pages: Vec<usize>,
    path_cursor: usize,
    pictures: Vec<inuit_image::Image>,
    size: u32,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
    // A retained GPU texture can outlive a change of family fonts.
    revision: u64,
    cache: BTreeMap<Key, GlyphMask>,
    /// The sans font and the face of it that is drawn. A variable font gives
    /// every weight from here.
    sans: (&'f [u8], u32),
    /// The bold weight of the sans family and the face of it. It is read for
    /// the weights of [`BOLD_FROM`] and above when the sans font is not variable.
    bold: Option<(&'f [u8], u32)>,
    /// True when the sans font is variable and gives every weight itself.
    sans_variable: bool,
    /// The monospace font and the face of it, when one was given.
    mono: Option<(&'f [u8], u32)>,
    /// The serif font and the face of it, when one was given.
    serif: Option<(&'f [u8], u32)>,
    serif_variable: bool,
    serif_bold: Option<(&'f [u8], u32)>,
    /// A face for each family, weight and set of axes asked for so far.
    faces: Vec<((Family, u16, FontAxes), Face<'f>)>,
    fallbacks: Vec<(&'f [u8], u32)>,
    fallback_faces: BTreeMap<(u16, AxisKey), Vec<Face<'f>>>,
}

impl<'f> Atlas<'f> {
    /// Cache up to four horizontal variants per outline in prepared scenes.
    pub fn enable_quarter_pixels(&mut self) { self.quarter_pixels = true; }

    /// Begin a frame. Reuse path pages in installation order, keeping as
    /// many slots as the largest frame so far. Glyph pages stay in place.
    pub fn prepare(&mut self) -> Prepared<'_, 'f> {
        self.path_cursor = 0;
        Prepared { atlas: self, pending: BTreeMap::new(), align_baselines: false }
    }

    /// An atlas that draws from face number `index` of a font file, with pages
    /// `size` pixels wide and high. Every text and every weight is drawn with
    /// that font.
    pub fn new(data: &'f [u8], index: u32, size: u32) -> Self {
        Self::with_fonts(data, index, None, None, size)
    }

    /// An atlas with a sans font, its bold weight and its monospace font.
    ///
    /// Each is a font file and the face of it that is drawn. For a sans font
    /// that is not variable, `bold` is read for the weights of [`BOLD_FROM`]
    /// and above, and the sans font for the others. A variable sans font
    /// gives every weight itself, whichever bold file is named. Text of the
    /// serif family uses the sans family until [`Self::set_serif_font`] is
    /// called. Text of the monospace family uses the monospace font, or the
    /// sans font when there is none.
    pub fn with_fonts(
        data: &'f [u8],
        index: u32,
        bold: Option<(&'f [u8], u32)>,
        mono: Option<(&'f [u8], u32)>,
        size: u32,
    ) -> Self {
        Self {
            quarter_pixels: false,
            pages: Vec::new(),
            glyph_page: None,
            path_pages: Vec::new(),
            path_cursor: 0,
            pictures: Vec::new(),
            size,
            cursor_x: 0,
            cursor_y: 0,
            row_height: 0,
            revision: 0,
            cache: BTreeMap::new(),
            sans: (data, index),
            bold,
            sans_variable: Face::new(data, index, 400).is_ok_and(|face| face.is_variable()),
            mono,
            serif: None,
            serif_variable: false,
            serif_bold: None,
            faces: Vec::new(),
            fallbacks: Vec::new(),
            fallback_faces: BTreeMap::new(),
        }
    }

    /// Replaces the bold and monospace fonts without changing the registered
    /// serif font or fallback order. Previously packed masks are invalidated.
    pub fn set_family_fonts(&mut self, bold: Option<(&'f [u8], u32)>, mono: Option<(&'f [u8], u32)>) {
        let mut next = Self::with_fonts(self.sans.0, self.sans.1, bold, mono, self.size);
        next.quarter_pixels = self.quarter_pixels;
        next.revision = self.revision;
        next.serif = self.serif;
        next.serif_variable = self.serif_variable;
        next.serif_bold = self.serif_bold;
        next.fallbacks = core::mem::take(&mut self.fallbacks);
        *self = next;
    }

    /// Registers or replaces the serif font, keeping the other family fonts
    /// and fallback order. It takes priority over the sans bold font at every
    /// weight; a variable serif font is set to the requested weight.
    ///
    /// Success invalidates all previously packed masks and pictures. An
    /// invalid font or face index returns [`FontError::BadFont`] without
    /// changing the atlas.
    pub fn set_serif_font(&mut self, data: &'f [u8], index: u32) -> Result<(), FontError> {
        self.serif_variable = Face::new(data, index, 400)?.is_variable();
        self.serif = Some((data, index));
        self.set_family_fonts(self.bold, self.mono);
        Ok(())
    }

    /// Use this face at [`BOLD_FROM`] and above when the registered serif is static.
    pub fn set_serif_bold_font(&mut self, data: &'f [u8], index: u32) -> Result<(), FontError> {
        Face::new(data, index, BOLD_FROM)?;
        self.serif_bold = Some((data, index));
        self.set_family_fonts(self.bold, self.mono);
        Ok(())
    }

    /// Appends a font without changing the numbers of already packed masks.
    pub fn add_fallback(&mut self, data: &'f [u8], index: u32) -> Result<(), FontError> {
        Face::new(data, index, 400)?;
        if self.fallbacks.len() == usize::from(u16::MAX) {
            return Err(FontError::BadFont);
        }
        self.fallbacks.push((data, index));
        self.fallback_faces.clear();
        Ok(())
    }

    /// Fallbacks at the font's default coordinates apart from weight.
    pub fn fallback_faces(&mut self, weight: u16) -> &[Face<'f>] {
        self.fallback_faces_with_axes(weight, FontAxes::default())
    }

    /// The same faces serve both shaping and rasterization.
    pub fn fallback_faces_with_axes(&mut self, weight: u16, axes: FontAxes) -> &[Face<'f>] {
        if self.fallbacks.is_empty() {
            return &[];
        }
        self.fallback_faces.entry((weight, axis_key(axes))).or_insert_with(|| {
            self.fallbacks.iter().map(|&(data, index)| {
                Face::with_axes(data, index, weight, axes).expect("validated fallback font")
            }).collect()
        })
    }

    /// The pages drawn so far.
    pub fn pages(&self) -> &[AtlasPage] {
        &self.pages
    }

    /// A colour glyph's strike or rendered layers, or `None` for a coverage mask.
    pub fn picture(&self, page: u32) -> Option<crate::RgbaPage<'_>> {
        let image = self.pictures.get(page.checked_sub(PICTURE)? as usize)?;
        Some(crate::RgbaPage { width: image.width, height: image.height, pixels: &image.pixels })
    }

    pub fn has_pictures(&self) -> bool {
        !self.pictures.is_empty()
    }

    /// Read each instance of a family from its font on first use.
    fn face_index(&mut self, family: Family, weight: u16, axes: FontAxes) -> Result<usize, FontError> {
        let key = (family, weight, axes);
        if let Some(position) = self.faces.iter().position(|(held, _)| *held == key) {
            return Ok(position);
        }
        let (data, index) = self.font_of(family, weight);
        let face = Face::with_axes(data, index, weight, axes)?;
        self.faces.push((key, face));
        Ok(self.faces.len() - 1)
    }

    /// The font file and the face of it that draws a family at a weight.
    fn font_of(&self, family: Family, weight: u16) -> (&'f [u8], u32) {
        if family == Family::Serif && let Some(font) = self.serif {
            if weight >= BOLD_FROM && !self.serif_variable {
                return self.serif_bold.unwrap_or(font);
            }
            return font;
        }
        match family {
            Family::Mono => self.mono.unwrap_or(self.sans),
            Family::Sans | Family::Serif if weight >= BOLD_FROM && !self.sans_variable => self.bold.unwrap_or(self.sans),
            Family::Sans | Family::Serif => self.sans,
        }
    }

    /// Finds room for a mask in the pages and copies it there.
    fn pack(&mut self, mask: &Mask<'_>) -> Result<GlyphMask, Full> {
        if mask.width > self.size || mask.height > self.size {
            return Err(Full { needed: mask.width as usize * mask.height as usize });
        }
        // A mask that does not fit after the last one starts the next row.
        if self.cursor_x + mask.width > self.size {
            self.cursor_x = 0;
            self.cursor_y += self.row_height;
            self.row_height = 0;
        }
        // A mask that does not fit on the row starts a new page.
        let page = if let Some(page) = self.glyph_page && self.cursor_y + mask.height <= self.size {
            page
        } else {
            let page = self.pages.len();
            self.pages.push(AtlasPage {
                width: self.size,
                height: self.size,
                data: vec![0; (self.size * self.size) as usize],
                mark: 0,
            });
            self.glyph_page = Some(page);
            self.cursor_x = 0;
            self.cursor_y = 0;
            self.row_height = 0;
            page
        };
        let (x, y) = (self.cursor_x, self.cursor_y);
        let stride = self.size as usize;
        for row in 0..mask.height as usize {
            let from = row * mask.width as usize;
            let source = mask.pixels.get(from..from + mask.width as usize).unwrap_or(&[]);
            let to = (y as usize + row) * stride + x as usize;
            if let Some(target) = self.pages[page].data.get_mut(to..to + source.len()) {
                target.copy_from_slice(source);
            }
        }
        self.revision += 1;
        self.pages[page].mark = self.revision;
        self.cursor_x += mask.width + 1;
        self.row_height = self.row_height.max(mask.height);
        Ok(GlyphMask {
            page: page as u32,
            x,
            y,
            width: mask.width,
            height: mask.height,
            left: mask.left,
            top: mask.top,
        })
    }

    fn mask_in(&mut self, (fallback, glyph, phase): (u16, u16, u8), px: f32, weight: u16, family: Family, axes: FontAxes, scratch: &mut Scratch<'_>) -> Result<GlyphMask, Full> {
        let key = key(family, fallback, glyph, px, weight, axes, phase);
        if let Some(found) = self.cache.get(&key) {
            return Ok(*found);
        }
        // Colour strikes share one picture across all phases.
        let mut picture_key = key;
        picture_key.6 = 0;
        if phase != 0 && !self.pictures.is_empty() && let Some(&packed) = self.cache.get(&picture_key)
            && packed.page & PICTURE != 0 { return Ok(packed); }
        let face = if fallback == 0 {
            let index = self.face_index(family, weight, axes).map_err(|_| Full { needed: 0 })?;
            &self.faces.get(index).ok_or(Full { needed: 0 })?.1
        } else {
            self.fallback_faces_with_axes(weight, axes).get(usize::from(fallback - 1)).ok_or(Full { needed: 0 })?
        };
        // Colour fonts can also supply a monochrome outline for older readers.
        if face.has_colour() && let Some((mut packed, image)) = colour::read(face, glyph, px, scratch)?
        {
            packed.page = PICTURE + self.pictures.len() as u32;
            self.pictures.push(image);
            self.cache.insert(picture_key, packed);
            return Ok(packed);
        }
        let outline = outline(face, glyph, px, phase, scratch)?;
        if outline.width == 0 || outline.height == 0 {
            self.cache.insert(key, GlyphMask::EMPTY);
            return Ok(GlyphMask::EMPTY);
        }
        let mask = raster::rasterize(&outline, scratch)?;
        let packed = self.pack(&mask)?;
        self.cache.insert(key, packed);
        Ok(packed)
    }
}

impl<'a> MaskSource<'a> for Atlas<'_> {
    fn install_path(&mut self, page: MaskPage<'a>, _scratch: &mut Scratch<'a>) -> Result<u32, Full> {
        let slot = self.path_cursor;
        self.path_cursor += 1;
        if let Some(&index) = self.path_pages.get(slot) {
            let held = self.pages.get_mut(index).ok_or(Full { needed: 0 })?;
            if held.width != page.width || held.height != page.height || held.data != page.pixels {
                held.width = page.width;
                held.height = page.height;
                held.data.clear();
                held.data.extend_from_slice(page.pixels);
                self.revision += 1;
                held.mark = self.revision;
            }
            return Ok(index as u32);
        }
        let index = self.pages.len();
        self.revision += 1;
        self.pages.push(AtlasPage {
            width: page.width,
            height: page.height,
            data: page.pixels.to_vec(),
            mark: self.revision,
        });
        self.path_pages.push(index);
        Ok(index as u32)
    }

    fn mask(&mut self, glyph: u16, px: f32, weight: u16, family: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.mask_in((0, glyph, 0), px, weight, family, FontAxes::default(), scratch)
    }

    fn placed_mask(&mut self, placed: &Placed, px: f32, weight: u16, family: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.variable_mask(placed, px, weight, family, FontAxes::default(), scratch)
    }

    fn variable_mask(&mut self, placed: &Placed, px: f32, weight: u16, family: Family, axes: FontAxes, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.mask_in((placed.fallback, placed.glyph, 0), px, weight, family, axes, scratch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_pixel_masks_reuse_only_the_same_phase() {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let glyph = Face::new(font, 0, 400).unwrap().glyph('H');
        let at = |x| Placed { glyph, fallback: 0, x, baseline: 0. };
        let instance = (20., 400, Family::Sans, FontAxes::default());
        let mut atlas = Atlas::new(font, 0, 128);
        let mut storage = vec![0; 64 * 1024];
        let mut empty = Scratch::new(&mut []);
        assert!(!atlas.prepare().quarter_pixels());
        atlas.enable_quarter_pixels();
        let mut batch = atlas.prepare();
        for x in [0., 0.25, 0.5, -0.25, 1.99] { batch.add(&at(x), 20., 400, Family::Sans, instance.3); }
        batch.run(4, |jobs| {
            assert_eq!(jobs.len(), 4);
            for job in jobs { job.rasterize(&mut Scratch::new(&mut storage)).unwrap(); }
        });
        let mut get = |x| batch.variable_mask(&at(x), 20., 400, Family::Sans, instance.3, &mut empty).unwrap();
        let masks = [0., 0.25, 0.5, -0.25, 1.99].map(&mut get);
        assert_eq!(masks[3], masks[4]);
        drop(batch);
        let ink = |m: GlyphMask| {
            let page = &atlas.pages()[m.page as usize];
            (m.y..m.y + m.height).flat_map(|row| {
                let start = (row * page.width + m.x) as usize;
                &page.data[start..start + m.width as usize]
            }).collect::<Vec<_>>()
        };
        for pair in masks[..4].windows(2) { assert_ne!(ink(pair[0]), ink(pair[1])); }
    }

    #[test]
    fn paths_do_not_take_over_the_glyph_packing_cursor() {
        let mut atlas = Atlas::new(&[], 0, 4);
        let mut scratch = Scratch::new(&mut []);
        let path = MaskPage { width: 2, height: 1, pixels: &[11, 22] };
        let glyph = Mask { width: 1, height: 1, left: 0, top: 0, pixels: &[99] };
        assert_eq!(atlas.install_path(path, &mut scratch), Ok(0));
        assert_eq!(atlas.pack(&glyph).unwrap().page, 1);
        assert_eq!(atlas.install_path(path, &mut scratch), Ok(2));
        let packed = atlas.pack(&glyph).unwrap();
        assert_eq!((packed.page, packed.x), (1, 2));
        assert_eq!(&atlas.pages()[1].data[..3], &[99, 0, 99]);
        assert_eq!(atlas.pages()[0].data, path.pixels);
        assert_eq!(atlas.pages()[2].data, path.pixels);
        let mut frame = atlas.prepare();
        assert_eq!(frame.install_path(path, &mut scratch), Ok(0));
        assert_eq!(frame.install_path(path, &mut scratch), Ok(2));
        assert_eq!(atlas.pages().len(), 3);
    }

    #[test]
    fn reused_paths_change_marks_only_when_pixels_or_dimensions_change() {
        let mut atlas = Atlas::new(&[], 0, 4);
        let mut scratch = Scratch::new(&mut []);
        let path = MaskPage { width: 2, height: 1, pixels: &[11, 22] };
        assert_eq!(atlas.prepare().install_path(path, &mut scratch), Ok(0));
        let first = atlas.pages()[0].mark;
        assert_eq!(atlas.prepare().install_path(path, &mut scratch), Ok(0));
        assert_eq!(atlas.pages()[0].mark, first);
        let changed = MaskPage { pixels: &[11, 23], ..path };
        assert_eq!(atlas.prepare().install_path(changed, &mut scratch), Ok(0));
        let second = atlas.pages()[0].mark;
        assert_ne!(second, first);
        let resized = MaskPage { width: 1, height: 2, ..changed };
        assert_eq!(atlas.prepare().install_path(resized, &mut scratch), Ok(0));
        assert_eq!(atlas.pages().len(), 1);
        let held = &atlas.pages()[0];
        assert_ne!(held.mark, second);
        assert_eq!((held.width, held.height, held.data.as_slice()), (1, 2, resized.pixels));
    }

    #[test]
    fn prepared_masks_pack_only_when_requested_in_scene_order() {
        let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
        let face = Face::new(font, 0, 400).unwrap();
        let glyph = |ch| Placed { glyph: face.glyph(ch), fallback: 0, x: 0., baseline: 0. };
        let mut serial = Atlas::new(font, 0, 32);
        let mut atlas = Atlas::new(font, 0, 32);
        let axes = FontAxes { width: Some(85 << 16), ..FontAxes::default() };
        let mut storage = vec![0; 64 * 1024];
        let mut batch = atlas.prepare();
        for ch in "A WAZ".chars() { batch.add(&glyph(ch), 26., 600, Family::Sans, axes); }
        batch.run(4, |jobs| {
            assert_eq!(jobs.len(), 4);
            for job in jobs.iter_mut().rev() {
                job.rasterize(&mut Scratch::new(&mut storage)).unwrap();
            }
        });
        for ch in "W AA".chars() {
            let expected = serial.variable_mask(&glyph(ch), 26., 600, Family::Sans, axes, &mut Scratch::new(&mut storage)).unwrap();
            let actual = batch.variable_mask(&glyph(ch), 26., 600, Family::Sans, axes, &mut Scratch::new(&mut [])).unwrap();
            assert_eq!(actual, expected);
        }
        drop(batch);
        assert_eq!(atlas.pages(), serial.pages());
        assert_eq!(atlas.cache, serial.cache);
        let mut next = atlas.prepare();
        for ch in "W AAZZ".chars() { next.add(&glyph(ch), 26., 600, Family::Sans, axes); }
        next.run(2, |_| panic!("only Z is cold"));
    }

    #[test]
    fn a_mask_that_does_not_fit_under_the_last_row_starts_a_new_page() {
        // A page of 8 by 8 holds a mask of 7 by 6. The next mask, 3 by 4,
        // does not fit beside it, and under it two rows would fall off the page.
        let mut atlas = Atlas::new(&[], 0, 8);
        let first = Mask { width: 7, height: 6, left: 0, top: 0, pixels: &[1; 42] };
        let second = Mask { width: 3, height: 4, pixels: &[2; 12], ..first };
        atlas.pack(&first).unwrap();
        let packed = atlas.pack(&second).unwrap();
        assert_eq!((packed.page, packed.x, packed.y), (1, 0, 0));
        // The last row of the mask is on the page.
        let page = atlas.pages().last().unwrap();
        assert_eq!(page.data.get(24..27), Some(&second.pixels[9..]));
    }
}
