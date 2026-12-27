use super::{DrawRecord, Layout, Rect, Screen, bounds, clip_radii, inside_rounded, mesh, round};
use inuit_core::math::floor;

/// Affine map, stored by rows. A group carries the absolute screen-to-local map.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Map {
    pub linear: [f32; 4],
    pub offset: [f32; 2],
}

impl Default for Map {
    fn default() -> Self {
        Self {
            linear: [1., 0., 0., 1.],
            offset: [0.; 2],
        }
    }
}

impl Map {
    pub fn from_begin(r: &DrawRecord) -> Self {
        Self {
            linear: r.rect,
            offset: [r.detail[0], r.detail[1]],
        }
    }

    pub fn point(self, x: f32, y: f32) -> [f32; 2] {
        let [a, b, c, d] = self.linear;
        [
            a * x + b * y + self.offset[0],
            c * x + d * y + self.offset[1],
        ]
    }

    pub fn inverse(self) -> Option<Self> {
        let [a, b, c, d] = self.linear;
        let det = a * d - b * c;
        if det == 0. || !det.is_finite() {
            return None;
        }
        let mut map = Self {
            linear: [d / det, -b / det, -c / det, a / det],
            offset: [0.; 2],
        };
        map.offset = map.point(-self.offset[0], -self.offset[1]);
        map.linear
            .iter()
            .chain(&map.offset)
            .all(|v| v.is_finite())
            .then_some(map)
    }

    fn after(self, inner: Self) -> Self {
        let [a, b, c, d] = self.linear;
        let [e, f, g, h] = inner.linear;
        Self {
            linear: [a * e + b * g, a * f + b * h, c * e + d * g, c * f + d * h],
            offset: self.point(inner.offset[0], inner.offset[1]),
        }
    }

    pub fn bounds(self, r: Rect) -> Rect {
        let [mut x, mut y] = self.point(r.x, r.y);
        let (mut right, mut bottom) = (x, y);
        for [px, py] in [[r.right(), r.y], [r.x, r.bottom()], [r.right(), r.bottom()]] {
            let [u, v] = self.point(px, py);
            x = x.min(u);
            y = y.min(v);
            right = right.max(u);
            bottom = bottom.max(v);
        }
        Rect::new(x, y, right - x, bottom - y)
    }
}

// Reduce to ±45 degrees before evaluating the series. The first omitted
// terms are below 3e-9, and multiples of a quarter turn have exact axes.
fn sin_cos(degrees: f32) -> (f32, f32) {
    let angle = degrees % 360.;
    let quadrant = round(angle / 90.);
    let x = (angle - quadrant * 90.).to_radians();
    let z = -x * x;
    let s = x * (1. + z / 6. * (1. + z / 20. * (1. + z / 42. * (1. + z / 72.))));
    let c = 1. + z / 2. * (1. + z / 12. * (1. + z / 30. * (1. + z / 56. * (1. + z / 90.))));
    match quadrant as i32 & 3 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// Even cancelling transforms can leave intervening clips in another space.
pub fn transformed(screen: &Screen<'_>, mut index: usize) -> bool {
    while let Some(node) = screen.nodes.get(index) {
        if node.style.transformed() {
            return true;
        }
        if node.parent as usize == index {
            break;
        }
        index = node.parent as usize;
    }
    false
}

pub fn mapping(screen: &Screen<'_>, layout: &Layout<'_>, index: usize) -> Option<Map> {
    Some(map_with_pivot(screen, layout, index, None)?.0)
}

// A point shared by all transform origins is fixed exactly. Expanding the
// offsets into a matrix can move that point across a half-open edge.
fn map_with_pivot(
    screen: &Screen<'_>, layout: &Layout<'_>, mut index: usize, mut pivot: Option<[f32; 2]>,
) -> Option<(Map, Option<[f32; 2]>)> {
    let mut map = Map::default();
    while let Some(node) = screen.nodes.get(index) {
        let style = &node.style;
        if style.transformed() {
            let [sx, sy] = style.scale;
            if sx == 0. || sy == 0. {
                return None;
            }
            let r = layout.nodes.get(index)?.rect;
            let x = r.x + r.w * style.origin[0];
            let y = r.y + r.h * style.origin[1];
            pivot = pivot.filter(|p| *p == [x, y]);
            let (sin, cos) = sin_cos(style.rotate);
            let mut local = Map {
                linear: [cos / sx, sin / sx, -sin / sy, cos / sy],
                offset: [0.; 2],
            };
            let [u, v] = local.point(x, y);
            local.offset = [x - u, y - v];
            map = map.after(local);
        }
        if node.parent as usize == index {
            break;
        }
        index = node.parent as usize;
    }
    map.inverse().map(|_| (map, pivot))
}

fn pointer(
    screen: &Screen<'_>, layout: &Layout<'_>, index: usize, x: f32, y: f32,
) -> Option<(Map, [f32; 2])> {
    let (map, pivot) = map_with_pivot(screen, layout, index, Some([x, y]))?;
    Some((map, pivot.unwrap_or_else(|| map.point(x, y))))
}

// A direction enters every touching edge iff their inward normals fit in
// an open semicircle. Keep just the extremes of the shortest enclosing arc.
#[derive(Default)]
struct Inward {
    ends: Option<([f32; 2], [f32; 2])>,
}

impl Inward {
    fn add(&mut self, n: [f32; 2]) -> bool {
        let Some((lo, hi)) = &mut self.ends else {
            self.ends = Some((n, n));
            return true;
        };
        // Each product of two f32 components is exact in f64.
        let cross = |a: [f32; 2], b: [f32; 2]| a[0] as f64 * b[1] as f64 - a[1] as f64 * b[0] as f64;
        let (left, right) = (cross(*lo, n), cross(n, *hi));
        if left < 0. {
            if right <= 0. { return false; }
            *lo = n;
        } else if right < 0. {
            if left == 0. { return false; }
            *hi = n;
        } else if left == 0. && right == 0. {
            return cross(*lo, [-n[1], n[0]]) > 0.;
        }
        true
    }
}

/// The frontmost node under a device-pixel point, after transforms and clips.
pub fn hit(screen: &Screen<'_>, layout: &Layout<'_>, x: f32, y: f32) -> Option<u32> {
    if !Rect::new(0., 0., layout.width, layout.height).contains(x, y) { return None; }
    let mut object = None;
    let mut is_object = mesh::object_filter(screen);
    let index = layout.topmost(|i| {
        let Some(node) = screen.nodes.get(i) else { return false };
        if is_object(node) { return false; }
        let Some(laid) = layout.nodes.get(i) else { return false };
        let r = laid.rect;
        if node.is_mesh() {
            // Sample exactly the ray used for painting, including the ancestor clips.
            let Some([u, v]) = local_hit(screen, layout, i, floor(x) + 0.5, floor(y) + 0.5) else { return false };
            let Some(camera) = node.mesh_camera() else { return false };
            let draw = mesh::draw(i, bounds(r), bounds(r), node.style.corner_radius, camera);
            if !inside_rounded(draw.rect, [draw.border; 4], u, v) { return false; }
            object = mesh::sample_faces(&draw, mesh::faces(screen, node), u, v).map(|(id, _)| id);
            return true;
        }
        let mut inward = Inward::default();
        let mut accepts = |index: usize, rect: Rect, radii: Option<[f32; 4]>| {
            let Some((map, [u, v])) = pointer(screen, layout, index, x, y) else { return false };
            if !rect.contains(u, v) { return false; }
            // Rows of the screen-to-local map are the local axes' screen gradients.
            let [a, b, c, d] = map.linear;
            if (u == rect.x && !inward.add([a, b])) || (v == rect.y && !inward.add([c, d])) { return false; }
            let Some(radii) = radii else { return true };
            if !inside_rounded(bounds(rect), radii, u, v) { return false; }
            let (dx, dy, radius) = super::viewport::corner(bounds(rect), radii, u, v);
            radius == 0. || dx * dx + dy * dy != radius * radius
                || inward.add([-dx * a - dy * c, -dx * b - dy * d])
        };
        accepts(i, r, clip_radii(node))
            && clips_accept(screen, layout, i, &mut accepts).is_some()
            && (x != 0. || inward.add([1., 0.])) && (y != 0. || inward.add([0., 1.]))
    })?;
    Some(object.unwrap_or(index as u32))
}

/// Resolve a link on the node returned by `hit`. Add the origin before
/// comparing so adjoining fractional edges round as they do in the painter.
pub fn link_at<'a>(screen: &Screen<'a>, layout: &Layout<'_>, hit: u32, x: f32, y: f32) -> Option<&'a inuit_core::tree::Link<'a>> {
    let index = hit as usize;
    let node = screen.node(hit)?;
    if node.inline.is_empty() || disabled(screen, hit) { return None; }
    let (_, [x, y]) = pointer(screen, layout, index, x, y)?;
    let laid = layout.nodes.get(index)?;
    let cells = laid.cells();
    let (ox, oy) = laid.text_origin;
    let contains = |c: &inuit_text::Cell| ox + c.left <= x && x < ox + c.right && oy + c.top <= y && y < oy + c.bottom;
    let index = if let Some(native) = inuit_inaug::viewport() {
        native.cell_at(cells, laid.text_origin, [x, y])?
    } else {
        cells.iter().position(contains)?
    };
    let mut cell = &cells[index];
    // SingleFace keeps source order for painting. Overlapping links in a
    // mirrored group prefer the last run, but digits within it read forward.
    if cell.level != 0 && !laid.plain_cells.is_empty() && node.inline.iter().any(|s| s.letter_spacing < 0.) {
        let group = &cells[index..];
        let len = group.iter().take_while(|c| c.level != 0 && c.top == cell.top).count();
        for run in group[..len].chunk_by(|a, b| a.level == 2 && b.level == 2).rev() {
            if let Some(hit) = run.iter().find(|c| contains(c)) {
                cell = hit;
                break;
            }
        }
    }
    node.inline.get(cell.span)?.link
}

/// True if this node or any enclosing group is disabled.
pub fn disabled(screen: &Screen<'_>, mut id: u32) -> bool {
    while let Some(node) = screen.node(id) {
        if node.disabled { return true; }
        if node.parent == id { break; }
        id = node.parent;
    }
    false
}

/// Return the local pointer only when all enclosing clips admit it.
pub fn local_hit(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    index: usize,
    x: f32,
    y: f32,
) -> Option<[f32; 2]> {
    if screen.nodes.get(index)?.is_mesh() {
        // Mesh rays use the painter's pixel-centre mapping.
        inside_ancestors(screen, layout, index, x, y)?;
        return Some(mapping(screen, layout, index)?.point(x, y));
    }
    clips_accept(screen, layout, index, |parent, rect, radii| {
        let Some((_, [u, v])) = pointer(screen, layout, parent, x, y) else { return false };
        inside_rounded(bounds(rect), radii.unwrap_or_default(), u, v)
    })?;
    Some(pointer(screen, layout, index, x, y)?.1)
}

pub(super) fn inside_ancestors(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    index: usize,
    x: f32,
    y: f32,
) -> Option<()> {
    clips_accept(screen, layout, index, |parent, rect, radii| {
        let Some(map) = mapping(screen, layout, parent) else { return false };
        let [u, v] = map.point(x, y);
        inside_rounded(bounds(rect), radii.unwrap_or_default(), u, v)
    })
}

fn clips_accept(
    screen: &Screen<'_>, layout: &Layout<'_>, index: usize,
    mut accepts: impl FnMut(usize, Rect, Option<[f32; 4]>) -> bool,
) -> Option<()> {
    let mut parent = screen.nodes.get(index)?.parent as usize;
    while let Some(node) = screen.nodes.get(parent) {
        if node.style.clip {
            let r = layout.nodes.get(parent)?.rect;
            if !accepts(parent, r, clip_radii(node)) {
                return None;
            }
        }
        if node.parent as usize == parent {
            break;
        }
        parent = node.parent as usize;
    }
    Some(())
}

/// Project before clipping. Where a clip cuts the result, retain only the
/// pixels whose centres are inside both the transformed box and its clips.
pub fn projected_rect(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    index: usize,
    rect: Rect,
) -> Option<Rect> {
    let map = mapping(screen, layout, index)?;
    let projected = map.inverse()?.bounds(rect);
    let mut bounds = projected.intersect(Rect::new(0., 0., layout.width, layout.height))?;
    let mut parent = screen.nodes.get(index)?.parent as usize;
    let mut simple =
        map.linear[1] == 0. && map.linear[2] == 0. || map.linear[0] == 0. && map.linear[3] == 0.;
    while let Some(node) = screen.nodes.get(parent) {
        if node.style.clip {
            let forward = mapping(screen, layout, parent)?.inverse()?;
            bounds = bounds.intersect(forward.bounds(layout.nodes.get(parent)?.rect))?;
            simple &= forward.linear == Map::default().linear && clip_radii(node).is_none();
        }
        if node.parent as usize == parent {
            break;
        }
        parent = node.parent as usize;
    }
    if simple
        || (bounds == projected
            && [
                [bounds.x, bounds.y],
                [bounds.right(), bounds.y],
                [bounds.x, bounds.bottom()],
                [bounds.right(), bounds.bottom()],
            ]
            .iter()
            .all(|&[x, y]| inside_ancestors(screen, layout, index, x, y).is_some()))
    {
        return Some(bounds);
    }
    let (mut l, mut t, mut r, mut b) = (u32::MAX, u32::MAX, 0, 0);
    for y in bounds.y as u32..inuit_core::math::ceil(bounds.bottom()) as u32 {
        let mut row = bounds.x as u32..inuit_core::math::ceil(bounds.right()) as u32;
        let inside = |&x: &u32| {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let [u, v] = map.point(px, py);
            rect.contains(u, v) && inside_ancestors(screen, layout, index, px, py).is_some()
        };
        if let Some(x) = row.find(inside) {
            l = l.min(x);
            t = t.min(y);
            r = r.max(row.rfind(inside).unwrap_or(x) + 1);
            b = y + 1;
        }
    }
    (l < r).then(|| Rect::new(l as f32, t as f32, (r - l) as f32, (b - t) as f32))
}
