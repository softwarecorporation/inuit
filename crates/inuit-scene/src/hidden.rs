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

pub(super) fn compact(records: &mut [DrawRecord], starts: &mut [usize]) -> usize {
    // Mark in place. Only a solid fill walks its predecessors, so a long
    // run of glyphs without a cover takes a single scan.
    const HIDDEN: u32 = 1 << 31;
    let mut prefix = &mut *records;
    let mut changed = false;
    while let Some((cover, earlier)) = prefix.split_last_mut() {
        if solid(cover) {
            for draw in earlier.iter_mut() {
                if matches!(draw.op, op::RECT | op::BLIT | op::IMAGE)
                    && contains(cover.rect, draw.rect)
                    && contains(cover.clip, draw.rect)
                {
                    draw.op |= HIDDEN;
                    changed = true;
                }
            }
        }
        prefix = earlier;
    }
    if !changed {
        return records.len();
    }

    // A cached run must be complete or empty. Otherwise reusing it after a
    // sheet moves could leave some of a node's glyphs missing forever.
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
        let run = records.get_mut(from..end).expect("runs are in draw order");
        if run.iter().any(|r| r.op & HIDDEN == 0) {
            for draw in run {
                draw.op &= !HIDDEN;
            }
            if kept != from {
                records.copy_within(from..end, kept);
            }
            kept += end - from;
        }
        from = end;
    }
    kept
}
