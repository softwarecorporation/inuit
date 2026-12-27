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
use inuit_core::math::{Rect, ceil, floor, sqrt};
use inuit_core::scratch::Full;
use inuit_scene::{mesh, op, same_effects, split_effects, DrawRecord, Map};
use inuit_text::{MaskPage, RgbaPage};

mod blur;
mod occlusion;
mod scroll;
pub use scroll::{ScrollCache, ScrollWork};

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
    let [_, _, across, down, radius] = corner(px, py, rect, radii);
    // Ordered comparisons select zero for NaN too, without a separate
    // unordered test for each min/max in the vectorized pixel loop.
    let x = if across > 0.0 { across } else { 0.0 };
    let y = if down > 0.0 { down } else { 0.0 };
    let inner = across.max(down);
    let inner = if inner < 0.0 { inner } else { 0.0 };
    sqrt(x * x + y * y) + inner - radius
}

fn corner(px: f32, py: f32, rect: [f32; 4], radii: [f32; 4]) -> [f32; 5] {
    let [x, y, w, h] = rect;
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let middle_x = x + half_w;
    let middle_y = y + half_h;
    let pick = |radii: [f32; 4]| if px < middle_x {
        if py < middle_y { radii[0] } else { radii[3] }
    } else if py < middle_y {
        radii[1]
    } else {
        radii[2]
    };
    let limit = |r: f32| r.min(half_w).min(half_h).max(0.0);
    // In a WebAssembly scanline the limits are invariant, the quadrant isn't.
    // Keep the single clamp for scalar callers sampling unrelated rectangles.
    let radius = if cfg!(all(target_arch = "wasm32", target_feature = "simd128")) {
        pick(radii.map(limit))
    } else {
        limit(pick(radii))
    };
    let across = (px - middle_x).abs() - (half_w - radius);
    let down = (py - middle_y).abs() - (half_h - radius);
    [px - middle_x, py - middle_y, across, down, radius]
}

// Convert both edges of a ring to device distances using the same local normal.
fn mapped_edge(map: Map, px: f32, py: f32, rect: [f32; 4], radii: [f32; 4], inset: f32) -> (u32, u32) {
    let [dx, dy, across, down, radius] = corner(px, py, rect, radii);
    let (x, y) = (across.max(0.0), down.max(0.0));
    let length = sqrt(x * x + y * y);
    let (nx, ny) = if length > 0.0 {
        (x / length, y / length)
    } else if across >= down {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    let nx = if dx < 0.0 { -nx } else { nx };
    let ny = if dy < 0.0 { -ny } else { ny };
    let [a, b, c, d] = map.linear;
    let (gx, gy) = (a * nx + c * ny, b * nx + d * ny);
    let g = sqrt(gx * gx + gy * gy);
    let distance = length + across.max(down).min(0.0) - radius;
    let fill = coverage_through(distance / g);
    let ring = if inset > 0.0 { fill - coverage_through((distance + inset) / g) } else { 0 };
    (fill, ring)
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

/// The distance of a point from the edge of a rounded rectangle, through
/// Inauguration where the build has linked a library the painter draws through
/// on this target, and through the Rust elsewhere. The Rust functions above
/// stay as they are, as the measure of the part written in Inauguration, so
/// the painter calls these.
fn distance_through(px: f32, py: f32, rect: [f32; 4], radii: [f32; 4]) -> f32 {
    match inuit_inaug::edges() {
        Some(inaug) => inaug.distance_of(px, py, rect, radii),
        None => distance(px, py, rect, radii),
    }
}

/// The coverage of a pixel at a distance from an edge, through Inauguration
/// where the build has linked a library the painter draws through on this
/// target, and through the Rust elsewhere.
fn coverage_through(d: f32) -> u32 {
    match inuit_inaug::edges() {
        Some(inaug) => inaug.coverage_of(d),
        None => coverage(d),
    }
}

/// Where a record finds the page it copies.
pub trait PageSource {
    /// The page of glyph masks number `page`, when there is one.
    fn mask(&self, page: u32) -> Option<MaskPage<'_>>;
    /// The page of a picture number `page`, when there is one.
    fn picture(&self, page: u32) -> Option<RgbaPage<'_>>;
    /// Bytes between mask rows, or `None` for packed rows.
    fn mask_stride(&self, _page: u32) -> Option<usize> { None }
    /// Bytes between picture rows, or `None` for packed rows.
    fn picture_stride(&self, _page: u32) -> Option<usize> { None }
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
/// Invalid scenes and scenes requiring scratch leave the target untouched.
pub fn paint_from(records: &[DrawRecord], pages: &impl PageSource, target: &mut Target<'_>) {
    let _ = paint_with_scratch(records, pages, target, &mut []);
}

/// Bytes for the largest blur tile and one filter line, reused by sibling groups.
pub fn scratch_bytes(records: &[DrawRecord]) -> usize {
    blur::bytes(records, blur::radius(records))
}

/// Draw a scene, checking the caller's scratch before touching any output.
pub fn paint_with_scratch(records: &[DrawRecord], pages: &impl PageSource, target: &mut Target<'_>, scratch: &mut [u8]) -> Result<(), Full> {
    if inuit_scene::validate_effects(records).is_err() {
        return Ok(());
    }
    let needed = scratch_bytes(records);
    if scratch.len() < needed { return Err(Full { needed }); }
    let screen = (0, 0, target.width as i32, target.height as i32);
    paint_region(split_effects(records), pages, target, screen, scratch);
    Ok(())
}

type Region = (i32, i32, i32, i32);

/// Repaint without scratch. Scenes needing blur leave the target untouched.
/// The mask stability requirement of [`repaint_with_scratch`] also applies here.
pub fn repaint(previous: Option<&[DrawRecord]>, records: &[DrawRecord], pages: &impl PageSource, target: &mut Target<'_>) -> u64 {
    repaint_with_scratch(previous, records, pages, target, &mut []).unwrap_or(0)
}

/// Reconstruct a frame over zero. `previous` must describe the current pixels.
/// Equal blits must sample the same mask bytes. Pass `None` if a page was
/// replaced under the same number and its samples may have changed.
/// Pictures always contribute damage, even when their records match.
/// A change to the shared effect and clip table invalidates the whole frame.
/// Returns the number of pixels in the region replayed.
pub fn repaint_with_scratch(previous: Option<&[DrawRecord]>, records: &[DrawRecord], pages: &impl PageSource, target: &mut Target<'_>, scratch: &mut [u8]) -> Result<u64, Full> {
    let [l, t, r, b] = repaint_region_with_scratch(previous, records, pages, target, scratch)?;
    Ok(u64::from(r - l) * u64::from(b - t))
}

/// Like [`repaint_with_scratch`], returning the replayed pixel bounds
/// `[left, top, right, bottom]` (exclusive ends), or all zeros if untouched.
pub fn repaint_region_with_scratch(previous: Option<&[DrawRecord]>, records: &[DrawRecord], pages: &impl PageSource, target: &mut Target<'_>, scratch: &mut [u8]) -> Result<[u32; 4], Full> {
    if inuit_scene::validate_effects(records).is_err() {
        return Ok([0; 4]);
    }
    let radius = blur::radius(records);
    let needed = blur::bytes(records, radius);
    if scratch.len() < needed { return Err(Full { needed }); }
    let screen = (0, 0, target.width as i32, target.height as i32);
    let (records, effects) = split_effects(records);
    let mut region = screen;
    if let Some((old, _)) = previous.map(split_effects).filter(|(_, table)| same_effects(table, effects)) {
        region = (screen.2, screen.3, 0, 0);
        // Count all groups from the outermost transform through its matching end.
        let mut transformed = 0usize;
        'damage: for i in 0..old.len().max(records.len()) {
            let (before, after) = (old.get(i), records.get(i));
            if before == after && let Some(draw) = after && draw.operation() != op::IMAGE {
                match draw.operation() {
                    op::BEGIN if transformed != 0 || draw.color == 2 => transformed += 1,
                    op::END if transformed != 0 => transformed -= 1,
                    _ => {}
                }
                continue;
            }
            for r in [before, after].into_iter().flatten() {
                // A moved end can change membership even for unchanged draws.
                // Inside a transform, local bounds need not contain the damaged ink.
                if transformed != 0 || matches!(r.operation(), op::BEGIN | op::END) {
                    region = screen;
                    break 'damage;
                }
                let (l, t, r, b) = bounds(r, screen);
                if l < r && t < b {
                    region = (region.0.min(l), region.1.min(t), region.2.max(r), region.3.max(b));
                }
            }
        }
    }
    if region.0 >= region.2 || region.1 >= region.3 { return Ok([0; 4]); }
    // A changed group marker already invalidated the screen. Otherwise the
    // largest current filter also bounds the old ink's influence.
    let region = blur::expand(region, radius, screen);
    let (l, t, r, b) = region;
    // An opaque viewport fill replaces every damaged byte. Keep half-pixel
    // centres exact in f32 and leave short or overlapping rows on the old path.
    let viewport = [0., 0., target.width as f32, target.height as f32];
    let covered = records.first().is_some_and(|first| {
        alpha(first.color) == 255 && *first == DrawRecord::fill(viewport, viewport, first.color)
    }) && target.width.max(target.height) <= 1 << 23
        && target.stride >= target.width as usize * 4
        && target.pixels.len() >= target.stride.saturating_mul(target.height as usize);
    if !covered {
        for y in t..b {
            let row = y as usize * target.stride;
            if let Some(span) = target.pixels.get_mut(row + l as usize * 4..row + r as usize * 4) {
                span.fill(0);
            }
        }
    }
    paint_region((records, effects), pages, target, region, scratch);
    Ok([l as u32, t as u32, r as u32, b as u32])
}

fn paint_region((records, effects): (&[DrawRecord], &[DrawRecord]), pages: &impl PageSource, target: &mut Target<'_>, clip: Region, scratch: &mut [u8]) {
    let screen = (0, 0, target.width as i32, target.height as i32);
    let mut surface = Surface { pixels: target.pixels, stride: target.stride, origin: None, screen, map: None };
    paint_into(records, effects, pages, &mut surface, clip, scratch);
}

// Tiles always address screen pixels. Only sampling and clips change space.
struct Surface<'a> {
    pixels: &'a mut [u8],
    stride: usize,
    origin: Option<(i32, i32)>,
    screen: Region,
    map: Option<Map>,
}

fn group_map(begin: &DrawRecord, parent: Option<Map>) -> Option<Map> {
    if begin.color == 2 { Some(Map::from_begin(begin)) } else { parent }
}

impl Surface<'_> {
    fn offset(&self, x: i32, y: i32) -> usize {
        let (left, top) = self.origin.unwrap_or_default();
        (y - top) as usize * self.stride + (x - left) as usize * 4
    }
}

fn paint_into(mut records: &[DrawRecord], effects: &[DrawRecord], pages: &impl PageSource, target: &mut Surface<'_>, clip: Region, scratch: &mut [u8]) {
    while let Some((record, rest)) = records.split_first() {
        records = rest;
        match record.operation() {
            op::BEGIN => {
                // Validation guarantees a matching end and bounds the recursion.
                // Scan once for the group's footprint, not once per screen tile.
                let mut map = group_map(record, target.map);
                let limit = if map.is_some() { clip } else { bounds(record, clip) };
                let mut saved = [None; 8];
                let mut area = (i32::MAX, i32::MAX, 0, 0);
                let mut radius = record.extra;
                let mut depth = 1usize;
                let mut layers = 1;
                for (i, child) in rest.iter().enumerate() {
                    match child.operation() {
                        op::BEGIN => {
                            let Some(slot) = saved.get_mut(depth) else { return };
                            *slot = map;
                            map = group_map(child, map);
                            depth += 1;
                            layers = layers.max(depth);
                            radius = radius.max(child.extra);
                        }
                        op::END => {
                            depth -= 1;
                            if depth == 0 {
                                let (children, tail) = rest.split_at(i);
                                records = tail.split_at(1).1;
                                // A nested blur can spill into an opacity tile
                                // even if no child intersects that tile directly.
                                let area = blur::expand(area, radius, limit);
                                if record.border > 0.0 && area.0 < area.2 && area.1 < area.3 {
                                    if record.extra == 0 {
                                        // A transform inherited from this group or above
                                        // can enlarge a child's local viewport.
                                        let reserved = if map.is_some() { blur::full_bytes(radius) } else { blur::bytes(children, radius) };
                                        let capacity = (scratch.len() - reserved) / layers / 4;
                                        paint_group(record, children, effects, pages, target, area, scratch, capacity);
                                    } else {
                                        blur::paint(record, children, effects, pages, target, area, scratch);
                                    }
                                }
                                break;
                            }
                            map = saved.get(depth).copied().flatten();
                        }
                        _ => {
                            let (l, t, r, b) = draw_bounds(child, target.screen, map);
                            if l < r && t < b {
                                area = (area.0.min(l), area.1.min(t), area.2.max(r), area.3.max(b));
                            }
                        }
                    }
                }
            }
            operation => {
                // Only unmapped siblings share pixel coordinates with the clip.
                let later = if target.map.is_none() { rest } else { &[] };
                occlusion::visible(record, later, clip, |clip| match operation {
                    op::RECT => paint_rect(record, effects, clip, target, alpha(record.color) == 255, |_, _| record.color),
                    op::EFFECT => {
                        let Some(slot) = effects.get(record.color as usize) else { return };
                        match slot.color {
                            inuit_scene::LINEAR_GRADIENT | inuit_scene::RADIAL_GRADIENT => {
                                let opaque = alpha(slot.clip[0].to_bits() & slot.clip[1].to_bits()) == 255;
                                paint_rect(record, effects, clip, target, opaque, gradient(slot));
                            }
                            inuit_scene::SHADOW => paint_shadow(record, effects, slot, clip, target),
                            _ => {}
                        }
                    }
                    op::BLIT => {
                        let Some(page) = pages.mask(record.extra) else { return };
                        let stride = pages.mask_stride(record.extra).unwrap_or(page.width as usize);
                        paint_blit(record, effects, page, stride, clip, target);
                    }
                    op::IMAGE => {
                        let Some(image) = pages.picture(record.extra) else { return };
                        let stride = pages.picture_stride(record.extra).unwrap_or((image.width as usize).saturating_mul(4));
                        paint_image(record, effects, image, stride, clip, target);
                    }
                    op::MESH => mesh::pixels(
                        record, effects, draw_bounds(record, clip, target.map), target.map,
                        |_, _, u, v| inside(record, effects, u, v),
                        |x, y, _, color| blend(target, x, y, color, 255),
                    ),
                    _ => {}
                });
            }
        }
    }
}

fn paint_group(begin: &DrawRecord, children: &[DrawRecord], effects: &[DrawRecord], pages: &impl PageSource, parent: &mut Surface<'_>, area: Region, scratch: &mut [u8], capacity: usize) {
    // Prefer complete scanlines. Keep the fixed tile when the caller lends
    // no extra memory beyond what a descendant blur needs.
    let mut small = [0; 16 * 8 * 4];
    let (width, height, pixels, scratch) = if capacity > 16 * 8 {
        let width = capacity.min((area.2 - area.0) as usize);
        let height = (capacity / width).min((area.3 - area.1) as usize);
        let (pixels, rest) = scratch.split_at_mut(width * height * 4);
        (width, height, pixels, rest)
    } else {
        (16, 8, small.as_mut_slice(), scratch)
    };
    let map = group_map(begin, parent.map);
    for top in (area.1..area.3).step_by(height) {
        for left in (area.0..area.2).step_by(width) {
            let right = left.saturating_add(width as i32).min(area.2);
            let bottom = top.saturating_add(height as i32).min(area.3);
            pixels[..(bottom - top) as usize * width * 4].fill(0);
            let mut tile = Surface { pixels, stride: width * 4, origin: Some((left, top)), screen: parent.screen, map };
            let output = (left, top, right, bottom);
            paint_into(children, effects, pages, &mut tile, output, scratch);
            composite(begin, effects, parent, &tile, output);
        }
    }
}

fn composite(begin: &DrawRecord, effects: &[DrawRecord], parent: &mut Surface<'_>, tile: &Surface<'_>, (left, top, right, bottom): Region) {
    let map = parent.map;
    let passes = |x: i32, y: i32| {
        let [cx, cy] = sample(map, x, y);
        inside(begin, effects, cx, cy)
    };
    for y in top..bottom {
        let Some(row) = tile.pixels.get(tile.offset(left, y)..tile.offset(right, y)) else { continue };
        let row = row.as_chunks::<4>().0;
        // A solid span under a convex clip has one premultiplied source.
        // Scale it once and blend contiguous destination bytes in place.
        if let Some(&first) = row.first()
            && passes(left, y) && passes(right - 1, y)
            && row.iter().all(|&p| p == first)
        {
            let ink = first.map(|v| (f32::from(v) * begin.border + 0.5) as u16);
            if ink[3] == 0 { continue; }
            let keep = 255 - ink[3];
            let range = parent.offset(left, y)..parent.offset(right, y);
            let Some(dst) = parent.pixels.get_mut(range) else { continue };
            for pixel in dst.as_chunks_mut::<4>().0 {
                for (channel, value) in pixel.iter_mut().zip(ink) {
                    *channel = (value + (u16::from(*channel) * keep + 127) / 255) as u8;
                }
                if parent.origin.is_none() { pixel[3] = 255; }
            }
            continue;
        }
        for (x, pixel) in (left..right).zip(row) {
            if pixel[3] == 0 || !passes(x, y) {
                continue;
            }
            let [b, g, r, a] = pixel.map(|v| (f32::from(v) * begin.border + 0.5) as u32);
            if a != 0 {
                over(parent, x, y, [b * 255, g * 255, r * 255], a);
            }
        }
    }
}

/// Draws every record in order into the target.
///
/// For a scene with blur use [`paint_with_scratch`].
pub fn paint(records: &[DrawRecord], pages: &[MaskPage<'_>], images: &[RgbaPage<'_>], target: &mut Target<'_>) {
    paint_from(records, &(pages, images), target)
}

fn sample(map: Option<Map>, x: i32, y: i32) -> [f32; 2] {
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    map.map_or([x, y], |m| m.point(x, y))
}

// Bound in device pixels before culling. The exact local clip is tested per sample.
fn draw_bounds(record: &DrawRecord, region: Region, map: Option<Map>) -> Region {
    let Some(map) = map else { return bounds(record, region) };
    let Some(forward) = map.inverse() else { return region };
    let [x, y, w, h] = record.rect;
    let rect = forward.bounds(Rect::new(x, y, w, h));
    let margin = if matches!(record.operation(), op::RECT | op::EFFECT) { 0.5 } else { 0.0 };
    (region.0.max(floor(rect.x - margin) as i32), region.1.max(floor(rect.y - margin) as i32),
     region.2.min(ceil(rect.right() + margin) as i32), region.3.min(ceil(rect.bottom() + margin) as i32))
}

/// The rows and columns of the target a record can touch, with the clip.
fn bounds(record: &DrawRecord, region: Region) -> Region {
    let (rect, clip) = (record.rect, record.clip);
    let margin = if matches!(record.operation(), op::RECT | op::EFFECT) { 0.5 } else { 0.0 };
    let left = (rect[0] - margin).max(clip[0]).max(0.0);
    let top = (rect[1] - margin).max(clip[1]).max(0.0);
    let right = (rect[0] + rect[2] + margin).min(clip[0] + clip[2]);
    let bottom = (rect[1] + rect[3] + margin).min(clip[1] + clip[3]);
    (region.0.max(floor(left) as i32), region.1.max(floor(top) as i32),
     region.2.min(ceil(right) as i32), region.3.min(ceil(bottom) as i32))
}

/// Test the pixel centre once, without multiplying coverage into each child's ink.
fn inside(record: &DrawRecord, table: &[DrawRecord], cx: f32, cy: f32) -> bool {
    let [x, y, w, h] = record.clip;
    cx >= x && cx < x + w && cy >= y && cy < y + h
        && (record.clip_index() == 0 || inuit_scene::inside_clips(table, record.clip_index(), cx, cy))
}

/// Sample in box-local pixels. Mix straight colour channels before `blend` applies alpha.
fn gradient(slot: &DrawRecord) -> impl Fn(f32, f32) -> u32 {
    let [x0, y0, x1, y1] = slot.rect;
    let (dx, dy) = (x1 - x0, y1 - y0);
    let squared = dx * dx + dy * dy;
    let radial = slot.color == inuit_scene::RADIAL_GRADIENT;
    let divisor = if radial { slot.rect[2] } else { squared };
    let from = slot.clip[0].to_bits();
    let to = slot.clip[1].to_bits();
    move |x, y| {
        if divisor <= 0.0 { return from; }
        let (x, y) = (x - x0, y - y0);
        let along = if radial {
            let d2 = x * x + y * y;
            if d2 == 0.0 { return from; }
            if d2 >= divisor * divisor { return to; }
            sqrt(d2)
        } else {
            x * dx + y * dy
        };
        let t = (along / divisor).clamp(0.0, 1.0);
        u32::from_be_bytes([24u32, 16, 8, 0].map(|shift| {
            let a = ((from >> shift) & 255) as f32;
            let b = ((to >> shift) & 255) as f32;
            (a + (b - a) * t + 0.5) as u8
        }))
    }
}

fn paint_shadow(record: &DrawRecord, table: &[DrawRecord], slot: &DrawRecord, region: Region, target: &mut Surface<'_>) {
    let map = target.map;
    let (x0, y0, x1, y1) = draw_bounds(record, region, map);
    let blur = slot.rect[2];
    let color = slot.clip[0].to_bits();
    // The scene already applied the offset and expanded the bounds by the blur.
    let [x, y, w, h] = record.rect;
    let rect = [x + blur, y + blur, w - 2.0 * blur, h - 2.0 * blur];
    for py in y0..y1 {
        for px in x0..x1 {
            let [cx, cy] = sample(map, px, py);
            if !inside(record, table, cx, cy) { continue; }
            let strength = if blur == 0.0 {
                match map {
                    Some(m) => mapped_edge(m, cx, cy, rect, record.detail, 0.0).0,
                    None => coverage_through(distance_through(cx, cy, rect, record.detail)),
                }
            } else {
                let d = distance_through(cx, cy, rect, record.detail);
                let t = (0.5 - d / (2.0 * blur)).clamp(0.0, 1.0);
                (t * t * (3.0 - 2.0 * t) * 255.0 + 0.5) as u32
            };
            blend(target, px, py, color, strength);
        }
    }
}

fn mapped_samples(record: &DrawRecord, table: &[DrawRecord], region: Region, map: Map, mut draw: impl FnMut(i32, i32, f32, f32)) {
    let (x0, y0, x1, y1) = draw_bounds(record, region, Some(map));
    for py in y0..y1 {
        for px in x0..x1 {
            let [cx, cy] = map.point(px as f32 + 0.5, py as f32 + 0.5);
            if inside(record, table, cx, cy) { draw(px, py, cx, cy); }
        }
    }
}

// Intersect the rounded parents once per row. A precision fallback still
// needs to test only the parents not yet included in the span.
fn clip_span(native: &inuit_inaug::Viewport, table: &[DrawRecord], mut index: u32, cy: f32, mut span: [usize; 2]) -> Option<([usize; 2], u32)> {
    while index != 0 {
        let slot = table.get(index as usize - 1)?;
        if slot.extra >= index { return None; }
        match native.clip_row(slot.rect, slot.clip, cy, &mut span) {
            Some(true) => index = slot.extra,
            Some(false) => return None,
            None => break,
        }
    }
    Some((span, index))
}

fn clipped_rows(record: &DrawRecord, table: &[DrawRecord], (x0, y0, x1, y1): Region,
                native: &inuit_inaug::Viewport, mut draw: impl FnMut(i32, i32, f32, f32)) {
    let [l, t, w, h] = record.clip;
    let clip = Rect::new(l, t, w, h);
    for py in y0..y1 {
        let cy = py as f32 + 0.5;
        let span = [x0 as usize, x1 as usize];
        let Some(([start, end], index)) = clip_span(native, table, record.clip_index(), cy, span) else { continue };
        for px in start as i32..end as i32 {
            let cx = px as f32 + 0.5;
            if clip.contains(cx, cy) && (index == 0 || inuit_scene::inside_clips(table, index, cx, cy)) {
                draw(px, py, cx, cy);
            }
        }
    }
}

fn paint_rect(record: &DrawRecord, table: &[DrawRecord], region: Region, target: &mut Surface<'_>, opaque: bool, color: impl Fn(f32, f32) -> u32) {
    let border = record.border;
    let [x, y, width, _] = record.rect;
    let inset = border.max(0.0);
    if let Some(map) = target.map {
        return mapped_samples(record, table, region, map, |px, py, cx, cy| {
            let (fill, ring) = mapped_edge(map, cx, cy, record.rect, record.detail, inset);
            if ring < fill { blend(target, px, py, color(cx - x, cy - y), fill - ring); }
            if ring > 0 { blend(target, px, py, record.extra, ring); }
        });
    }
    let (x0, y0, x1, y1) = bounds(record, region);
    // Opaque fills already skip their solid interior. Short rows do not
    // amortize the native call and the searches at the two edges.
    if !opaque && record.clip_index() != 0 && x1.saturating_sub(x0) >= 32
        && let Some(native) = inuit_inaug::viewport()
    {
        return clipped_rows(record, table, (x0, y0, x1, y1), native, |px, py, cx, cy| {
            rect_pixel(record, target, px, py, cx, cy, &color);
        });
    }
    // The widest corner. On a row between the corners the edges of the
    // rectangle are straight, so the row is solid from one edge to the other
    // and only a border is drawn pixel by pixel. On a row that meets a corner
    // the solid part starts a radius in, as it did before.
    let widest = record.detail.into_iter().fold(0.0, f32::max);
    let radius = widest.min(width * 0.5).min(record.rect[3] * 0.5).max(0.0);
    let (clip_left, clip_right) = (ceil(record.clip[0]) as i32, floor(record.clip[0] + record.clip[2]) as i32);
    for py in y0..y1 {
        let cy = py as f32 + 0.5;
        let straight = cy >= y + radius && cy <= y + record.rect[3] - radius;
        let reach = if straight { inset } else { inset.max(widest) };
        let left = x0.max(ceil(x + reach) as i32).max(clip_left);
        let right = x1.min(floor(x + width - reach) as i32).min(clip_right);
        // Within each half of a row distance decreases towards the centre.
        // Check both ends with the same arithmetic as the edge pixels, even
        // for fractional borders and different radii on the two halves.
        // Rounded clips are convex: if both ends pass, the whole span passes.
        let solid = |px: i32| {
            let cx = px as f32 + 0.5;
            inside(record, table, cx, cy) && edge(cx, cy, record.rect, record.detail, inset) == 255
        };
        let mut middle = x1..x1;
        if opaque && right.saturating_sub(left) >= 8 && solid(left) && solid(right - 1) {
            middle = left..right;
            if !straight {
                // Extend the span outwards from each corner's centre towards
                // the arc. The exact endpoint checks still decide coverage.
                let [left_top, right_top, right_bottom, left_bottom] = record.detail;
                let upper = cy < y + record.rect[3] * 0.5;
                let (left_radius, right_radius) = if upper { (left_top, right_top) } else { (left_bottom, right_bottom) };
                let limit = record.rect[3].min(width) * 0.5;
                let (left_radius, right_radius) = (left_radius.min(limit).max(0.0), right_radius.min(limit).max(0.0));
                // Inside a border the solid part ends a border short of the arc.
                let reach = |radius: f32| {
                    let centre_y = if upper { y + radius } else { y + record.rect[3] - radius };
                    let (short, away) = (radius - inset - 0.5, cy - centre_y);
                    short * short - away * away
                };
                let left_reach = reach(left_radius);
                if left_reach > 0.0 {
                    // A pixel of margin keeps rounding on the side of the exact
                    // path, and the span stays inside the rows and columns
                    // the record was limited to.
                    let at = x0.max(ceil(x + left_radius - sqrt(left_reach)) as i32 + 1);
                    if at < middle.start && solid(at) {
                        middle.start = at;
                    }
                }
                let right_reach = reach(right_radius);
                if right_reach > 0.0 {
                    let at = x1.min(floor(x + width - right_radius + sqrt(right_reach)) as i32 - 1);
                    if at > middle.end && solid(at - 1) {
                        middle.end = at;
                    }
                }
            }
            let bytes = target.offset(middle.start, py)..target.offset(middle.end, py);
            if let Some(span) = target.pixels.get_mut(bytes) {
                for (px, pixel) in middle.clone().zip(span.as_chunks_mut::<4>().0) {
                    *pixel = color(px as f32 + 0.5 - x, cy - y).rotate_right(8).to_le_bytes();
                }
            }
        } else if record.operation() == op::RECT && inset == 0.0 && record.clip_index() == 0 && right.saturating_sub(left) >= 8 {
            // On a horizontal edge the distance is independent of x when
            // across <= min(down, 0). Across is greatest at an end, provided
            // the radius does not change as we cross the centre of the row.
            let (first, last) = (left as f32 + 0.5, (right - 1) as f32 + 0.5);
            let [_, _, a, down, r] = corner(first, cy, record.rect, record.detail);
            let [_, _, b, _, s] = corner(last, cy, record.rect, record.detail);
            if r == s && a.max(b) <= down.min(0.0) && inside(record, table, first, cy) && inside(record, table, last, cy) {
                middle = left..right;
                let fill = edge(first, cy, record.rect, record.detail, 0.0);
                if fill != 0 {
                    for px in middle.clone() {
                        blend(target, px, py, record.color, fill);
                    }
                }
            }
        }
        for px in (x0..middle.start).chain(middle.end..x1) {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            if inside(record, table, cx, cy) {
                rect_pixel(record, target, px, py, cx, cy, &color);
            }
        }
    }
}

#[inline]
fn rect_pixel(record: &DrawRecord, target: &mut Surface<'_>, px: i32, py: i32, cx: f32, cy: f32, color: &impl Fn(f32, f32) -> u32) {
    let fill = edge(cx, cy, record.rect, record.detail, 0.0);
    if fill == 0 { return; }
    // The ring is the part that the border covers: the fill shows inside it.
    let border = record.border;
    let ring = if border > 0.0 { fill - edge(cx, cy, record.rect, record.detail, border) } else { 0 };
    if ring < fill {
        blend(target, px, py, color(cx - record.rect[0], cy - record.rect[1]), fill - ring);
    }
    if ring > 0 { blend(target, px, py, record.extra, ring); }
}

/// How much of a pixel a surface covers, from 0 to 255, at the point `px` and
/// `py`: the same number as `coverage` of the `distance` of the point, moved
/// inwards by `inset` as the inside edge of a border is.
///
/// Most pixels beside an edge are surely inside or surely outside. Their
/// distance is compared through its square, which needs no square root. Only a
/// pixel that the edge truly cuts is given the square root, by the two public
/// functions that the shader mirrors.
fn edge(px: f32, py: f32, rect: [f32; 4], radii: [f32; 4], inset: f32) -> u32 {
    let [_, _, across, down, radius] = corner(px, py, rect, radii);
    // The part of the distance that needs no square root, which is never positive.
    let flat = across.max(down).min(0.0);
    let squared = across.max(0.0) * across.max(0.0) + down.max(0.0) * down.max(0.0);
    // A margin keeps a pixel exactly on a threshold on the exact path.
    const MARGIN: f32 = 0.001;
    let whole = radius - 0.5 - inset - flat - MARGIN;
    if whole >= 0.0 && squared <= whole * whole {
        return 255;
    }
    let empty = radius + 0.5 + 0.5 / 255.0 + MARGIN - inset - flat;
    if squared >= empty * empty {
        return 0;
    }
    coverage_through(distance_through(px, py, rect, radii) + inset)
}

fn pixel<const N: usize>(pixels: &[u8], width: u32, height: u32, stride: usize, x: i32, y: i32) -> Option<[u8; N]> {
    if x < 0 || y < 0 || x as u32 >= width || y as u32 >= height {
        return None;
    }
    let row = (y as usize).checked_mul(stride)?;
    let at = row.checked_add((x as usize).checked_mul(N)?)?;
    pixels.get(at..)?.first_chunk().copied()
}

fn paint_blit(record: &DrawRecord, table: &[DrawRecord], page: MaskPage<'_>, stride: usize, region: Region, target: &mut Surface<'_>) {
    if let Some(map) = target.map {
        let [left, top, w, h] = record.rect;
        let rect = Rect::new(left, top, w, h);
        return mapped_samples(record, table, region, map, |px, py, cx, cy| {
            if !rect.contains(cx, cy) { return; }
            // Choose the texel before adding the integer atlas origin, which
            // can round a point just inside the glyph into the next glyph.
            let x = (record.detail[0] + floor(cx - left)) as i32;
            let y = (record.detail[1] + floor(cy - top)) as i32;
            if let Some([mask]) = pixel::<1>(page.pixels, page.width, page.height, stride, x, y) {
                blend(target, px, py, record.color, u32::from(mask));
            }
        });
    }
    let (x0, y0, x1, y1) = bounds(record, region);
    let dx = i64::from(record.detail[0] as i32) - i64::from(record.rect[0] as i32);
    let dy = i64::from(record.detail[1] as i32) - i64::from(record.rect[1] as i32);
    // Intersect the signed atlas coordinates once. A short final row
    // ends the zip early rather than exposing padding or another page.
    let left = i64::from(x0).max(-dx);
    let right = i64::from(x1).min(i64::from(page.width).min(1 << 31) - dx);
    if left >= right || y0 >= y1 { return; }
    let column = (left + dx) as usize;
    // With no rounded parents, the two extreme centres cover the whole rectangle.
    let contained = record.clip_index() == 0
        && inside(record, table, left as f32 + 0.5, y0 as f32 + 0.5)
        && inside(record, table, (right - 1) as f32 + 0.5, (y1 - 1) as f32 + 0.5);
    for py in y0..y1 {
        let Ok(y) = i32::try_from(dy + i64::from(py)) else { continue };
        if y < 0 || y as u32 >= page.height { continue; }
        let Some(at) = (y as usize).checked_mul(stride).and_then(|start| start.checked_add(column)) else { continue };
        let Some(row) = page.pixels.get(at..) else { continue };
        for (px, &mask) in (left as i32..right as i32).zip(row) {
            if mask == 0 || (!contained && !inside(record, table, px as f32 + 0.5, py as f32 + 0.5)) {
                continue;
            }
            // The mask says how much of the ink covers the pixel. `blend` applies
            // the transparency of the colour to it once, as the shaders do.
            blend(target, px, py, record.color, u32::from(mask));
        }
    }
}

// Keep the column buffer off the guest stack when drawing small icons or partial edges.
#[inline(never)]
fn picture_rows(record: &DrawRecord, table: &[DrawRecord], image: RgbaPage<'_>, stride: usize,
                (x0, y0, x1, y1): Region, target: &mut Surface<'_>, native: &inuit_inaug::Viewport) {
    let [left, top, width, height] = record.rect;
    let [from_x, from_y, source_width, source_height] = record.detail;
    let mut columns = [0.; 64];
    for first in (x0..x1).step_by(columns.len()) {
        let count = columns.len().min((x1 - first) as usize);
        let (block, _) = columns.split_at_mut(count);
        native.picture_columns([left, width, from_x, source_width], first as usize, block);
        for py in y0..y1 {
            let cy = py as f32 + 0.5;
            let span = [first as usize, first as usize + count];
            let Some(([start, end], index)) = clip_span(native, table, record.clip_index(), cy, span) else { continue };
            let y = (from_y + (cy - top) / height * source_height) as i32;
            if y < 0 || y as u32 >= image.height { continue; }
            let Some(row) = (y as usize).checked_mul(stride).and_then(|at| image.pixels.get(at..)) else { continue };
            let (pixels, _) = row.as_chunks::<4>();
            let samples = (start as i32..end as i32).zip(block.iter().skip(start - first as usize));
            let draw = |(px, &x): (i32, &f32)| {
                let x = x as i32;
                if x >= 0 && (x as u32) < image.width && let Some(&rgba) = pixels.get(x as usize) {
                    blend(target, px, py, u32::from_be_bytes(rgba), 255);
                }
            };
            if index == 0 {
                samples.for_each(draw);
            } else {
                samples.filter(|&(px, _)| inuit_scene::inside_clips(table, index, px as f32 + 0.5, cy)).for_each(draw);
            }
        }
    }
}

/// Copies a picture into a rectangle. The nearest pixel of the picture is
/// taken for each pixel of the screen.
fn paint_image(record: &DrawRecord, table: &[DrawRecord], image: RgbaPage<'_>, stride: usize, region: Region, target: &mut Surface<'_>) {
    let [left, top, width, height] = record.rect;
    let [from_x, from_y, source_width, source_height] = record.detail;
    if width <= 0.0 || height <= 0.0 || source_width <= 0.0 || source_height <= 0.0 {
        return;
    }
    let map = target.map;
    let rect = Rect::new(left, top, width, height);
    let (x0, y0, x1, y1) = draw_bounds(record, region, map);
    // For a square-cornered picture both coverage and the rectangular clip
    // hold throughout if they hold at opposite extremes. Keep partial edges
    // on the point sampler and never reorder overlapping target rows.
    let [l, t, w, h] = record.clip;
    let solid = |x: i32, y: i32| {
        let [cx, cy] = sample(None, x, y);
        Rect::new(l, t, w, h).contains(cx, cy) && edge(cx, cy, record.rect, [0.; 4], 0.) == 255
    };
    if map.is_none() && record.border == 0.
        && x1.saturating_sub(x0) >= 32 && y1.saturating_sub(y0) >= 8 && x1 <= 1 << 23
        && target.stride / 4 >= (x1 - x0) as usize
        && solid(x0, y0) && solid(x1 - 1, y1 - 1)
        && let Some(native) = inuit_inaug::viewport()
    {
        return picture_rows(record, table, image, stride, (x0, y0, x1, y1), target, native);
    }
    for py in y0..y1 {
        for px in x0..x1 {
            let [cx, cy] = sample(map, px, py);
            if (map.is_some() && !rect.contains(cx, cy)) || !inside(record, table, cx, cy) {
                continue;
            }
            let x = from_x + (cx - left) / width * source_width;
            let y = from_y + (cy - top) / height * source_height;
            let Some([red, green, blue, alpha]) = pixel(image.pixels, image.width, image.height, stride, x as i32, y as i32) else { continue };
            if alpha == 0 {
                continue;
            }
            let color = (u32::from(red) << 24) | (u32::from(green) << 16) | (u32::from(blue) << 8) | u32::from(alpha);
            // The corners of the picture are rounded like a box's.
            let strength = match map {
                Some(m) => mapped_edge(m, cx, cy, record.rect, [record.border; 4], 0.0).0,
                None => edge(cx, cy, record.rect, [record.border; 4], 0.0),
            };
            blend(target, px, py, color, strength);
        }
    }
}

/// Puts a colour over a pixel. `strength` is 0 to 255.
fn blend(target: &mut Surface<'_>, px: i32, py: i32, color: u32, strength: u32) {
    let strength = u32::from(alpha(color)) * strength / 255;
    if strength == 0 {
        return;
    }
    if strength == 255 {
        let at = target.offset(px, py);
        if let Some(pixel) = target.pixels.get_mut(at..at + 4) {
            pixel.copy_from_slice(&color.rotate_right(8).to_le_bytes());
        }
        return;
    }
    let [r, g, b, _] = color.to_be_bytes();
    over(target, px, py, [b, g, r].map(|c| u32::from(c) * strength), strength);
}

// Premultiplied channels times 255, so straight ink still rounds only once.
fn over(target: &mut Surface<'_>, px: i32, py: i32, source: [u32; 3], strength: u32) {
    let at = target.offset(px, py);
    let Some(pixel) = target.pixels.get_mut(at..at + 4) else { return };
    let keep = 255 - strength;
    for (channel, ink) in pixel.iter_mut().zip(source) {
        *channel = ((ink + u32::from(*channel) * keep + 127) / 255) as u8;
    }
    pixel[3] = if target.origin.is_some() {
        (strength + (u32::from(pixel[3]) * keep + 127) / 255) as u8
    } else {
        255
    };
}
