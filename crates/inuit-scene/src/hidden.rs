//! Remove draws that later solid rectangles overwrite on every backend.

use super::{DrawRecord, alpha, op};

// Fractional edges can blend with the record below. Keep the coordinates
// small enough that the distance calculation represents half pixels exactly.
fn solid(record: &DrawRecord) -> bool {
    record.op == op::RECT
        && alpha(record.color) == 255
        && record.border == 0.0
        && record.detail == [0.0; 4]
        && record
            .rect
            .iter()
            .all(|&v| v.abs() <= 1_048_576.0 && v == v as i32 as f32)
}

fn contains([x, y, w, h]: [f32; 4], [a, b, width, height]: [f32; 4]) -> bool {
    x <= a && y <= b && x + w >= a + width && y + h >= b + height
}

// Join only the strip along the shared edge. Beyond either end of the
// seam, one panel can leave part of a crossing draw visible.
fn joined(a: &DrawRecord, b: &DrawRecord) -> Option<[f32; 4]> {
    let [x, y, w, h] = a.rect;
    let [u, v, s, t] = b.rect;
    if !solid(a) || !solid(b) || !contains(a.clip, a.rect) || !contains(b.clip, b.rect)
        || w <= 0. || h <= 0. || s <= 0. || t <= 0.
    {
        return None;
    }
    if x + w == u || u + s == x {
        let top = y.max(v);
        let bottom = (y + h).min(v + t);
        (top < bottom).then_some([x.min(u), top, w + s, bottom - top])
    } else if y + h == v || v + t == y {
        let left = x.max(u);
        let right = (x + w).min(u + s);
        (left < right).then_some([left, y.min(v), right - left, h + t])
    } else {
        None
    }
}

/// Removes from `records` draws covered by a later solid rectangle or pair,
/// and rewrites each start in `starts` to the place where its run of records
/// begins among the ones that are left. Returns how many records are left,
/// which are the first ones of `records`.
///
/// A solid rectangle is one with a colour that is not transparent, no border
/// and no rounded corner, whose edges lie on whole pixels not far from the
/// origin. A run is the records that one node drew: they are kept together
/// unless every one of them is hidden, and a hidden glyph is taken out on its
/// own, because the layout says how many glyphs a node draws.
pub fn compact(records: &mut [DrawRecord], starts: &mut [usize]) -> usize {
    // A solid child covers its isolated layer, not the draws behind it.
    if records.iter().any(|r| r.operation() == op::BEGIN) {
        return records.len();
    }
    // Trailing text and images cannot hide anything. Keep them in the runs
    // below, but stop measuring bounds at the last possible cover.
    let Some(last) = records.iter().rposition(|r| r.op == op::RECT && alpha(r.color) == 255) else {
        return records.len();
    };
    // A cover must start at or before an earlier origin and reach a far
    // edge on each axis. Stacks can skip the scan in either paint order.
    const HIDDEN: u32 = 1 << 31;
    let mut lowest_top = f32::NEG_INFINITY;
    let mut rightmost_left = f32::NEG_INFINITY;
    let mut earliest_right = f32::INFINITY;
    let mut earliest_bottom = f32::INFINITY;
    let mut changed = false;
    let mut first = 0;
    let mut previous = 0;
    for i in 0..=last {
        let (earlier, rest) = records.split_at_mut(i);
        let Some(cover) = rest.first() else { break };
        let [left, top, width, height] = cover.rect;
        let right = left + width;
        let bottom = top + height;
        if top <= lowest_top && left <= rightmost_left
            && right >= earliest_right && bottom >= earliest_bottom && solid(cover)
        {
            // Marks last until the run pass, even on draws it will keep.
            while earlier.get(first).is_some_and(|draw| draw.op & HIDDEN != 0) {
                first += 1;
            }
            // A narrower search cannot mark anything new before the last
            // cover we searched. The cover itself still needs testing.
            let start = if previous > first && let Some(prior) = earlier.get(previous)
                && contains(prior.rect, cover.rect) && contains(prior.clip, cover.clip)
            {
                previous
            } else {
                first
            };
            previous = i;
            for draw in earlier.iter_mut().skip(start) {
                if matches!(draw.op, op::RECT | op::BLIT | op::IMAGE | op::EFFECT)
                    && contains(cover.rect, draw.rect)
                    && contains(cover.clip, draw.rect)
                {
                    draw.op |= HIDDEN;
                    changed = true;
                }
            }
        }
        lowest_top = lowest_top.max(top);
        rightmost_left = rightmost_left.max(left);
        earliest_right = earliest_right.min(right);
        earliest_bottom = earliest_bottom.min(bottom);
    }
    // Bound the extra work to one pair and the preceding 64 draws. Leave
    // both panels in paint order, even when their colours differ.
    if let [earlier @ .., a, b] = records.split_at_mut(last + 1).0
        && !earlier.is_empty() && let Some(area) = joined(a, b)
    {
        for draw in earlier.iter_mut().rev().take(64) {
            if matches!(draw.op, op::RECT | op::BLIT | op::IMAGE | op::EFFECT) && contains(area, draw.rect) {
                draw.op |= HIDDEN;
                changed = true;
            }
        }
    }
    if !changed {
        return records.len();
    }

    // The layout gives the glyph count, so the cache can recognise missing
    // blits. Keep other records together unless the whole run disappears.
    let mut starts = starts.iter_mut().peekable();
    let mut kept = 0;
    let mut from = 0;
    while from < records.len() || starts.peek().is_some() {
        let end = if let Some(start) = starts.next() {
            *start = kept;
            starts.peek().map_or(records.len(), |next| **next)
        } else {
            from + 1
        };
        let run = records.get(from..end).expect("runs are in draw order");
        if run.iter().any(|r| r.op & HIDDEN == 0) {
            for i in from..end {
                let mut draw = *records.get(i).expect("record in run");
                if draw.op == (HIDDEN | op::BLIT) {
                    continue;
                }
                draw.op &= !HIDDEN;
                *records.get_mut(kept).expect("compaction only moves left") = draw;
                kept += 1;
            }
        }
        from = end;
    }
    kept
}
