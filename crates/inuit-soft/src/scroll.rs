//! A single list on an opaque page. Its visible bands live in the retained
//! target itself. No spare tiles, atlas copies or changes to exported records.
use super::{DrawRecord, Full, PageSource, Region, Target, bounds, ceil, floor, op, paint_region, repaint_with_scratch};
use inuit_scene::{split_effects, validate_effects};

/// Pixel counts are destination areas, not overdraw or bytes read. A copied
/// pixel still costs one read and one write. Unchanged pixels count as neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollWork {
    pub copied: u64,
    pub repainted: u64,
    pub bands_reused: u32,
}

/// Exclusively retains the target and up to `history.len()` ordered draws.
/// A short history disables reuse, never drawing. Start a new cache on resize
/// or target replacement. Only pass the list and its uniform background here,
/// before any fixed overlays. Other scenes can use the ordinary repaint path.
pub struct ScrollCache<'a> {
    target: Target<'a>,
    history: &'a mut [DrawRecord],
    previous: Option<Frame>,
}

struct Frame {
    count: usize,
    // Groups supply damage history only, never a source for band moves.
    translation: Option<[f32; 2]>,
    revision: u64,
}

impl<'a> ScrollCache<'a> {
    /// Reject impossible row layouts before any in-place move.
    pub fn new(target: Target<'a>, history: &'a mut [DrawRecord]) -> Option<Self> {
        let row = (target.width as usize).checked_mul(4)?;
        let last = target.height.checked_sub(1)? as usize;
        if row == 0
            || target.stride < row
            || target.width.max(target.height) > 1 << 22
            || last.checked_mul(target.stride)?.checked_add(row)? > target.pixels.len()
        {
            return None;
        }
        Some(Self { target, history, previous: None })
    }

    pub fn pixels(&self) -> &[u8] {
        self.target.pixels
    }

    /// Forget the last frame without allocating or clearing the target.
    pub fn invalidate(&mut self) {
        self.previous = None;
    }

    /// `translation` is the absolute, clamped displacement of content in device
    /// pixels (scrolling down moves ink up). Change `revision` or invalidate on
    /// screen/list, scale, font, mask contents, stride or atlas generation changes.
    /// Pictures always damage their bands, even at the same revision.
    /// Stable addresses do not imply stable pages. Scratch has the same contract
    /// as `repaint_with_scratch`. A failed frame cannot become a copy source.
    pub fn repaint(
        &mut self,
        records: &[DrawRecord],
        pages: &impl PageSource,
        translation: [f32; 2],
        revision: u64,
        scratch: &mut [u8],
    ) -> Result<ScrollWork, Full> {
        let previous = self.previous.take().filter(|p| p.revision == revision);
        let old = previous.as_ref().and_then(|p| self.history.get(..p.count));
        let source = previous.and_then(|p| p.translation);
        // Even an identical group needs validation and a scratch check.
        // Compare clip words exactly: reserved -0.0 is invalid.
        let mut picture = false;
        if source.is_some() && let Some(before) = old
            && before.len() == records.len()
            && before.iter().zip(records).all(|(a, b)| {
                picture |= a.operation() == op::IMAGE;
                if a.op == op::CLIP_DATA { a.effect() == b.effect() } else { a == b }
            })
        {
            let repainted = if picture {
                repaint_with_scratch(old, records, pages, &mut self.target, scratch)?
            } else {
                0
            };
            self.previous = Some(Frame { count: records.len(), translation: Some(translation), revision });
            return Ok(ScrollWork { repainted, ..Default::default() });
        }
        let (w, h) = (self.target.width as i32, self.target.height as i32);
        let screen = [0., 0., w as f32, h as f32];
        let (items, clips) = split_effects(records);
        let eligible = records.len() <= self.history.len()
            && items
                .first()
                .is_some_and(|base| base.color & 255 == 255 && *base == DrawRecord::fill(screen, screen, base.color))
            && items.iter().all(|r| {
                matches!(r.operation(), op::RECT | op::BLIT | op::IMAGE)
                    && r.clip_index() as usize <= clips.len()
                    && r.rect.iter().chain(&r.clip).chain(&r.detail).all(|v| v.abs() <= 4194304.)
                    && r.border.is_finite()
            })
            && (clips.is_empty() || (clips.iter().all(|c| c.op == op::CLIP_DATA) && validate_effects(records).is_ok()));
        // Invalid scenes also return zero work from repaint_with_scratch.
        // Check before publishing a group as the next damage baseline.
        let retain = eligible || (records.len() <= self.history.len()
            && items.iter().any(|r| r.operation() == op::BEGIN)
            && validate_effects(records).is_ok());
        let old = old.filter(|_| retain);
        let motion = source.filter(|_| eligible).map(|from| {
            (delta(from[0], translation[0], w), delta(from[1], translation[1], h))
        });
        let work = if let (Some((before, previous_clips)), Some((dx, dy))) = (old.map(split_effects), motion)
            && before.first() == items.first()
            && previous_clips.len() == clips.len()
            && dx.abs() < w
            && dy.abs() < h
            && (dx != 0 || dy != 0)
            && let Some(region) = reusable_region(previous_clips, clips, dx, dy, w, h)
        {
            scroll(before, (items, clips), pages, &mut self.target, [dx, dy], region, translation[1] as i32)
        } else {
            let repainted = repaint_with_scratch(old, records, pages, &mut self.target, scratch)?;
            ScrollWork { repainted, ..Default::default() }
        };
        if retain && let Some(saved) = self.history.get_mut(..records.len()) {
            saved.copy_from_slice(records);
            self.previous = Some(Frame { count: records.len(), translation: eligible.then_some(translation), revision });
        }
        Ok(work)
    }
}

fn delta(old: f32, new: f32, extent: i32) -> i32 {
    if let Some(plan) = inuit_inaug::scroll() {
        return (plan.delta)(old.to_bits() as usize, new.to_bits() as usize, extent as isize) as i32;
    }
    if [old, new].into_iter().all(|v| v.abs() <= 4194304. && v == v as i32 as f32) {
        new as i32 - old as i32
    } else {
        extent
    }
}

fn axis(a: f32, b: f32, size: f32, shift: i32, mask: bool) -> bool {
    if shift == 0 {
        return a == b;
    }
    if let Some(plan) = inuit_inaug::scroll() {
        return (plan.axis)(
            a.to_bits() as usize,
            b.to_bits() as usize,
            size.to_bits() as usize,
            shift as isize,
            mask as usize,
        ) == 1;
    }
    let translated = |x: f32, y: f32| x + shift as f32 == y && y - shift as f32 == x;
    translated(a, b) && if mask { a as i32 + shift == b as i32 } else { translated(a + size * 0.5, b + size * 0.5) }
}

// Compare only the draws that can touch this band, in paint order. A fixed
// viewport edge in a row gap cannot affect any pixel inside the draw bounds.
fn draws(records: &[DrawRecord], region: Region) -> impl Iterator<Item = (&DrawRecord, Region, [f64; 4])> {
    let (l, t, _, b) = region;
    records.iter().skip(1).filter_map(move |draw| {
        // Most rows miss this band. Include the rectangle's half-pixel fringe
        // before paying for horizontal clipping and integer bounds.
        let [_, top, _, height] = draw.rect;
        if top - 0.5 >= b as f32 || top + height + 0.5 <= t as f32 {
            return None;
        }
        let (x, y, right, bottom) = bounds(draw, region);
        if x >= right || y >= bottom {
            return None;
        }
        let [cx, cy, cw, ch] = draw.clip;
        let clip = [
            f64::from(cx.max(x as f32)) - f64::from(l),
            f64::from(cy.max(y as f32)) - f64::from(t),
            f64::from((cx + cw).min(right as f32)) - f64::from(l),
            f64::from((cy + ch).min(bottom as f32)) - f64::from(t),
        ];
        Some((draw, (x - l, y - t, right - l, bottom - t), clip))
    })
}

fn matches_band(old: &[DrawRecord], new: &[DrawRecord], dest: Region, dx: i32, dy: i32) -> bool {
    let (l, t, r, b) = dest;
    let mut before = draws(old, (l - dx, t - dy, r - dx, b - dy));
    for (next, area, clip) in draws(new, dest) {
        let Some((prev, old_area, old_clip)) = before.next() else { return false };
        let [x, y, w, h] = prev.rect;
        let mask = prev.operation() == op::BLIT;
        if next.operation() == op::IMAGE
            || area != old_area
            || clip != old_clip
            || prev.op != next.op
            || prev.color != next.color
            || prev.extra != next.extra
            || prev.detail != next.detail
            || prev.border != next.border
            || w != next.rect[2]
            || h != next.rect[3]
            || !axis(x, next.rect[0], w, dx, mask)
            || !axis(y, next.rect[1], h, dy, mask)
        {
            return false;
        }
    }
    before.next().is_none()
}

fn reusable_region(
    old: &[DrawRecord],
    clips: &[DrawRecord],
    dx: i32,
    dy: i32,
    width: i32,
    height: i32,
) -> Option<Region> {
    let (mut l, mut t, mut r, mut b) = (0, 0, width, height);
    for (prev, clip) in old.iter().zip(clips) {
        // A row's own corners travel with its pixels. Whole dimensions and
        // half-pixel origins and radii keep the arc centres exact.
        if prev != clip {
            if prev.extra != clip.extra || prev.clip != clip.clip || prev.rect[2..] != clip.rect[2..] {
                return None;
            }
            let moves = if let Some(plan) = inuit_inaug::scroll() {
                plan.moving_clip(&prev.rect, &clip.rect, &clip.clip, dx, dy)
            } else {
                let whole = |x: f32| x.abs() <= 4194304. && x == x as i32 as f32;
                let half = |x: f32| x.abs() <= 4194304. && x * 2. == (x * 2.) as i32 as f32;
                let [x, y, w, h] = clip.rect;
                whole(w) && whole(h) && clip.clip.into_iter().all(half)
                    && [(prev.rect[0], x, dx), (prev.rect[1], y, dy)].into_iter().all(|(a, b, d)| {
                        half(a) && half(b) && (b * 2.) as i32 - (a * 2.) as i32 == d * 2
                    })
            };
            if !moves { return None; }
            continue;
        }
        // On a stationary axis keep the edges only if opposite corners match.
        if let Some(native) = inuit_inaug::viewport() {
            [l, t, r, b] = native.scroll_interior(clip.rect, clip.clip, [dx, dy], [l, t, r, b])?;
            continue;
        }
        let [tl, tr, br, bl] = clip.clip;
        let [x, y, w, h] = clip.rect;
        let limit = w.min(h) * 0.5;
        let rows = dy != 0 || tl != tr || bl != br;
        let columns = dx != 0 || tl != bl || tr != br;
        // Insetting both axes by 30% of the radius keeps each corner inside
        // its arc: the squared distance is at most 2 × (0.7r)² = 0.98r².
        let inset = |radius: f32| radius.min(limit) * if rows && columns { 0.3 } else { 1. };
        if rows {
            t = t.max(ceil(y + inset(tl.max(tr))) as i32);
            b = b.min(floor(y + h - inset(bl.max(br))) as i32);
        }
        if columns {
            l = l.max(ceil(x + inset(tl.max(bl))) as i32);
            r = r.min(floor(x + w - inset(tr.max(br))) as i32);
        }
    }
    if l >= r || t >= b {
        return None;
    }
    let (l, t, r, b) = (l + dx.max(0), t + dy.max(0), r + dx.min(0), b + dy.min(0));
    (l < r && t < b).then_some((l, t, r, b))
}

fn scroll(
    old: &[DrawRecord],
    new: (&[DrawRecord], &[DrawRecord]),
    pages: &impl PageSource,
    target: &mut Target<'_>,
    [dx, dy]: [i32; 2],
    (l, t, r, b): Region,
    offset: i32,
) -> ScrollWork {
    let (w, h) = (target.width as i32, target.height as i32);
    let reverse = dy > 0;
    let (mut cursor, limit) = if reverse { (b, t) } else { (t, b) };
    let mut work = ScrollWork::default();
    while cursor != limit {
        let end = if let Some(plan) = inuit_inaug::scroll() {
            (plan.band)(cursor as isize, limit as isize, offset as isize, reverse as usize) as i32
        } else if reverse {
            (cursor - 1 - ((cursor - 1 - offset) & 127)).max(limit)
        } else {
            (cursor + 128 - ((cursor - offset) & 127)).min(limit)
        };
        let (top, bottom) = (cursor.min(end), cursor.max(end));
        let band = (l, top, r, bottom);
        if matches_band(old, new.0, band, dx, dy) {
            let bytes = (r - l) as usize * 4;
            if bytes == target.stride {
                let src = (top - dy) as usize * bytes;
                let end = (bottom - dy) as usize * bytes;
                target.pixels.copy_within(src..end, top as usize * bytes);
            } else {
                for i in 0..bottom - top {
                    let y = if reverse { bottom - 1 - i } else { top + i };
                    let src = (y - dy) as usize * target.stride + (l - dx) as usize * 4;
                    let dst = y as usize * target.stride + l as usize * 4;
                    target.pixels.copy_within(src..src + bytes, dst);
                }
            }
            work.copied += (r - l) as u64 * (bottom - top) as u64;
            work.bands_reused += 1;
        } else {
            paint_region(new, pages, target, band, &mut []);
        }
        cursor = end;
    }
    // The exposed strips can still contain sources until the last band moves.
    for strip in [(0, 0, w, t), (0, b, w, h), (0, t, l, b), (r, t, w, b)] {
        if strip.0 < strip.2 && strip.1 < strip.3 {
            paint_region(new, pages, target, strip, &mut []);
        }
    }
    work.repainted = w as u64 * h as u64 - work.copied;
    work
}
