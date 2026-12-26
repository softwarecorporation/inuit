//! Local perspective sampling shared by painting, targeting and readers.

use super::{DrawRecord, Layout, Map, Node, Rect, Screen, bounds, mapping, op, projected_rect, transform, viewport};
use core::borrow::Borrow;
use inuit_core::{math::ceil, tree::MAX_TRIANGLES};

mod raster;
pub use raster::pixels;

/// A mesh is a single draw in the parent's paint order. Hit testing also
/// works before a scene exists, so both paths read the same ordered faces.
pub(super) fn faces<'a>(screen: &'a Screen<'_>, node: &Node<'_>) -> impl Iterator<Item = DrawRecord> + 'a {
    node.children().flat_map(move |id| {
        let object = screen.node(id).expect("validated mesh child");
        object.triangles().map(move |[ax, ay, az, bx, by, bz, cx, cy, cz]| DrawRecord {
            op: op::TRIANGLE, color: object.style.background.expect("opaque mesh object"),
            rect: [ax, ay, az, bx], clip: [by, bz, cx, cy],
            detail: [cz, f32::from_bits(id), 0., 0.], extra: 1, border: 0.,
        })
    })
}

pub(super) fn draw(index: usize, rect: [f32; 4], clip: [f32; 4], radius: f32, [focal, near, far]: [f32; 3]) -> DrawRecord {
    DrawRecord {
        op: op::MESH, color: index as u32, rect, clip,
        detail: [focal, near, far, 0.], extra: 1, border: radius,
    }
}

fn cross([x, y, z]: [f32; 3], [a, b, c]: [f32; 3]) -> [f32; 3] {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}

fn dot([x, y, z]: [f32; 3], [a, b, c]: [f32; 3]) -> f32 {
    x * a + y * b + z * c
}

// Lowering guarantees that every child of a mesh is a face owner and no
// other child is. Check the parent once per run of siblings, not every
// class on every ordinary leaf in a 2D scene.
pub(super) fn object_filter(screen: &Screen<'_>) -> impl FnMut(&Node<'_>) -> bool {
    let (mut parent, mut mesh) = (0, false);
    move |node| {
        if node.child_count != 0 || node.classes.is_empty() { return false; }
        if node.parent != parent {
            parent = node.parent;
            mesh = screen.node(parent).is_some_and(Node::is_mesh);
        }
        mesh
    }
}

/// A reader visits the leaf objects of each mesh together. Resolve all their
/// extents in one pass, even before scene construction in the guest. Ordinary
/// nodes return `None`; a covered object has a zero rectangle.
pub fn object_bounds<'a>(screen: &'a Screen<'_>, layout: &'a Layout<'_>) -> impl FnMut(usize) -> Option<Rect> + 'a {
    let mut cached = None;
    let mut is_object = object_filter(screen);
    move |index| {
        let object = screen.nodes.get(index)?;
        if !is_object(object) { return None; }
        let parent = object.parent;
        let mesh = screen.node(parent)?;
        if !matches!(cached, Some((last, _)) if last == parent) {
            let (_, extents) = cached.insert((parent, [[i32::MAX, i32::MAX, 0, 0]; MAX_TRIANGLES]));
            measure(screen, layout, parent as usize, mesh, extents);
        }
        let (_, extents) = cached.as_ref()?;
        let &[l, t, r, b] = extents.get(index.checked_sub(mesh.first_child as usize)?)?;
        Some(if l < r {
            Rect::new(l as f32, t as f32, (r - l) as f32, (b - t) as f32)
        } else { Rect::ZERO })
    }
}

fn measure(screen: &Screen<'_>, layout: &Layout<'_>, index: usize, mesh: &Node<'_>, extents: &mut [[i32; 4]]) {
    let Some(placed) = layout.nodes.get(index) else { return };
    let Some(area) = projected_rect(screen, layout, index, placed.rect) else { return };
    let Some(map) = mapping(screen, layout, index) else { return };
    let Some(camera) = mesh.mesh_camera() else { return };
    let rect = bounds(placed.rect);
    let mut draw = draw(0, rect, rect, mesh.style.corner_radius, camera);
    let mut table = [DrawRecord::end(); MAX_TRIANGLES];
    for (slot, face) in table.iter_mut().zip(faces(screen, mesh)) {
        *slot = face;
        draw.detail[3] += 1.;
    }
    let clipped = layout.nodes.get(mesh.parent as usize).is_some_and(|p| p.clip.is_some());
    let right = (ceil(area.right()) as i32).min(layout.width as i32);
    let bottom = (ceil(area.bottom()) as i32).min(layout.height as i32);
    pixels(&draw, &table, (area.x as i32, area.y as i32, right, bottom), (map != Map::default()).then_some(map),
        |x, y, _, _| !clipped || transform::inside_ancestors(screen, layout, index, x, y).is_some(),
        |x, y, id, _| {
            if let Some([l, t, r, b]) = extents.get_mut((id - mesh.first_child) as usize) {
                *l = (*l).min(x);
                *t = (*t).min(y);
                *r = (*r).max(x + 1);
                *b = (*b).max(y + 1);
            }
        });
}

/// Return the nearest object ID and opaque colour in a validated mesh.
/// The caller applies ancestor clips and supplies the point in local coordinates.
pub fn sample(draw: &DrawRecord, table: &[DrawRecord], x: f32, y: f32) -> Option<(u32, u32)> {
    let faces = table
        .get(draw.color as usize..)?
        .get(..draw.detail[3] as usize)?;
    sample_faces(draw, faces.iter(), x, y)
}

/// Test the faces remaining after conservative culling, in original order.
pub(super) fn sample_faces(
    draw: &DrawRecord,
    faces: impl Iterator<Item = impl Borrow<DrawRecord>>,
    x: f32,
    y: f32,
) -> Option<(u32, u32)> {
    if !viewport::rounded(draw.rect, [draw.border; 4], x, y) {
        return None;
    }
    let [left, top, w, h] = draw.rect;
    let [focal, near, far, _] = draw.detail;
    let dx = 2.0 * (x - (left + w * 0.5));
    let dy = 2.0 * (y - (top + h * 0.5));
    let dz = focal * w.min(h);
    let direction = [dx, dy, dz];
    let mut winner = None;
    let mut best_t = 0.0;
    let mut best_det = 0.0;
    for face in faces {
        let face = face.borrow();
        let [ax, ay, az, bx] = face.rect;
        let [by, bz, cx, cy] = face.clip;
        let [cz, id, _, _] = face.detail;
        // Reconstructing z can round an entire face onto or off a plane.
        // Only a face that straddles a plane needs that ray comparison.
        let low = az.min(bz).min(cz);
        let high = az.max(bz).max(cz);
        if high < near || low > far {
            continue;
        }
        let e = [bx - ax, by - ay, bz - az];
        let f = [cx - ax, cy - ay, cz - az];
        let p = cross(direction, f);
        let det = dot(e, p);
        if det == 0.0 {
            continue;
        }
        let sign = if det < 0.0 { -1.0 } else { 1.0 };
        let det = det.abs();
        let origin = [-ax, -ay, -az];
        let q = cross(origin, e);
        let u = dot(origin, p) * sign;
        let v = dot(direction, q) * sign;
        if u < 0.0 || v < 0.0 || u + v > det {
            continue;
        }
        let t = dot(f, q) * sign;
        let z = t * dz;
        if (low < near && z < near * det) || (high > far && z > far * det) {
            continue;
        }
        // Compare t/det without division. Equal depths keep the earlier face.
        if winner.is_none() || t * best_det < best_t * det {
            winner = Some((id.to_bits(), face.color));
            best_t = t;
            best_det = det;
        }
    }
    winner
}
