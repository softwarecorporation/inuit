//! Draws a scene with the processor alone.
//!
//! The painter takes the same [`DrawRecord`]s the graphics processor draws and
//! fills a picture in memory the caller owns. It is the twin of the shader in
//! [`inuit-gpu`]: [`distance`] and [`coverage`] here are written to agree with
//! the same two functions there, function by function. A test in `inuit-gpu`
//! compares the two pictures.
//!
//! Nothing here calls a global allocator or needs a graphics processor. A
//! guest with no operating system calls [`paint`] with its own pixel buffer.
//!
//! [`inuit-gpu`]: https://github.com/softwarecorporation/inuit

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]

use inuit_core::color::alpha;
use inuit_core::math::{ceil, floor, sqrt};
use inuit_scene::{op, DrawRecord};
use inuit_text::{MaskPage, RgbaPage};

/// The picture the painter draws into.
///
/// A pixel is four bytes in the order blue, green, red and an unused byte. On
/// a little-endian machine that is the 32-bit word `0x00RRGGBB`, which is what
/// a virtio-gpu scanout and a Metal texture of `B8G8R8X8` expect. Each row
/// starts `stride` bytes after the one before, whatever the width is.
pub struct Target<'a> {
    pub pixels: &'a mut [u8],
    /// The bytes from the start of one row to the start of the next.
    pub stride: usize,
    pub width: u32,
    pub height: u32,
}

/// How far the point at `px` and `py` is from the edge of a rounded rectangle.
///
/// The distance is negative inside the rectangle and positive outside it. The
/// four radii are for the top left, top right, bottom right and bottom left
/// corner.
pub fn distance(px: f32, py: f32, rect: [f32; 4], radii: [f32; 4]) -> f32 {
    let [x, y, w, h] = rect;
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let middle_x = x + half_w;
    let middle_y = y + half_h;
    let radius = if px < middle_x {
        if py < middle_y { radii[0] } else { radii[3] }
    } else if py < middle_y {
        radii[1]
    } else {
        radii[2]
    };
    let radius = radius.min(half_w).min(half_h).max(0.0);
    let across = (px - middle_x).abs() - (half_w - radius);
    let down = (py - middle_y).abs() - (half_h - radius);
    sqrt(across.max(0.0) * across.max(0.0) + down.max(0.0) * down.max(0.0))
        + across.max(down).min(0.0)
        - radius
}

/// How much of a pixel a surface covers, from 0 to 255, at the distance `d`
/// from its edge. A pixel whose centre is on the edge is half covered.
pub fn coverage(d: f32) -> u32 {
    let value = (0.5 - d) * 255.0 + 0.5;
    if value <= 0.0 {
        0
    } else if value >= 255.0 {
        255
    } else {
        value as u32
    }
}

/// Where a record finds the page it copies.
pub trait PageSource {
    /// The page of glyph masks number `page`, when there is one.
    fn mask(&self, page: u32) -> Option<MaskPage<'_>>;
    /// The page of a picture number `page`, when there is one.
    fn picture(&self, page: u32) -> Option<RgbaPage<'_>>;
}

/// The pages of one frame: its masks and its pictures.
impl PageSource for (&[MaskPage<'_>], &[RgbaPage<'_>]) {
    fn mask(&self, page: u32) -> Option<MaskPage<'_>> {
        self.0.get(page as usize).copied()
    }
    fn picture(&self, page: u32) -> Option<RgbaPage<'_>> {
        self.1.get(page as usize).copied()
    }
}

/// Draws every record in order into the target, taking each page from `pages`.
///
/// A record of a kind the painter does not know is skipped.
pub fn paint_from(records: &[DrawRecord], pages: &impl PageSource, target: &mut Target<'_>) {
    paint_region(records, pages, target, (0, 0, i32::MAX, i32::MAX));
}

type Region = (i32, i32, i32, i32);

/// Reconstruct a frame over zero. `previous` must describe the current
/// pixels with stable mask page numbers. Picture contents can change even
/// when their records don't, so always include those in the damage.
/// Returns the number of pixels in the region replayed.
pub fn repaint(previous: Option<&[DrawRecord]>, records: &[DrawRecord], pages: &impl PageSource, target: &mut Target<'_>) -> u64 {
    let screen = (0, 0, target.width as i32, target.height as i32);
    let mut region = screen;
    if let Some(old) = previous {
        region = (screen.2, screen.3, 0, 0);
        for i in 0..old.len().max(records.len()) {
            let (before, after) = (old.get(i), records.get(i));
            if before == after && after.is_some_and(|r| r.op != op::IMAGE) { continue; }
            for r in [before, after].into_iter().flatten() {
                let (l, t, r, b) = bounds(r, target, screen);
                if l < r && t < b {
                    region = (region.0.min(l), region.1.min(t), region.2.max(r), region.3.max(b));
                }
            }
        }
    }
    let (l, t, r, b) = region;
    if l >= r || t >= b { return 0; }
    for y in t..b {
        let row = y as usize * target.stride;
        if let Some(span) = target.pixels.get_mut(row + l as usize * 4..row + r as usize * 4) {
            span.fill(0);
        }
    }
    paint_region(records, pages, target, region);
    (r - l) as u64 * (b - t) as u64
}

fn paint_region(records: &[DrawRecord], pages: &impl PageSource, target: &mut Target<'_>, clip: Region) {
    for record in records {
        match record.op {
            op::RECT => paint_rect(record, clip, target),
            op::BLIT => paint_blit(record, pages, clip, target),
            op::IMAGE => paint_image(record, pages, clip, target),
            _ => {}
        }
    }
}

/// Draws every record in order into the target.
///
/// A record of a kind the painter does not know is skipped.
pub fn paint(records: &[DrawRecord], pages: &[MaskPage<'_>], images: &[RgbaPage<'_>], target: &mut Target<'_>) {
    paint_from(records, &(pages, images), target)
}

/// The rows and columns of the target a record can touch, with the clip.
fn bounds(record: &DrawRecord, target: &Target<'_>, region: Region) -> Region {
    let (rect, clip) = (record.rect, record.clip);
    let margin = if record.op == op::RECT { 0.5 } else { 0.0 };
    let left = (rect[0] - margin).max(clip[0]).max(0.0);
    let top = (rect[1] - margin).max(clip[1]).max(0.0);
    let right = (rect[0] + rect[2] + margin).min(clip[0] + clip[2]).min(target.width as f32);
    let bottom = (rect[1] + rect[3] + margin).min(clip[1] + clip[3]).min(target.height as f32);
    (region.0.max(floor(left) as i32), region.1.max(floor(top) as i32),
     region.2.min(ceil(right) as i32), region.3.min(ceil(bottom) as i32))
}

/// True when a pixel's centre is inside a clip.
fn inside(clip: [f32; 4], cx: f32, cy: f32) -> bool {
    cx >= clip[0] && cx < clip[0] + clip[2] && cy >= clip[1] && cy < clip[1] + clip[3]
}

fn paint_rect(record: &DrawRecord, region: Region, target: &mut Target<'_>) {
    let (x0, y0, x1, y1) = bounds(record, target, region);
    let border = record.border;
    let [x, _, width, _] = record.rect;
    let inset = record.detail.into_iter().fold(border.max(0.0), f32::max);
    let left = x0.max(ceil(x + inset) as i32).max(ceil(record.clip[0]) as i32);
    let right = x1.min(floor(x + width - inset) as i32).min(floor(record.clip[0] + record.clip[2]) as i32);
    let opaque = alpha(record.color) == 255 && right.saturating_sub(left) >= 8;
    let pixel = record.color.rotate_right(8).to_le_bytes();
    for py in y0..y1 {
        // Within each half of a row distance decreases towards the centre.
        // Check both ends with the same arithmetic as the edge pixels, even
        // for fractional borders and different radii on the two halves.
        let solid = |px: i32| {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            inside(record.clip, cx, cy) && distance(cx, cy, record.rect, record.detail) + border.max(0.0) <= -0.5
        };
        let mut middle = x1..x1;
        if opaque && solid(left) && solid(right - 1) {
            let row = py as usize * target.stride;
            if let Some(span) = target.pixels.get_mut(row + left as usize * 4..row + right as usize * 4) {
                span.as_chunks_mut::<4>().0.fill(pixel);
                middle = left..right;
            }
        }
        for px in (x0..middle.start).chain(middle.end..x1) {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            if !inside(record.clip, cx, cy) {
                continue;
            }
            let d = distance(cx, cy, record.rect, record.detail);
            let fill = coverage(d);
            if fill == 0 {
                continue;
            }
            let ring = if border > 0.0 { fill - coverage(d + border) } else { 0 };
            let inner = fill - ring;
            if inner > 0 {
                blend(target, px, py, record.color, inner);
            }
            if ring > 0 {
                blend(target, px, py, record.extra, ring);
            }
        }
    }
}

fn paint_blit(record: &DrawRecord, pages: &impl PageSource, region: Region, target: &mut Target<'_>) {
    let Some(page) = pages.mask(record.extra) else { return };
    let (x0, y0, x1, y1) = bounds(record, target, region);
    let [left, top] = [record.rect[0] as i32, record.rect[1] as i32];
    for py in y0..y1 {
        for px in x0..x1 {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            let inside_clip = cx >= record.clip[0]
                && cx < record.clip[0] + record.clip[2]
                && cy >= record.clip[1]
                && cy < record.clip[1] + record.clip[3];
            if !inside_clip {
                continue;
            }
            let mask = inuit_text::sample(&page, record.detail[0] as i32 + px - left, record.detail[1] as i32 + py - top);
            if mask == 0 {
                continue;
            }
            let a = u32::from(mask) * u32::from(alpha(record.color)) / 255;
            blend(target, px, py, record.color, a * 255 / 255);
        }
    }
}

/// Copies a picture into a rectangle. The nearest pixel of the picture is
/// taken for each pixel of the screen.
fn paint_image(record: &DrawRecord, pages: &impl PageSource, region: Region, target: &mut Target<'_>) {
    let Some(image) = pages.picture(record.extra) else { return };
    let [left, top, width, height] = record.rect;
    let [from_x, from_y, source_width, source_height] = record.detail;
    if width <= 0.0 || height <= 0.0 || source_width <= 0.0 || source_height <= 0.0 {
        return;
    }
    let (x0, y0, x1, y1) = bounds(record, target, region);
    for py in y0..y1 {
        for px in x0..x1 {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            if !inside(record.clip, cx, cy) {
                continue;
            }
            let x = from_x + (cx - left) / width * source_width;
            let y = from_y + (cy - top) / height * source_height;
            let [red, green, blue, alpha] = inuit_text::rgba(&image, x as i32, y as i32);
            if alpha == 0 {
                continue;
            }
            let color = (u32::from(red) << 24) | (u32::from(green) << 16) | (u32::from(blue) << 8) | u32::from(alpha);
            // The corners of the picture are rounded like a box's.
            blend(target, px, py, color, coverage(distance(cx, cy, record.rect, [record.border; 4])));
        }
    }
}

/// Puts a colour over a pixel. `strength` is 0 to 255.
fn blend(target: &mut Target<'_>, px: i32, py: i32, color: u32, strength: u32) {
    let strength = u32::from(alpha(color)) * strength / 255;
    if strength == 0 {
        return;
    }
    let at = py as usize * target.stride + px as usize * 4;
    let Some(pixel) = target.pixels.get_mut(at..at + 4) else { return };
    let keep = 255 - strength;
    let rgb = color & 0xffff_ff00;
    // The bytes of a pixel are blue, green and red; a colour is `0xRRGGBBAA`.
    for (channel, shift) in [(2usize, 24u32), (1, 16), (0, 8)] {
        let source = ((rgb >> shift) & 0xff) * strength;
        let under = u32::from(pixel[channel]) * keep;
        pixel[channel] = ((source + under + 127) / 255) as u8;
    }
    pixel[3] = 255;
}
