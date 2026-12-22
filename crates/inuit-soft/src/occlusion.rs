//! Subtract one opaque interior from a draw without splitting its geometry.

use super::{DrawRecord, Region, alpha, bounds, ceil, edge, floor, inside, op};

pub(super) fn visible(record: &DrawRecord, later: &[DrawRecord], clip: Region, mut paint: impl FnMut(Region)) {
    // For small draws the search can cost more than the pixels it saves.
    let [rx, ry, rw, rh] = record.rect;
    if rw * rh < 256. {
        return paint(clip);
    }
    // Bound both the search through long glyph runs and the number of pieces.
    // A group has its own input pixels, including the halo read by a blur.
    for cover in later.iter().take(8) {
        if matches!(cover.operation(), op::BEGIN | op::END) {
            break;
        }
        // Comparing the whole op excludes records with a rounded clip chain.
        if cover.op != op::RECT || alpha(cover.color) != 255 || cover.border != 0. || cover.detail != [0.; 4] {
            continue;
        }
        let [x, y, w, h] = cover.rect;
        if x >= rx + rw || y >= ry + rh || x + w <= rx || y + h <= ry {
            continue;
        }
        let (l, t, r, b) = bounds(record, clip);
        let [cx, cy, cw, ch] = cover.clip;
        let left = l.max(ceil(x.max(cx)) as i32);
        let top = t.max(ceil(y.max(cy)) as i32);
        let right = r.min(floor((x + w).min(cx + cw)) as i32);
        let bottom = b.min(floor((y + h).min(cy + ch)) as i32);
        if left >= right || top >= bottom {
            continue;
        }
        // Check the extreme samples with the painter's arithmetic. For square
        // corners the horizontal and vertical distances peak at either end.
        let solid = |px: i32, py: i32| {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            inside(cover, &[], x, y) && edge(x, y, cover.rect, cover.detail, 0.) == 255
        };
        if !solid(left, top) || !solid(right - 1, bottom - 1) {
            continue;
        }
        if t < top {
            paint((l, t, r, top));
        }
        if l < left {
            paint((l, top, left, bottom));
        }
        if right < r {
            paint((right, top, r, bottom));
        }
        if bottom < b {
            paint((l, bottom, r, b));
        }
        return;
    }
    paint(clip);
}

#[test]
fn only_whole_pixels_inside_both_edges_are_skipped() {
    // Exactly 256 pixels of translucent ink must still take the split path.
    let screen = [0., 0., 16., 16.];
    let base = DrawRecord::fill(screen, screen, 0x3388_9980);
    let cover = DrawRecord::fill([2.25, 1., 12.5, 13.75], [0., 3.5, 13.75, 12.], 0xffff_ffff);
    let mut pieces = Vec::new();
    visible(&base, &[cover], (0, 0, 16, 16), |part| pieces.push(part));
    assert_eq!(pieces, [(0, 0, 16, 4), (0, 4, 3, 14), (13, 4, 16, 14), (0, 14, 16, 16)]);
}
