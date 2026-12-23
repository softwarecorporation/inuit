//! Remove draws that a later solid rectangle overwrites on every backend.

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

/// Removes from `records` the draws that a later solid rectangle overwrites,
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
    // A fill starting below or to the right of all earlier origins cannot
    // contain a draw. Both vertical and horizontal stacks can skip the scan.
    const HIDDEN: u32 = 1 << 31;
    let mut lowest_top = f32::NEG_INFINITY;
    let mut rightmost_left = f32::NEG_INFINITY;
    let mut changed = false;
    for i in 0..records.len() {
        let (earlier, rest) = records.split_at_mut(i);
        let Some(cover) = rest.first() else { break };
        let [left, top, ..] = cover.rect;
        if top <= lowest_top && left <= rightmost_left && solid(cover) {
            for draw in earlier {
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
