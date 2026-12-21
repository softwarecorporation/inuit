//! An atlas that keeps glyph masks for a host with `alloc`.

use crate::raster::{self, Mask};
use crate::{Face, FontError, GlyphMask, MaskSource};
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use inuit_core::scratch::{Full, Scratch};

/// One page of an atlas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasPage {
    pub width: u32,
    pub height: u32,
    /// One byte of coverage for each pixel, a row at a time.
    pub data: Vec<u8>,
    /// Changed every time a glyph is written into the page, so that a
    /// backend can tell whether the page changed since the last frame.
    pub mark: u64,
}

/// Glyph masks packed into square pages.
///
/// Each mask is kept once for a glyph, a size and a weight. Masks go into
/// pages from left to right in rows, in the order they are first drawn.
pub struct Atlas<'f> {
    pages: Vec<AtlasPage>,
    size: u32,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
    cache: BTreeMap<(u16, u16, u16), GlyphMask>,
    data: &'f [u8],
    index: u32,
    faces: Vec<(u16, Face<'f>)>,
}

impl<'f> Atlas<'f> {
    /// An atlas that draws from face number `index` of a font file, with pages
    /// `size` pixels wide and high.
    pub fn new(data: &'f [u8], index: u32, size: u32) -> Self {
        Self {
            pages: Vec::new(),
            size,
            cursor_x: 0,
            cursor_y: 0,
            row_height: 0,
            cache: BTreeMap::new(),
            data,
            index,
            faces: Vec::new(),
        }
    }

    /// The pages drawn so far.
    pub fn pages(&self) -> &[AtlasPage] {
        &self.pages
    }

    /// The face for a weight, read from the font the first time it is asked for.
    fn face(&mut self, weight: u16) -> Result<&Face<'f>, FontError> {
        if let Some(position) = self.faces.iter().position(|(held, _)| *held == weight) {
            return Ok(&self.faces[position].1);
        }
        let face = Face::new(self.data, self.index, weight)?;
        self.faces.push((weight, face));
        let last = self.faces.len() - 1;
        Ok(&self.faces[last].1)
    }

    /// Finds room for a mask in the pages and copies it there.
    fn pack(&mut self, mask: &Mask<'_>) -> Result<GlyphMask, Full> {
        if mask.width > self.size || mask.height > self.size {
            return Err(Full { needed: mask.width as usize * mask.height as usize });
        }
        let needs_page = self.pages.is_empty() || self.cursor_y + mask.height > self.size;
        if needs_page {
            self.pages.push(AtlasPage {
                width: self.size,
                height: self.size,
                data: vec![0; (self.size * self.size) as usize],
                mark: 1,
            });
            self.cursor_x = 0;
            self.cursor_y = 0;
            self.row_height = 0;
        }
        if self.cursor_x + mask.width > self.size {
            self.cursor_x = 0;
            self.cursor_y += self.row_height;
            self.row_height = 0;
        }
        let page = self.pages.len() - 1;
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
        self.pages[page].mark += 1;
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
}

impl<'a> MaskSource<'a> for Atlas<'_> {
    fn mask(&mut self, glyph: u16, px: f32, weight: u16, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        // A size is kept to a sixteenth of a pixel, which is finer than any
        // mask differs by.
        let key = (glyph, (px * 16.0 + 0.5) as u16, weight);
        if let Some(found) = self.cache.get(&key) {
            return Ok(*found);
        }
        let face = self.face(weight).map_err(|_| Full { needed: 0 })?;
        let outline = raster::outline(face, glyph, px, scratch)?;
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
