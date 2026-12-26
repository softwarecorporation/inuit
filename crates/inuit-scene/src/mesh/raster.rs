//! Conservative projection keeps small faces out of unrelated ray tests.

use super::{DrawRecord, MAX_TRIANGLES, sample_faces};
use crate::Map;
use inuit_core::math::{ceil, floor};

type Bounds = [f32; 4];
const UNBOUNDED: Bounds = [
    f32::NEG_INFINITY,
    f32::NEG_INFINITY,
    f32::INFINITY,
    f32::INFINITY,
];

fn project(draw: &DrawRecord, face: &DrawRecord) -> Bounds {
    let [x, y, width, height] = draw.rect;
    let [focal, near, far, _] = draw.detail;
    let [ax, ay, az, bx] = face.rect;
    let [by, bz, cx, cy] = face.clip;
    let cz = face.detail[0];
    if az.max(bz).max(cz) < near || az.min(bz).min(cz) > far {
        return [0.; 4];
    }
    if az.min(bz).min(cz) < near {
        // Crossing the eye can flip a projected vertex to the opposite side.
        return UNBOUNDED;
    }
    let scale = focal * width.min(height) * 0.5;
    let (mx, my) = (x + width * 0.5, y + height * 0.5);
    let mut bounds = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for (u, v, z) in [(ax, ay, az), (bx, by, bz), (cx, cy, cz)] {
        let k = scale / z;
        let (px, py) = (mx + u * k, my + v * k);
        if !px.is_finite() || !py.is_finite() {
            return UNBOUNDED;
        }
        bounds[0] = bounds[0].min(px);
        bounds[1] = bounds[1].min(py);
        bounds[2] = bounds[2].max(px);
        bounds[3] = bounds[3].max(py);
    }
    let [l, t, r, b] = bounds;
    [floor(l) - 1., floor(t) - 1., ceil(r) + 1., ceil(b) + 1.]
}

// The least significant bit always names the earliest face, including ties.
fn indices(mut mask: u64) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        if mask == 0 { return None; }
        let index = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        Some(index)
    })
}

/// Visit each winning device pixel once. The clip predicate receives the
/// device point and the local point, so readers need no scene clip table.
pub fn pixels(
    draw: &DrawRecord,
    table: &[DrawRecord],
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    map: Option<Map>,
    inside: impl Fn(f32, f32, f32, f32) -> bool,
    mut visit: impl FnMut(i32, i32, u32, u32),
) {
    let Some(faces) = table
        .get(draw.color as usize..)
        .and_then(|s| s.get(..draw.detail[3] as usize))
    else { return };
    let mut storage = [[0.; 4]; MAX_TRIANGLES];
    let Some(bounds) = storage.get_mut(..faces.len()) else { return };
    if let Some(viewport) = inuit_inaug::viewport() {
        // Reuse 576 bytes of vertex storage even for a full mesh.
        let [focal, near, far, _] = draw.detail;
        let mut batch = [[0.; 9]; 16];
        for (chunk, out) in faces.chunks(batch.len()).zip(bounds.chunks_mut(batch.len())) {
            let Some(vertices) = batch.get_mut(..chunk.len()) else { return };
            for (input, face) in vertices.iter_mut().zip(chunk) {
                let [ax, ay, az, bx] = face.rect;
                let [by, bz, cx, cy] = face.clip;
                *input = [ax, ay, az, bx, by, bz, cx, cy, face.detail[0]];
            }
            viewport.project_faces(draw.rect, [focal, near, far], vertices, out);
        }
    } else {
        for (bound, face) in bounds.iter_mut().zip(faces) {
            *bound = project(draw, face);
        }
    }
    let [x, y, w, h] = draw.rect;
    let full = bounds
        .iter()
        .all(|&[l, t, r, b]| l <= x && t <= y && r >= x + w && b >= y + h);
    if full || map.is_some() {
        for py in y0..y1 {
            for px in x0..x1 {
                let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
                let [u, v] = map.map_or([x, y], |map| map.point(x, y));
                if !inside(x, y, u, v) { continue; }
                let hit = if full {
                    sample_faces(draw, faces.iter(), u, v)
                } else {
                    let candidates = faces.iter().zip(bounds.iter()).filter_map(|(face, &[l, t, r, b])| {
                        (u >= l && u < r && v >= t && v < b).then_some(face)
                    });
                    sample_faces(draw, candidates, u, v)
                };
                if let Some((id, color)) = hit { visit(px, py, id, color); }
            }
        }
        return;
    }
    // Rounded bounds change only at whole rows and columns. Reuse the
    // candidate set over that entire rectangle, skipping empty bands.
    let mut top = y0;
    while top < y1 {
        let mut bottom = y1;
        let mut active = 0u64;
        for (i, &[l, t, r, b]) in bounds.iter().enumerate() {
            if b as i32 <= top || r as i32 <= x0 || l as i32 >= x1 { continue; }
            if t as i32 > top {
                bottom = bottom.min(t as i32);
            } else {
                active |= 1 << i;
                bottom = bottom.min(b as i32);
            }
        }
        let mut start = x0;
        while active != 0 && start < x1 {
            let mut end = x1;
            let mut mask = 0u64;
            for i in indices(active) {
                let Some(&[l, _, r, _]) = bounds.get(i) else { return };
                if r as i32 <= start { continue; }
                if l as i32 > start {
                    end = end.min(l as i32);
                } else {
                    mask |= 1 << i;
                    end = end.min(r as i32);
                }
            }
            if mask != 0 {
                for py in top..bottom {
                    let v = py as f32 + 0.5;
                    for px in start..end {
                        let u = px as f32 + 0.5;
                        if !inside(u, v, u, v) { continue; }
                        let candidates = indices(mask).filter_map(|i| faces.get(i));
                        if let Some((id, color)) = sample_faces(draw, candidates, u, v) {
                            visit(px, py, id, color);
                        }
                    }
                }
            }
            start = end;
        }
        top = bottom;
    }
}
