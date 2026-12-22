//! Optional guest queries. Neither changes focus or dispatches events.
use super::{INVALID, OK, RenderReport, RenderRequest, no_room, with_layout};
use inuit_core::{
    Node, Role, Screen,
    math::{Rect, ceil},
    scratch::{Full, Scratch},
};
use inuit_layout::Layout;
use inuit_scene::{clip_radii, inside_rounded};

pub const CONTROL_VERSION: u32 = 1;

#[repr(C)]
#[derive(Default)]
pub struct ControlExport {
    pub size: u32,
    pub version: u32,
    pub code: u32,
    pub node: u32,
    pub needed: u32,
    pub records: u32,
    pub record_offset: u32,
    pub record_size: u32,
    pub text_offset: u32,
    pub text_len: u32,
    pub used: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ControlRecord {
    pub version: u32,
    pub id: u32,
    pub path_offset: u32,
    pub path_len: u32,
    pub key_offset: u32,
    pub key_len: u32,
    pub role: u32,
    pub name_offset: u32,
    pub name_len: u32,
    pub flags: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action_offset: u32,
    pub action_len: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct FocusReport {
    pub code: u32,
    pub node: u32,
    pub needed: u32,
    pub handled: u32,
    pub id: u32,
}

// Siblings occupy consecutive slots. Climb the parent links instead of
// keeping a stack of ancestors on the guest's stack or in scratch.
fn subtree<'a>(screen: &'a Screen<'_>, root: u32) -> impl Iterator<Item = (u32, &'a Node<'a>)> {
    let nodes = screen.nodes;
    core::iter::successors(
        nodes.get(root as usize).map(|n| (root, n)),
        move |&(mut id, node)| {
            if let Some(first) = node.children().next() {
                return Some((first, nodes.get(first as usize)?));
            }
            while id != root {
                let parent = nodes.get(id as usize)?.parent;
                if id + 1 < nodes.get(parent as usize)?.children().end {
                    return Some((id + 1, nodes.get((id + 1) as usize)?));
                }
                id = parent;
            }
            None
        },
    )
}

fn visible_bounds(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    parent: u32,
    rect: Rect,
    viewport: Rect,
) -> Option<Rect> {
    let clips = core::iter::successors(Some(parent), |&id| {
        let next = screen.nodes.get(id as usize)?.parent;
        (next != id).then_some(next)
    })
    .filter_map(|id| {
        let radii = clip_radii(screen.nodes.get(id as usize)?)?;
        Some((layout.nodes[id as usize].rect, radii))
    });
    if clips.clone().next().is_none() {
        return Some(rect);
    }

    // Each rounded clip admits one span per row. Intersect the spans before
    // taking bounds: the bounding boxes alone can overlap in an empty corner.
    let edge = |v: f32| ceil(v - 0.5) as u32;
    let x0 = edge(rect.x);
    let x1 = edge(rect.right()).min(viewport.w as u32);
    let y0 = edge(rect.y);
    let y1 = edge(rect.bottom()).min(viewport.h as u32);
    let (mut left, mut right, mut top, mut bottom) = (x1, x0, y1, y0);
    for y in y0..y1 {
        let (mut start, mut end) = (x0, x1);
        for (r, radii) in clips.clone() {
            if start >= end {
                break;
            }
            let inside = |x: u32| {
                inside_rounded([r.x, r.y, r.w, r.h], radii, x as f32 + 0.5, y as f32 + 0.5)
            };
            // Membership is monotone on either side of the clip's midpoint.
            let split = edge(r.x + r.w * 0.5).clamp(start, end);
            let mut hi = split;
            while start < hi {
                let mid = start + (hi - start) / 2;
                if inside(mid) { hi = mid } else { start = mid + 1 }
            }
            let mut lo = split;
            while lo < end {
                let mid = lo + (end - lo) / 2;
                if inside(mid) { lo = mid + 1 } else { end = mid }
            }
        }
        if start < end {
            left = left.min(start);
            right = right.max(end);
            top = top.min(y);
            bottom = y + 1;
        }
    }
    (left < right).then(|| {
        Rect::new(left as f32, top as f32, (right - left) as f32, (bottom - top) as f32)
    })
}

fn controls<'a>(
    request: &RenderRequest,
    screen: &'a Screen<'_>,
    layout: &Layout<'_>,
    scope: u32,
) -> impl Iterator<Item = (u32, &'a Node<'a>, Option<Rect>)> {
    let viewport = Rect::new(0.0, 0.0, request.width * request.scale, request.height * request.scale);
    subtree(screen, scope).filter_map(move |(id, node)| {
        if !matches!(node.role, Role::Button | Role::Input) {
            return None;
        }
        let placed = layout.nodes.get(id as usize)?;
        if inuit_scene::transformed(screen, id as usize) {
            let rect = inuit_scene::projected_rect(screen, layout, id as usize, placed.rect);
            return Some((id, node, rect));
        }
        let rect = placed
            .rect
            .intersect(placed.clip.unwrap_or(viewport))
            .and_then(|r| r.intersect(viewport))
            .and_then(|r| visible_bounds(screen, layout, node.parent, r, viewport));
        Some((id, node, rect))
    })
}

fn write_name(
    screen: &Screen<'_>,
    id: u32,
    node: &Node<'_>,
    scratch: &mut Scratch<'_>,
) -> Result<(), Full> {
    if !node.name.is_empty() {
        scratch.put_str(node.name)?;
        return Ok(());
    }
    let start = scratch.used();
    for (_, child) in subtree(screen, id) {
        if child.role == Role::Text && !child.text.trim().is_empty() {
            if scratch.used() != start {
                scratch.put_str(" ")?;
            }
            scratch.put_str(child.text.trim())?;
        }
    }
    if scratch.used() == start {
        scratch.put_str(node.key)?;
    }
    Ok(())
}

/// Whether a control stands inside a box that is disabled, counting the boxes
/// above it up to the root, as a tap and a press by path refuse it on a host.
fn boxed(screen: &Screen<'_>, mut above: u32) -> bool {
    loop {
        let Some(node) = screen.nodes.get(above as usize) else { return false };
        if node.disabled {
            return true;
        }
        if node.parent == above {
            return false;
        }
        above = node.parent;
    }
}

fn export(
    request: &RenderRequest,
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    scratch: &mut Scratch<'_>,
    focused: u32,
    out: &mut ControlExport,
) -> Result<(), Full> {
    let count = controls(request, screen, layout, 0).count();
    let records = scratch.filled(count, ControlRecord::default())?;
    out.text_offset = scratch.used() as u32;
    out.record_offset = out.text_offset - count as u32 * out.record_size;
    for (record, (id, node, rect)) in records.iter_mut().zip(controls(request, screen, layout, 0)) {
        let path_offset = scratch.used() as u32 - out.text_offset;
        scratch.put_str(node.path)?;
        let key_offset = scratch.used() as u32 - out.text_offset;
        scratch.put_str(node.key)?;
        let name_offset = scratch.used() as u32 - out.text_offset;
        write_name(screen, id, node, scratch)?;
        let action_offset = scratch.used() as u32 - out.text_offset;
        let disabled = node.disabled || boxed(screen, node.parent);
        let action = if disabled { "" } else { node.event };
        scratch.put_str(action)?;
        let flags = (id == focused) as u32
            | (disabled as u32) << 1
            | (node.pressed as u32) << 2
            | (rect.is_some() as u32) << 3;
        let Rect { x, y, w, h } = rect.unwrap_or(Rect::ZERO);
        *record = ControlRecord {
            version: CONTROL_VERSION,
            id,
            path_offset,
            path_len: node.path.len() as u32,
            key_offset,
            key_len: node.key.len() as u32,
            role: if node.role == Role::Button { 1 } else { 2 },
            name_offset,
            name_len: action_offset - name_offset,
            flags,
            x,
            y,
            w,
            h,
            action_offset,
            action_len: action.len() as u32,
        };
    }
    out.records = count as u32;
    out.used = scratch.used() as u32;
    out.text_len = out.used - out.text_offset;
    Ok(())
}

/// Describe buttons and inputs in document order, marking `focused` (zero for none).
/// # Safety
/// As for `inuit_export_scene`: the inputs must be readable for their stated
/// lengths. Scratch and `out` must be exclusively writable and disjoint.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_controls(
    request: *const RenderRequest,
    out: *mut ControlExport,
    focused: u32,
) -> u32 {
    // SAFETY: the caller guarantees validity for non-null pointers.
    let (Some(request), Some(out)) = (unsafe { request.as_ref() }, unsafe { out.as_mut() }) else {
        return INVALID;
    };
    *out = ControlExport {
        size: size_of::<ControlExport>() as u32,
        version: CONTROL_VERSION,
        record_size: size_of::<ControlRecord>() as u32,
        ..Default::default()
    };
    let mut report = RenderReport::default();
    out.code = with_layout(
        request,
        &mut report,
        |scratch, screen, layout, _, report| {
            export(request, screen, layout, scratch, focused, out)
                .map_err(|full| no_room(full, report))
        },
    )
    .err()
    .unwrap_or(OK);
    out.node = report.node;
    out.needed = report.needed;
    out.code
}

/// Find the next (0) or previous (1) visible enabled control without wrapping.
/// # Safety
/// Same buffer and pointer requirements as [`inuit_controls`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_focus_next(
    request: *const RenderRequest,
    out: *mut FocusReport,
    current: u32,
    direction: u32,
    scope: u32,
) -> u32 {
    // SAFETY: the caller guarantees validity for non-null pointers.
    let (Some(request), Some(out)) = (unsafe { request.as_ref() }, unsafe { out.as_mut() }) else {
        return INVALID;
    };
    *out = FocusReport::default();
    if direction > 1 {
        out.code = INVALID;
        return INVALID;
    }
    let mut report = RenderReport::default();
    let result = with_layout(request, &mut report, |_, screen, layout, _, _| {
        if scope as usize >= screen.nodes.len() {
            return Err(INVALID);
        }
        let mut previous = 0;
        let mut seen = current == 0;
        for (id, node, rect) in controls(request, screen, layout, scope) {
            if id == current {
                if direction == 1 {
                    return Ok(previous);
                }
                seen = true;
            } else if !node.disabled && !boxed(screen, node.parent) && rect.is_some() {
                if direction == 0 && seen {
                    return Ok(id);
                }
                previous = id;
            }
        }
        Ok(if direction == 1 && current == 0 {
            previous
        } else {
            0
        })
    });
    match result {
        Ok(id) => {
            out.id = id;
            out.handled = (id != 0) as u32;
        }
        Err(code) => out.code = code,
    }
    out.node = report.node;
    out.needed = report.needed;
    out.code
}
