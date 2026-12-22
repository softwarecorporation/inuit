//! Resolve palette zero, then composite coverage masks back to front.
use crate::{Face, GlyphMask, raster};
use alloc::{vec, vec::Vec};
use inuit_core::scratch::{Full, Scratch};
use inuit_image::Image;
use ttf_parser::{
    GlyphId, RgbaColor, Transform,
    colr::{ClipBox, CompositeMode, Paint, Painter},
};

#[path = "brush.rs"]
mod brush;
use brush::Brush;

struct Layer {
    glyph: GlyphId,
    shape: Transform,
    ink: Brush,
    paint: Transform,
    clip: Option<ClipBox>,
}

#[derive(Default)]
struct Layers<'a> {
    coords: &'a [ttf_parser::NormalizedCoordinate],
    outline: Option<(GlyphId, Transform)>,
    glyph_clip: Option<(GlyphId, Transform)>,
    transforms: Vec<Transform>,
    clip: Option<ClipBox>,
    layers: Vec<Layer>,
    unsupported: bool,
}

impl Layers<'_> {
    fn transform(&self) -> Transform {
        self.transforms.last().copied().unwrap_or_default()
    }
}

impl Painter<'_> for Layers<'_> {
    fn outline_glyph(&mut self, id: GlyphId) {
        if self.outline.replace((id, self.transform())).is_some() {
            self.unsupported = true;
        }
    }
    fn paint(&mut self, paint: Paint<'_>) {
        let outline = self.outline.take().or(self.glyph_clip);
        if let (Some((glyph, shape)), Some(ink)) = (outline, Brush::new(paint, self.coords)) {
            self.layers.push(Layer {
                glyph,
                shape,
                ink,
                paint: self.transform(),
                clip: self.clip,
            });
        } else {
            self.unsupported = true;
        }
    }
    // PaintGlyph clips the next paint to the preceding outline. Its transform
    // can differ from the gradient's. COLR v0 emits the same pair without clips.
    fn push_clip(&mut self) {
        self.unsupported |= self.glyph_clip.is_some() || self.outline.is_none();
        self.glyph_clip = self.outline.take();
    }
    fn push_clip_box(&mut self, bounds: ClipBox) {
        self.unsupported |=
            self.clip.is_some() || self.glyph_clip.is_some() || !self.transform().is_default();
        self.clip = Some(bounds);
    }
    fn pop_clip(&mut self) {
        if self.glyph_clip.take().is_none() {
            self.clip = None;
        }
    }
    fn push_layer(&mut self, _: CompositeMode) {
        self.unsupported = true;
    }
    fn pop_layer(&mut self) {}
    fn push_transform(&mut self, transform: Transform) {
        self.transforms
            .push(Transform::combine(self.transform(), transform));
    }
    fn pop_transform(&mut self) {
        self.transforms.pop();
    }
}

pub(super) fn read(
    face: &Face<'_>,
    id: GlyphId,
    px: f32,
    scratch: &mut Scratch<'_>,
) -> Result<Option<(GlyphMask, Image)>, Full> {
    let mut paint = Layers {
        coords: face.face.variation_coordinates(),
        ..Layers::default()
    };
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
    for layer in paint.layers {
        let outline = raster::transformed_outline(face, layer.glyph.0, px, layer.shape, scratch)?;
        if outline.width == 0 || outline.height == 0 {
            continue;
        }
        let mask = raster::rasterize(&outline, scratch)?;
        left = left.min(mask.left);
        top = top.max(mask.top);
        right = right.max(mask.left + mask.width as i32);
        bottom = bottom.min(mask.top - mask.height as i32);
        masks.push((mask, layer));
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
    let scale = face.scale(px);
    for (mask, layer) in masks {
        let t = layer.paint;
        let det = t.a * t.d - t.b * t.c;
        if det == 0. || !det.is_finite() {
            continue;
        }
        let offset = (top - mask.top) as usize * width as usize + (mask.left - left) as usize;
        for (row, coverage) in mask.pixels.chunks_exact(mask.width as usize).enumerate() {
            let start = (offset + row * width as usize) * 4;
            let dest = &mut pixels[start..start + coverage.len() * 4];
            let y = (mask.top as f32 - row as f32 - 0.5) / scale;
            for (col, (pixel, &alpha)) in dest
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(coverage)
                .enumerate()
            {
                let x = (mask.left as f32 + col as f32 + 0.5) / scale;
                if alpha == 0
                    || layer
                        .clip
                        .is_some_and(|c| x < c.x_min || x > c.x_max || y < c.y_min || y > c.y_max)
                {
                    continue;
                }
                let (u, v) = (x - t.e, y - t.f);
                let ink = layer
                    .ink
                    .sample((t.d * u - t.c * v) / det, (t.a * v - t.b * u) / det);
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
