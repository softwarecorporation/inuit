//! Sample from the unmodified layout. Keep using the last presented Layout
//! for input until the caller accepts the next one.
use super::{Full, Layout, Scratch, Screen, clipped_through};
pub use inuit_anim::{Error, Slot, Spring, Store};
use inuit_inaug::{Offset, motion_place};

/// Two slots in device pixels, bound to a full Node::path across rebuilds.
#[derive(Clone, Copy)]
pub struct Translation<'a> {
    pub path: &'a str,
    pub x: usize,
    pub y: usize,
}

#[derive(Debug, PartialEq)]
pub enum MotionError {
    Full(Full),
    Sample(Error),
    InvalidTree,
}

/// Sample each axis once per binding. A missing path is dormant, not removed.
/// Use this snapshot with scene::build and Layout::hit_pressable together.
pub fn present<'a>(
    screen: &Screen<'_>,
    base: &Layout<'a>,
    store: &Store<'_>,
    bindings: &[Translation<'a>],
    time: f64,
    scratch: &mut Scratch<'a>,
) -> Result<Layout<'a>, MotionError> {
    if screen.nodes.len() != base.nodes.len() {
        return Err(MotionError::InvalidTree);
    }
    if bindings.is_empty() {
        return Ok(*base);
    }
    let tracks = scratch
        .filled(bindings.len(), Offset::new("", [0.; 2]))
        .map_err(MotionError::Full)?;
    let mut samples = store.samples_at(time);
    let mut sample = |index| {
        let value = samples(index).map_err(MotionError::Sample)?.value as f32;
        value
            .is_finite()
            .then_some(value)
            .ok_or(MotionError::Sample(Error::NonFiniteValue))
    };
    for (out, binding) in tracks.iter_mut().zip(bindings) {
        *out = Offset::new(binding.path, [sample(binding.x)?, sample(binding.y)?]);
    }
    let nodes = scratch.put_slice_mut(base.nodes).map_err(MotionError::Full)?;
    let offsets = scratch.filled(nodes.len(), [0.; 2]).map_err(MotionError::Full)?;
    for (i, node) in screen.nodes.iter().enumerate() {
        let parent = node.parent as usize;
        if parent >= i && (i != 0 || parent != 0) {
            return Err(MotionError::InvalidTree);
        }
        let [dx, dy] = *offsets.get(parent).ok_or(MotionError::InvalidTree)?;
        let clip = nodes.get(parent).filter(|_| i != 0).and_then(|p| p.clip);
        let laid = nodes.get_mut(i).ok_or(MotionError::InvalidTree)?;
        let (x, y) = laid.text_origin;
        let mut points = if let Some(c) = laid.caret {
            let (from, to) = c.marked.unwrap_or_default();
            [
                dx,
                dy,
                laid.rect.x,
                laid.rect.y,
                x,
                y,
                c.x,
                c.top,
                c.anchor_x,
                c.bottom,
                from,
                to,
            ]
        } else {
            [dx, dy, laid.rect.x, laid.rect.y, x, y, 0., 0., 0., 0., 0., 0.]
        };
        motion_place(node.path, tracks, &mut points);
        if !points.iter().all(|p| p.is_finite()) {
            return Err(MotionError::Sample(Error::NonFiniteValue));
        }
        let [dx, dy, left, top, tx, ty, cx, ct, anchor, bottom, from, to] = points;
        laid.rect.x = left;
        laid.rect.y = top;
        laid.text_origin = (tx, ty);
        if let Some(c) = &mut laid.caret {
            c.x = cx;
            c.top = ct;
            c.anchor_x = anchor;
            c.bottom = bottom;
            c.marked = c.marked.map(|_| (from, to));
        }
        laid.clip = if node.style.clip {
            clipped_through(clip, laid.rect)
        } else {
            clip
        };
        *offsets.get_mut(i).ok_or(MotionError::InvalidTree)? = [dx, dy];
    }
    Ok(Layout { nodes, ..*base })
}
