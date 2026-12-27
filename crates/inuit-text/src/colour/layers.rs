//! Resolve palette zero, then composite coverage masks back to front.
use crate::{Face, GlyphMask, raster};
use alloc::{vec, vec::Vec};
use inuit_core::scratch::{Full, Scratch, ScratchVec};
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
    group: Option<(u8, u8)>,
}

impl Layer {
    fn outline<'s, 'a>(
        &self,
        face: &Face<'_>,
        scale: f32,
        segments: &'s mut ScratchVec<'a, raster::Segment>,
        scratch: &mut Scratch<'a>,
    ) -> Result<raster::Outline<'s>, Full> {
        segments.clear();
        let bounds = raster::flatten(
            &face.face,
            self.glyph.0,
            scale,
            self.shape,
            segments,
            scratch,
        )?;
        Ok(bounds.outline(segments.as_slice()))
    }
}

// ttf-parser wraps both operands in SourceOver, then pushes the operator
// around the source. Only a single, unbounded solid backdrop is supported.
#[derive(Default)]
enum Composite {
    #[default]
    Plain,
    Backdrop,
    Solid(u8),
    Source(usize, u8),
    End,
}

#[derive(Default)]
struct Layers<'a> {
    coords: &'a [ttf_parser::NormalizedCoordinate],
    outline: Option<(GlyphId, Transform)>,
    glyph_clip: Option<(GlyphId, Transform)>,
    transforms: Vec<Transform>,
    clip: Option<ClipBox>,
    parent_clip: Option<ClipBox>,
    extended_clip: bool,
    layers: Vec<Layer>,
    composite: Composite,
    groups: u8,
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
        // Bound the retained masks for composites before rasterizing any
        // outlines. Leave the existing plain-layer path unrestricted.
        if self.unsupported || (self.groups != 0 && self.layers.len() >= 256) {
            self.unsupported = true;
            return;
        }
        let outline = self.outline.take().or(self.glyph_clip);
        let group = match self.composite {
            Composite::Plain => None,
            Composite::Source(_, alpha) => Some((self.groups, alpha)),
            Composite::Backdrop if outline.is_none() => {
                if let Paint::Solid(color) = paint {
                    self.composite = Composite::Solid(color.alpha);
                } else {
                    self.unsupported = true;
                }
                return;
            }
            _ => {
                self.unsupported = true;
                return;
            }
        };
        if let (Some((glyph, shape)), Some(ink)) = (outline, Brush::new(paint, self.coords)) {
            self.layers.push(Layer {
                glyph,
                shape,
                ink,
                paint: self.transform(),
                clip: self.clip,
                group,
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
            !matches!(self.composite, Composite::Plain) || self.glyph_clip.is_some();
        let t = self.transform();
        if self.clip.is_none() && t.is_default() {
            self.clip = Some(bounds);
            return;
        }
        // PaintColrGlyph pushes the referenced box in the caller's transform.
        // Freeze it here: transforms inside the reference only move its paint.
        self.extended_clip = true;
        if self.parent_clip.is_some()
            || t.b != 0.
            || t.c != 0.
            || bounds.x_min > bounds.x_max
            || bounds.y_min > bounds.y_max
        {
            self.unsupported = true;
            return;
        }
        let (x0, x1) = (t.a * bounds.x_min + t.e, t.a * bounds.x_max + t.e);
        let (y0, y1) = (t.d * bounds.y_min + t.f, t.d * bounds.y_max + t.f);
        if t.a == 0. || t.d == 0. || ![x0, x1, y0, y1].into_iter().all(f32::is_finite) {
            self.unsupported = true;
            return;
        }
        let mut clip = ClipBox {
            x_min: x0.min(x1),
            x_max: x0.max(x1),
            y_min: y0.min(y1),
            y_max: y0.max(y1),
        };
        if let Some(parent) = self.clip {
            self.parent_clip = Some(parent);
            clip.x_min = clip.x_min.max(parent.x_min);
            clip.y_min = clip.y_min.max(parent.y_min);
            clip.x_max = clip.x_max.min(parent.x_max);
            clip.y_max = clip.y_max.min(parent.y_max);
        }
        // The sample test includes both edges. Touching boxes have no area,
        // even when their shared edge runs through pixel centres.
        if clip.x_min >= clip.x_max || clip.y_min >= clip.y_max {
            clip.x_min = f32::INFINITY;
        }
        self.clip = Some(clip);
    }
    fn pop_clip(&mut self) {
        if self.glyph_clip.take().is_none() {
            self.clip = self.parent_clip.take();
        }
    }
    fn push_layer(&mut self, mode: CompositeMode) {
        match (&self.composite, mode) {
            (Composite::Plain, CompositeMode::SourceOver)
                if self.glyph_clip.is_none() && self.groups < 8 =>
            {
                self.groups += 1;
                self.composite = Composite::Backdrop;
            }
            (Composite::Solid(alpha), CompositeMode::SourceIn) => {
                self.composite = Composite::Source(self.layers.len(), *alpha);
            }
            _ => self.unsupported = true,
        }
    }
    fn pop_layer(&mut self) {
        match self.composite {
            Composite::Source(first, _) if first < self.layers.len() => {
                self.composite = Composite::End
            }
            Composite::End => self.composite = Composite::Plain,
            _ => self.unsupported = true,
        }
    }
    fn push_transform(&mut self, transform: Transform) {
        self.unsupported |= matches!(self.composite, Composite::Backdrop);
        self.transforms
            .push(Transform::combine(self.transform(), transform));
    }
    fn pop_transform(&mut self) {
        self.transforms.pop();
    }
}

// Keep the extra pass off the common path. Probe large composites without
// consuming the caller's arena: unsupported graphs must still reach SVG or
// bitmap fallback even when there is no scratch. The local probe admits at
// most 512 segments per outline, including the closing segment.
#[inline(never)]
fn large_capacity(face: &Face<'_>, layers: &[Layer], scale: f32) -> Option<usize> {
    let mut bytes = [0; 512 * size_of::<raster::Segment>() + align_of::<raster::Segment>() - 1];
    let mut probe = Scratch::new(&mut bytes);
    let mut segments = ScratchVec::with_capacity(&mut probe, 512).ok()?;
    let mut capacity = 0;
    let mut remaining = 1_048_576u32;
    let (mut left, mut top, mut right, mut bottom) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for layer in layers {
        let outline = layer.outline(face, scale, &mut segments, &mut probe).ok()?;
        if outline.width == 0 || outline.height == 0 {
            continue;
        }
        remaining = remaining.checked_sub(outline.width.checked_mul(outline.height)?)?;
        left = left.min(outline.left);
        top = top.min(outline.top);
        right = right.max(outline.left + outline.width as i32);
        bottom = bottom.max(outline.top + outline.height as i32);
        if right.abs_diff(left) > 1024 || bottom.abs_diff(top) > 1024 {
            return None;
        }
        capacity = capacity.max(outline.segments.len());
    }
    Some(capacity)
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
        || !matches!(paint.composite, Composite::Plain)
    {
        return Ok(None);
    }
    if paint.layers.is_empty() {
        return Ok(None);
    }
    // Only newly supported graphs need this restriction. The callbacks lose
    // variable clip information, and scratch size is not part of the cache key.
    // Keep an existing fallback at every budget rather than switching on Full.
    if paint.extended_clip
        && (face.face.is_variable()
            || face.face.glyph_svg_image(id).is_some()
            || face.face.tables().sbix.is_some()
            || face.face.tables().cbdt.is_some()
            || face.face.glyph_bounding_box(id).is_some())
    {
        return Ok(None);
    }
    let scale = face.scale(px);
    if paint.groups != 0 && paint.layers.len() > 128 {
        if !(px > 0. && px <= 256.) {
            return Ok(None);
        }
        let Some(max) = large_capacity(face, &paint.layers, scale) else {
            return Ok(None);
        };
        // Large composites previously went straight to SVG. Only the owned
        // picture survives this attempt, so lend the masks temporary space.
        return render(face, paint, scale, max, &mut scratch.temporary())
            .or_else(|full| super::svg(face, id, px).map(Some).ok_or(full));
    }
    render(face, paint, scale, 32, scratch)
}

fn render(
    face: &Face<'_>,
    paint: Layers<'_>,
    scale: f32,
    capacity: usize,
    scratch: &mut Scratch<'_>,
) -> Result<Option<(GlyphMask, Image)>, Full> {
    // Masks retain coverage only. Reuse the flattened outline storage.
    let mut segments = ScratchVec::with_capacity(scratch, capacity)?;
    let mut masks = Vec::new();
    let (mut left, mut top, mut right, mut bottom) = (i32::MAX, i32::MIN, i32::MIN, i32::MAX);
    for layer in paint.layers {
        let outline = layer.outline(face, scale, &mut segments, scratch)?;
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
    let stride = width as usize * 4;
    let row_buffer = scratch.filled(if paint.groups != 0 { stride } else { 0 }, 0u8)?;
    let mut pixels = vec![0; count as usize * 4];
    let draw = |mask: &raster::Mask<'_>, layer: &Layer, row: usize, dest: &mut [u8]| {
        let t = layer.paint;
        let det = t.a * t.d - t.b * t.c;
        if det == 0. || !det.is_finite() {
            return;
        }
        let w = mask.width as usize;
        let coverage = &mask.pixels[row * w..(row + 1) * w];
        let start = (mask.left - left) as usize * 4;
        let dest = &mut dest[start..start + w * 4];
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
    };
    for group in masks.chunk_by(|a, b| a.1.group == b.1.group) {
        let Some((_, opacity)) = group[0].1.group else {
            for (mask, layer) in group {
                let start = (top - mask.top) as usize * stride;
                for row in 0..mask.height as usize {
                    draw(mask, layer, row, &mut pixels[start + row * stride..]);
                }
            }
            continue;
        };
        // Apply backdrop alpha once to the combined source, not per shape.
        // A single isolated scanline suffices even when the outlines overlap.
        for (y, dest) in pixels.chunks_exact_mut(stride).enumerate() {
            row_buffer.fill(0);
            for (mask, layer) in group {
                let row = y.wrapping_sub((top - mask.top) as usize);
                if row < mask.height as usize {
                    draw(mask, layer, row, row_buffer);
                }
            }
            for (pixel, &[r, g, b, a]) in dest
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(row_buffer.as_chunks::<4>().0)
            {
                over(pixel, RgbaColor::new(r, g, b, a), opacity);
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
