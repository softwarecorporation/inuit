//! Resolve palette zero, then composite coverage masks back to front.
use crate::{Face, GlyphMask, raster};
use alloc::{vec, vec::Vec};
use inuit_core::scratch::{Full, Scratch};
use inuit_image::Image;
use ttf_parser::{
    GlyphId, RgbaColor, Transform,
    colr::{ClipBox, CompositeMode, Paint, Painter},
};

#[derive(Default)]
struct Layers {
    outline: Option<GlyphId>,
    layers: Vec<(GlyphId, RgbaColor)>,
    unsupported: bool,
}

impl Painter<'_> for Layers {
    fn outline_glyph(&mut self, id: GlyphId) {
        self.outline = Some(id);
    }
    fn paint(&mut self, paint: Paint<'_>) {
        if let (Some(id), Paint::Solid(ink)) = (self.outline.take(), paint) {
            self.layers.push((id, ink));
        } else {
            self.unsupported = true;
        }
    }
    // Do not show a partial glyph for unsupported COLRv1 paint graphs.
    fn push_clip(&mut self) {
        self.unsupported = true;
    }
    fn push_clip_box(&mut self, _: ClipBox) {
        self.unsupported = true;
    }
    fn pop_clip(&mut self) {}
    fn push_layer(&mut self, _: CompositeMode) {
        self.unsupported = true;
    }
    fn pop_layer(&mut self) {}
    fn push_transform(&mut self, _: Transform) {
        self.unsupported = true;
    }
    fn pop_transform(&mut self) {}
}

pub(super) fn read(
    face: &Face<'_>,
    id: GlyphId,
    px: f32,
    scratch: &mut Scratch<'_>,
) -> Result<Option<(GlyphMask, Image)>, Full> {
    let mut paint = Layers::default();
    if face
        .face
        .paint_color_glyph(id, 0, RgbaColor::new(0, 0, 0, 255), &mut paint)
        .is_none()
        || paint.unsupported
    {
        return Ok(None);
    }
    let mut masks = Vec::new();
    let (mut left, mut top, mut right, mut bottom) = (i32::MAX, i32::MIN, i32::MIN, i32::MAX);
    for (glyph, ink) in paint.layers {
        let outline = raster::outline(face, glyph.0, px, scratch)?;
        if outline.segments.is_empty() || ink.alpha == 0 {
            continue;
        }
        let mask = raster::rasterize(&outline, scratch)?;
        left = left.min(mask.left);
        top = top.max(mask.top);
        right = right.max(mask.left + mask.width as i32);
        bottom = bottom.min(mask.top - mask.height as i32);
        masks.push((mask, ink));
    }
    if masks.is_empty() {
        return Ok(None);
    }
    let width = right.abs_diff(left);
    let height = top.abs_diff(bottom);
    let Some(count) = width.checked_mul(height).filter(|n| *n <= 16_777_216) else {
        return Ok(None);
    };
    let mut pixels = vec![0; count as usize * 4];
    for (mask, ink) in masks {
        let offset = (top - mask.top) as usize * width as usize + (mask.left - left) as usize;
        for (row, coverage) in mask.pixels.chunks_exact(mask.width as usize).enumerate() {
            let start = (offset + row * width as usize) * 4;
            let dest = &mut pixels[start..start + coverage.len() * 4];
            for (pixel, &alpha) in dest.as_chunks_mut::<4>().0.iter_mut().zip(coverage) {
                over(pixel, ink, alpha);
            }
        }
    }
    Ok(Some((
        GlyphMask {
            left,
            top,
            width,
            height,
            ..GlyphMask::EMPTY
        },
        Image {
            width,
            height,
            pixels,
        },
    )))
}

// Both the palette and the picture hold straight, not premultiplied, RGBA.
fn over(dst: &mut [u8; 4], ink: RgbaColor, coverage: u8) {
    let src = (u32::from(ink.alpha) * u32::from(coverage) + 127) / 255;
    if src == 0 {
        return;
    }
    let back = u32::from(dst[3]) * (255 - src);
    let total = src * 255 + back;
    for (d, s) in dst.iter_mut().zip([ink.red, ink.green, ink.blue]) {
        *d = ((src * 255 * u32::from(s) + back * u32::from(*d) + total / 2) / total) as u8;
    }
    dst[3] = ((total + 127) / 255) as u8;
}
