//! Optional guest queries. None changes focus or dispatches events.
use super::{INVALID, OK, RenderReport, RenderRequest, no_room, with_layout};
use inuit_core::{
    Node, Role, Screen,
    math::{Rect, ceil},
    scratch::{Full, Scratch},
};
use inuit_layout::Layout;
use inuit_scene::{clip_radii, disabled as boxed, inside_rounded};

pub const CONTROL_VERSION: u32 = 1;
pub const CONTROL_VERSION_V2: u32 = 2;
/// A node index cannot reach bit 31 in a u32-sized render arena.
pub const ACCESSIBILITY: u32 = 1 << 31;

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
#[derive(Clone, Copy, Debug, Default)]
pub struct ControlRecordV2 {
    pub base: ControlRecord,
    pub role_offset: u32,
    pub role_len: u32,
    pub form_name_offset: u32,
    pub form_name_len: u32,
    pub input_type_offset: u32,
    pub input_type_len: u32,
    pub value_offset: u32,
    pub value_len: u32,
    pub min_offset: u32,
    pub min_len: u32,
    pub max_offset: u32,
    pub max_len: u32,
    pub step_offset: u32,
    pub step_len: u32,
    pub html_for_offset: u32,
    pub html_for_len: u32,
    pub label_for: u32,
    pub labelled_by: u32,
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
fn subtree<'a>(
    screen: &'a Screen<'_>,
    root: u32,
    prune_controls: bool,
) -> impl Iterator<Item = (u32, &'a Node<'a>)> {
    let nodes = screen.nodes;
    core::iter::successors(
        nodes.get(root as usize).map(|n| (root, n)),
        move |&(mut id, node)| {
            if !(prune_controls && matches!(node.role, Role::Button | Role::Input))
                && let Some(first) = node.children().next()
            {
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
    let (width, height) = (viewport.w as u32, viewport.h as u32);
    let [x0, y0, x1, y1] = inuit_inaug::reader_pixels(
        [rect.x, rect.y, rect.right(), rect.bottom()], [width, height],
    ).unwrap_or_else(|| [
        edge(rect.x), edge(rect.y), edge(rect.right()).min(width), edge(rect.bottom()).min(height),
    ]);
    let (mut left, mut right, mut top, mut bottom) = (x1, x0, y1, y0);
    let native = inuit_inaug::viewport();
    let mut rows = y0..y1;
    // Once both outside rows and the full width are accounted for, no
    // interior pixel can enlarge the bounds, even with overlapping clips.
    'row: while let Some(y) = if top == y1 { rows.next() } else { rows.next_back() } {
        let (mut start, mut end) = (x0, x1);
        for (r, radii) in clips.clone() {
            if start >= end {
                break;
            }
            let bounds = [r.x, r.y, r.w, r.h];
            let cy = y as f32 + 0.5;
            if let Some(native) = native {
                let mut span = [start as usize, end as usize];
                match native.clip_row(bounds, radii, cy, &mut span) {
                    Some(false) => continue 'row,
                    Some(true) => {
                        [start, end] = span.map(|x| x as u32);
                        continue;
                    }
                    None => {}
                }
            }
            let inside = |x: u32| inside_rounded(bounds, radii, x as f32 + 0.5, cy);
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
            bottom = bottom.max(y + 1);
            if top == y1 {
                top = y;
            } else if left == x0 && right == x1 {
                break;
            }
        }
    }
    (left < right).then(|| {
        Rect::new(left as f32, top as f32, (right - left) as f32, (bottom - top) as f32)
    })
}

fn controls<'a>(
    screen: &'a Screen<'_>,
    scope: u32,
    accessibility: bool,
) -> impl Iterator<Item = (u32, &'a Node<'a>)> {
    subtree(screen, scope, accessibility).filter(move |(_, node)| {
        match node.role {
            Role::Button | Role::Input => true,
            Role::Text => accessibility,
            Role::Image => accessibility && !node.name.trim().is_empty(),
            Role::List | Role::ListItem => accessibility && node.semantics.is_some(),
            Role::Group => accessibility && node.semantics.is_some_and(|s| !s.html_for.is_empty() || !s.role.is_empty()),
            _ => false,
        }
    })
}

fn control_bounds(request: &RenderRequest, screen: &Screen<'_>, layout: &Layout<'_>, id: u32, objects: &mut impl FnMut(usize) -> Option<Rect>) -> Option<Rect> {
    if let Some(rect) = objects(id as usize) {
        return (!rect.is_empty()).then_some(rect);
    }
    let placed = layout.nodes.get(id as usize)?;
    if inuit_scene::transformed(screen, id as usize) {
        let bounds = inuit_scene::projected_rect(screen, layout, id as usize, placed.rect)?;
        // A projected pixel scan can include a partial viewport row or column
        // beyond the ABI target. Recompute all four edges without those samples.
        if bounds.right() as u32 > layout.width as u32 || bounds.bottom() as u32 > layout.height as u32 {
            let clipped = Layout {
                width: layout.width as u32 as f32,
                height: layout.height as u32 as f32,
                ..*layout
            };
            return inuit_scene::projected_rect(screen, &clipped, id as usize, placed.rect);
        }
        return Some(bounds);
    }
    let viewport = Rect::new(0.0, 0.0, request.width * request.scale, request.height * request.scale);
    let rect = placed.rect.intersect(placed.clip.unwrap_or(viewport))?.intersect(viewport)?;
    visible_bounds(screen, layout, screen.nodes[id as usize].parent, rect, viewport)
}

fn write_name(
    screen: &Screen<'_>,
    id: u32,
    node: &Node<'_>,
    scratch: &mut Scratch<'_>,
) -> Result<(), Full> {
    if !node.name.is_empty() || matches!(node.role, Role::List | Role::ListItem) {
        scratch.put_str(node.name)?;
        return Ok(());
    }
    let start = scratch.used();
    for (_, child) in subtree(screen, id, false) {
        if matches!(child.role, Role::Text | Role::Image) && !child.name.trim().is_empty() {
            if scratch.used() != start {
                scratch.put_str(" ")?;
            }
            scratch.put_str(child.name.trim())?;
        }
    }
    if scratch.used() == start {
        scratch.put_str(node.key)?;
    }
    Ok(())
}

fn export(
    request: &RenderRequest,
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    scratch: &mut Scratch<'_>,
    focused: u32,
    out: &mut ControlExport,
) -> Result<(), Full> {
    let v2 = out.version == CONTROL_VERSION_V2;
    let entries = || controls(screen, 0, v2);
    let count = entries().count();
    enum Slot<'a> {
        V1(&'a mut ControlRecord),
        V2(&'a mut ControlRecordV2),
    }
    let (legacy, extended): (&mut [ControlRecord], &mut [ControlRecordV2]) = if v2 {
        (&mut [], scratch.filled(count, ControlRecordV2::default())?)
    } else {
        (scratch.filled(count, ControlRecord::default())?, &mut [])
    };
    out.text_offset = scratch.used() as u32;
    out.record_offset = out.text_offset - count as u32 * out.record_size;
    let slots = legacy.iter_mut().map(Slot::V1).chain(extended.iter_mut().map(Slot::V2));
    let mut objects = inuit_scene::mesh::object_bounds(screen, layout);
    for (slot, (id, node)) in slots.zip(entries()) {
        let rect = control_bounds(request, screen, layout, id, &mut objects);
        let path_offset = scratch.used() as u32 - out.text_offset;
        scratch.put_str(node.path)?;
        let key_offset = scratch.used() as u32 - out.text_offset;
        scratch.put_str(node.key)?;
        let name_offset = scratch.used() as u32 - out.text_offset;
        write_name(screen, id, node, scratch)?;
        let action_offset = scratch.used() as u32 - out.text_offset;
        let disabled = node.disabled || boxed(screen, node.parent);
        let interactive = matches!(node.role, Role::Button | Role::Input);
        let action = if disabled || !interactive { "" } else { node.event };
        scratch.put_str(action)?;
        let flags = (id == focused) as u32
            | (disabled as u32) << 1
            | (node.pressed as u32) << 2
            | (rect.is_some() as u32) << 3;
        let Rect { x, y, w, h } = rect.unwrap_or(Rect::ZERO);
        let base = ControlRecord {
            version: out.version,
            id,
            path_offset,
            path_len: node.path.len() as u32,
            key_offset,
            key_len: node.key.len() as u32,
            role: match node.role {
                Role::Button => 1,
                Role::Input => 2,
                Role::Image => 3,
                _ => 4,
            },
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
        let record = match slot {
            Slot::V1(record) => {
                *record = base;
                continue;
            }
            Slot::V2(record) => record,
        };
        record.base = base;
        let mut put = |s: &str| -> Result<(u32, u32), Full> {
            let offset = scratch.used() as u32 - out.text_offset;
            scratch.put_str(s)?;
            Ok((offset, s.len() as u32))
        };
        // Never copy an input's raw form value or its placeholder.
        let value = match node.role {
            Role::Input if node.muted => "",
            Role::Input => node.text,
            _ => node.semantics.map_or("", |s| s.value),
        };
        (record.value_offset, record.value_len) = put(value)?;
        if let Some(s) = node.semantics {
            record.base.flags |= (s.required as u32) << 4 | (s.invalid as u32) << 5;
            record.label_for = s.label_for;
            record.labelled_by = s.labelled_by;
            let role = match (s.role, node.role) {
                ("", Role::List) => "list",
                ("", Role::ListItem) => "listitem",
                _ => s.role,
            };
            (record.role_offset, record.role_len) = put(role)?;
            (record.form_name_offset, record.form_name_len) = put(s.form_name)?;
            (record.input_type_offset, record.input_type_len) = put(s.input_type)?;
            (record.min_offset, record.min_len) = put(s.min)?;
            (record.max_offset, record.max_len) = put(s.max)?;
            (record.step_offset, record.step_len) = put(s.step)?;
            (record.html_for_offset, record.html_for_len) = put(s.html_for)?;
        }
    }
    out.records = count as u32;
    out.used = scratch.used() as u32;
    out.text_len = out.used - out.text_offset;
    Ok(())
}

/// Describe controls (v1) or accessible nodes (v2) in document order.
/// # Safety
/// As for `inuit_export_scene`: the inputs must be readable for their stated
/// lengths. Scratch and `out` must be exclusively writable and disjoint.
/// Set the ACCESSIBILITY bit of `focused` to request v2.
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
    let size = size_of::<ControlExport>() as u32;
    let v2 = focused & ACCESSIBILITY != 0;
    let focused = focused & !ACCESSIBILITY;
    *out = ControlExport {
        size,
        version: if v2 { CONTROL_VERSION_V2 } else { CONTROL_VERSION },
        record_size: if v2 { size_of::<ControlRecordV2>() } else { size_of::<ControlRecord>() } as u32,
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

/// UTF-8 byte ranges relative to the start of the request's scratch buffer.
#[repr(C)]
#[derive(Default)]
pub struct ActionReport {
    pub code: u32,
    pub node: u32,
    pub needed: u32,
    pub handled: u32,
    pub key_offset: u32,
    pub key_len: u32,
    pub path_offset: u32,
    pub path_len: u32,
    pub action_offset: u32,
    pub action_len: u32,
    pub used: u32,
}

/// Resolve a device-pixel tap without dispatching the action.
/// # Safety
/// As for [`inuit_controls`]. `point` lends two readable floats disjoint from output and scratch.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_action_at(
    request: *const RenderRequest,
    out: *mut ActionReport,
    point: *const [f32; 2],
) -> u32 {
    // SAFETY: the caller guarantees validity for non-null pointers.
    let (Some(request), Some(out)) = (unsafe { request.as_ref() }, unsafe { out.as_mut() }) else {
        return INVALID;
    };
    *out = ActionReport::default();
    // Keep floats in memory: the freestanding target passes them in integer registers.
    // SAFETY: the caller lends both coordinates for the duration of the call.
    let Some(&[x, y]) = (unsafe { point.as_ref() }) else {
        out.code = INVALID;
        return INVALID;
    };
    if !x.is_finite() || !y.is_finite() {
        out.code = INVALID;
        return INVALID;
    }
    let mut report = RenderReport::default();
    let result = with_layout(request, &mut report, |scratch, screen, layout, _, report| {
        let Some(hit) = inuit_scene::hit(screen, layout, x, y) else { return Ok(()) };
        let (key, path, action) = if let Some(link) = inuit_scene::link_at(screen, layout, hit, x, y) {
            (link.key, link.path, link.event)
        } else if let Some(node) = screen.pressable(hit).and_then(|id| screen.node(id)) {
            (node.key, node.path, node.event)
        } else {
            return Ok(());
        };
        let start = scratch.used();
        let len = key.len().saturating_add(path.len()).saturating_add(action.len());
        let bytes = scratch.alloc(len, 1).map_err(|full| no_room(full, report))?;
        let (k, rest) = bytes.split_at_mut(key.len());
        let (p, a) = rest.split_at_mut(path.len());
        k.copy_from_slice(key.as_bytes());
        p.copy_from_slice(path.as_bytes());
        a.copy_from_slice(action.as_bytes());
        out.handled = 1;
        out.key_offset = start as u32;
        out.key_len = key.len() as u32;
        out.path_offset = out.key_offset + out.key_len;
        out.path_len = path.len() as u32;
        out.action_offset = out.path_offset + out.path_len;
        out.action_len = action.len() as u32;
        out.used = scratch.used() as u32;
        Ok(())
    });
    out.code = result.err().unwrap_or(OK);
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
        let mut objects = inuit_scene::mesh::object_bounds(screen, layout);
        for (id, node) in controls(screen, scope, false) {
            if id == current {
                if direction == 1 {
                    return Ok(previous);
                }
                seen = true;
            } else if (seen || direction == 1) && !node.disabled && !boxed(screen, node.parent)
                && control_bounds(request, screen, layout, id, &mut objects).is_some()
            {
                if direction == 0 {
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
