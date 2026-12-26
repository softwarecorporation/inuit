//! Glyph masks from font outlines.
//!
//! An outline is flattened to straight segments in device pixels, with y
//! growing downwards and the origin at the glyph's pen on the baseline. The
//! rasterizer then scans four rows inside every pixel row. Each scan collects
//! where it enters and leaves the outline, so coverage along a scan is exact
//! and coverage across scans is the average of four samples.

use crate::Face;
use inuit_core::math::{ceil, clamp, floor};
use inuit_core::scratch::{Full, Scratch, ScratchVec};

/// A straight piece of a glyph's outline, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// A glyph's outline, flattened and placed in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline<'a> {
    pub segments: &'a [Segment],
    /// The left edge of the glyph's bounding box, in device pixels from the pen.
    pub left: i32,
    /// The top edge of the bounding box, in device pixels above the baseline
    /// when negative.
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// A glyph's coverage: one byte for each device pixel, a row at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mask<'a> {
    pub width: u32,
    pub height: u32,
    /// The mask's left edge, in device pixels from the pen.
    pub left: i32,
    /// The mask's top edge, in device pixels above the baseline when positive.
    pub top: i32,
    pub pixels: &'a [u8],
}

/// The scans under each pixel row.
const SCANS: u32 = 4;

/// The pieces a curve is cut into.
const STEPS: u32 = 8;

/// Flattens a glyph's outline into device pixels.
///
/// A glyph with no outline, such as a space, comes back with no segments and
/// no size.
pub fn outline<'a>(face: &Face<'_>, glyph: u16, px: f32, scratch: &mut Scratch<'a>) -> Result<Outline<'a>, Full> {
    transformed_outline(face, glyph, px, ttf_parser::Transform::default(), scratch)
}

pub(crate) fn transformed_outline<'a>(face: &Face<'_>, glyph: u16, px: f32, transform: ttf_parser::Transform, scratch: &mut Scratch<'a>) -> Result<Outline<'a>, Full> {
    let mut segments = ScratchVec::with_capacity(scratch, 32)?;
    let bounds = flatten(&face.face, glyph, face.scale(px), transform, &mut segments, scratch)?;
    Ok(bounds.outline(segments.into_slice()))
}

/// The pen is already placed. A mask needs only the outline reader, not a
/// new shaping instance and pair cache for each distinct glyph.
#[doc(hidden)]
pub fn instance_outline<'a>(face: &Face<'_>, glyph: u16, px: f32, weight: u16, axes: crate::FontAxes, scratch: &mut Scratch<'a>) -> Result<Outline<'a>, Full> {
    let mut segments = ScratchVec::with_capacity(scratch, 32)?;
    let bounds = instance_segments(face, glyph, px, weight, axes, &mut segments, scratch)?;
    Ok(bounds.outline(segments.into_slice()))
}

pub(super) struct Bounds { left: i32, top: i32, width: u32, height: u32 }

impl Bounds {
    pub(super) fn outline(self, segments: &[Segment]) -> Outline<'_> {
        let Self { left, top, width, height } = self;
        Outline { segments, left, top, width, height }
    }
}

pub(super) fn instance_segments<'a>(face: &Face<'_>, glyph: u16, px: f32, weight: u16, axes: crate::FontAxes, segments: &mut ScratchVec<'a, Segment>, scratch: &mut Scratch<'a>) -> Result<Bounds, Full> {
    segments.clear();
    if !face.is_variable() || (weight == face.weight && axes == face.axes) {
        return flatten(&face.face, glyph, face.scale(px), ttf_parser::Transform::default(), segments, scratch);
    }
    let mut reader = face.face.clone();
    let _ = reader.set_variation(crate::WEIGHT, f32::from(weight));
    if axes != face.axes { Face::set_axes(&mut reader, face.axes, axes); }
    flatten(&reader, glyph, face.scale(px), ttf_parser::Transform::default(), segments, scratch)
}

pub(super) fn flatten<'a>(face: &ttf_parser::Face<'_>, glyph: u16, scale: f32, transform: ttf_parser::Transform, segments: &mut ScratchVec<'a, Segment>, scratch: &mut Scratch<'a>) -> Result<Bounds, Full> {
    let mut builder = Builder {
        segments,
        scratch,
        scale,
        transform: (!transform.is_default()).then_some(transform),
        start: (0.0, 0.0),
        at: (0.0, 0.0),
        min_x: f32::INFINITY,
        min_y: f32::INFINITY,
        max_x: f32::NEG_INFINITY,
        max_y: f32::NEG_INFINITY,
        error: None,
    };
    let bounds = face.outline_glyph(ttf_parser::GlyphId(glyph), &mut builder);
    // CFF2 ends the last contour implicitly, without a close callback.
    if bounds.is_some() && builder.at != builder.start {
        ttf_parser::OutlineBuilder::close(&mut builder);
    }
    if let Some(error) = builder.error {
        return Err(error);
    }
    let (min_x, min_y, max_x, max_y) = (builder.min_x, builder.min_y, builder.max_x, builder.max_y);
    // Leave room for the difference of any two transformed bearings in i32.
    if segments.is_empty() || ![min_x, min_y, max_x, max_y].iter().all(|v| v.abs() < i32::MAX as f32 / 2.) {
        return Ok(Bounds { left: 0, top: 0, width: 0, height: 0 });
    }
    let left = floor(min_x) as i32;
    let top = floor(min_y) as i32;
    Ok(Bounds {
        left,
        top,
        width: (ceil(max_x) as i32 - left).max(1) as u32,
        height: (ceil(max_y) as i32 - top).max(1) as u32,
    })
}

// Cull once for all subpixel scans. If the row fills up, scan from the
// first candidate without revisiting the rejected prefix.
fn row_segments<'a>(segments: &'a [Segment], top: f32, active: &'a mut [Segment]) -> &'a [Segment] {
    if segments.len() <= active.len() {
        return segments;
    }
    let first = top + 0.5 / SCANS as f32;
    let last = top + (SCANS as f32 - 0.5) / SCANS as f32;
    let mut count = 0;
    let mut start = 0;
    for (index, edge) in segments.iter().enumerate() {
        if (edge.y0 <= last && edge.y1 > first) || (edge.y1 <= last && edge.y0 > first) {
            if count == 0 { start = index; }
            let Some(slot) = active.get_mut(count) else { return &segments[start..] };
            *slot = *edge;
            count += 1;
        }
    }
    &active[..count]
}

/// Fills a mask with the coverage of an outline.
pub fn rasterize<'a>(outline: &Outline<'_>, scratch: &mut Scratch<'a>) -> Result<Mask<'a>, Full> {
    if outline.width == 0 || outline.height == 0 {
        return Ok(Mask { width: 0, height: 0, left: outline.left, top: outline.top, pixels: &[] });
    }
    let count = (outline.width as usize).checked_mul(outline.height as usize).ok_or(Full { needed: usize::MAX })?;
    let pixels = scratch.filled(count, 0u8)?;
    let mut row_buffer = [0.0f32; 64];
    let coverage = match row_buffer.get_mut(..outline.width as usize) {
        Some(row) => row,
        None => scratch.filled(outline.width as usize, 0.0f32)?,
    };
    // A scan usually intersects only a few of the outline's segments.
    // Spill once, retaining the larger buffers for the rest of the glyph.
    let mut local_x = [0.0f32; 16];
    let mut local_dir = [0i8; 16];
    let mut crossings = &mut local_x[..];
    let mut directions = &mut local_dir[..];
    let mut active = [Segment { x0: 0., y0: 0., x1: 0., y1: 0. }; 16];
    for row in 0..outline.height {
        coverage.fill(0.0);
        let top = outline.top as f32 + row as f32;
        let segments = row_segments(outline.segments, top, &mut active);
        for scan in 0..SCANS {
            let y = top + (scan as f32 + 0.5) / SCANS as f32;
            let mut found = 0usize;
            for segment in segments {
                let downward = segment.y0 <= y && y < segment.y1;
                let upward = segment.y1 <= y && y < segment.y0;
                if !downward && !upward {
                    continue;
                }
                if found == crossings.len() {
                    let xs = scratch.filled(outline.segments.len(), 0.0f32)?;
                    let dirs = scratch.filled(outline.segments.len(), 0i8)?;
                    xs[..found].copy_from_slice(crossings);
                    dirs[..found].copy_from_slice(directions);
                    crossings = xs;
                    directions = dirs;
                }
                let run = (y - segment.y0) / (segment.y1 - segment.y0);
                let x = segment.x0 + run * (segment.x1 - segment.x0);
                let mut at = found;
                while at > 0 && x < crossings[at - 1] {
                    crossings[at] = crossings[at - 1];
                    directions[at] = directions[at - 1];
                    at -= 1;
                }
                crossings[at] = x;
                directions[at] = if downward { 1 } else { -1 };
                found += 1;
            }
            // The winding can reach the number of segments in the slice.
            let mut winding = 0isize;
            let mut enter = 0.0f32;
            for index in 0..found {
                if winding == 0 {
                    enter = crossings[index];
                }
                winding += isize::from(directions[index]);
                if winding == 0 {
                    let from = enter - outline.left as f32;
                    let to = crossings[index] - outline.left as f32;
                    // Unsigned truncation clips the left edge to zero. At an
                    // integral right edge the last pixel has zero overlap.
                    let first = from as u32;
                    let last = (to as u32).min(outline.width - 1);
                    for x in first..=last {
                        let left = (x as f32).max(from);
                        let right = (x as f32 + 1.0).min(to);
                        if right > left {
                            coverage[x as usize] += (right - left) / SCANS as f32;
                        }
                    }
                }
            }
        }
        for x in 0..outline.width as usize {
            pixels[row as usize * outline.width as usize + x] = round_byte(coverage[x]);
        }
    }
    Ok(Mask {
        width: outline.width,
        height: outline.height,
        left: outline.left,
        top: outline.top.saturating_neg(),
        pixels,
    })
}

fn round_byte(value: f32) -> u8 {
    (clamp(value, 0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Collects the outline of a glyph as segments.
struct Builder<'x, 'a> {
    segments: &'x mut ScratchVec<'a, Segment>,
    scratch: &'x mut Scratch<'a>,
    scale: f32,
    transform: Option<ttf_parser::Transform>,
    start: (f32, f32),
    at: (f32, f32),
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    /// The first time the arena had no room for a segment, and how much room
    /// the list of segments needed then.
    error: Option<Full>,
}

impl Builder<'_, '_> {
    /// Changes a font unit to a device pixel. Y turns over, because the font
    /// counts up from the baseline and a screen counts down.
    fn place(&mut self, x: f32, y: f32) -> (f32, f32) {
        let (x, y) = match self.transform {
            Some(t) => (t.a * x + t.c * y + t.e, t.b * x + t.d * y + t.f),
            None => (x, y),
        };
        let x = x * self.scale;
        let y = -y * self.scale;
        self.track(x, y);
        (x, y)
    }

    fn track(&mut self, x: f32, y: f32) {
        self.min_x = self.min_x.min(x);
        self.max_x = self.max_x.max(x);
        self.min_y = self.min_y.min(y);
        self.max_y = self.max_y.max(y);
    }

    /// Appends a line from the last point to `to`. Nothing is appended once
    /// the arena has run out of room.
    fn line(&mut self, to: (f32, f32)) {
        if self.error.is_some() {
            return;
        }
        let segment = Segment { x0: self.at.0, y0: self.at.1, x1: to.0, y1: to.1 };
        if let Err(error) = self.segments.push(self.scratch, segment) {
            self.error = Some(error);
        }
    }

    /// Walks a curve in straight steps.
    fn curve(&mut self, points: [(f32, f32); 4], cubic: bool) {
        let (p0, p1, p2, p3) = (points[0], points[1], points[2], points[3]);
        for step in 1..=STEPS {
            if self.error.is_some() {
                return;
            }
            let t = step as f32 / STEPS as f32;
            let u = 1.0 - t;
            let point = if cubic {
                let a = u * u * u;
                let b = 3.0 * u * u * t;
                let c = 3.0 * u * t * t;
                let d = t * t * t;
                (
                    a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
                    a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
                )
            } else {
                (u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p3.0, u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p3.1)
            };
            // The points of the curve are already in device pixels, as their
            // ends are, so they are only kept for the bounding box.
            let to = (point.0, point.1);
            self.track(to.0, to.1);
            self.line(to);
            self.at = to;
        }
    }
}

impl ttf_parser::OutlineBuilder for Builder<'_, '_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let point = self.place(x, y);
        self.start = point;
        self.at = point;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.place(x, y);
        self.line(to);
        self.at = to;
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let control = self.place(x1, y1);
        let end = self.place(x, y);
        self.curve([self.at, control, control, end], false);
        self.at = end;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let first = self.place(x1, y1);
        let second = self.place(x2, y2);
        let end = self.place(x, y);
        self.curve([self.at, first, second, end], true);
        self.at = end;
    }

    fn close(&mut self) {
        self.line(self.start);
        self.at = self.start;
    }
}
