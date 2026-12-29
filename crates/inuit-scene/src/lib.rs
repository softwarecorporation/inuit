//! The scene of a screen: a flat list of drawing records.
//!
//! Every visible thing is one [`DrawRecord`] of 64 bytes. A record holds
//! numbers only: no pointer, no handle and no code. The same list feeds the
//! graphics processor through [`inuit-gpu`] and the processor's twin in
//! [`inuit-soft`], so both draw the same picture from the same data.
//!
//! A rectangle has a solid or effect fill, a border and a corner
//! radius for each corner. A blit copies a glyph's mask out of a page of masks
//! and colours it. A picture is copied out of a page of pixels into a rectangle.
//! Every record names the rectangle it is confined to.
//!
//! An input that has the focus draws three more rectangles: a highlight under
//! the characters it selects, an underline under the text an input method is
//! composing, and the caret as a narrow bar after the character it follows.
//!
//! [`inuit-gpu`]: https://github.com/softwarecorporation/inuit

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]

use inuit_core::color::alpha;
use inuit_core::math::{Rect, round};
use inuit_core::scratch::{Full, Scratch};
use inuit_core::tree::{Fit, Kind, Node, Screen};
use inuit_layout::Layout;
use inuit_text::MaskSource;

pub mod control;
mod dash;
pub use dash::dash_strip;
mod hidden;
pub mod mesh;
pub mod path;
mod transform;
mod viewport;

pub use hidden::compact;
pub use transform::{Map, disabled, hit, link_at, local_hit, mapping, projected_rect, transformed};

/// Space in points outside a keyboard target, including when scrolling to it.
pub const FOCUS_WIDTH: f32 = 1.5;

/// What kind of drawing a record describes.
pub mod op {
    /// A filled rectangle with a border and rounded corners.
    pub const RECT: u32 = 1;
    /// A glyph or path mask, copied from a page and coloured.
    pub const BLIT: u32 = 2;
    /// A picture, copied from a page into a rectangle.
    pub const IMAGE: u32 = 3;
    /// A rectangle with a zero-based effect index instead of a fill colour.
    pub const EFFECT: u32 = 4;
    /// A table slot after the draws. Never rasterized.
    pub const EFFECT_DATA: u32 = 5;
    pub const CLIP_DATA: u32 = 6;
    pub const BEGIN: u32 = 7;
    pub const END: u32 = 8;
    /// An opaque, depth-tested group of triangles within one rectangle.
    pub const MESH: u32 = 9;
    /// One triangle in the table following the draws.
    pub const TRIANGLE: u32 = 10;
}

pub const LINEAR_GRADIENT: u32 = 1;
pub const SHADOW: u32 = 2;
pub const RADIAL_GRADIENT: u32 = 3;

/// The table entry in the guest's word order. A picture is numbered from one;
/// zero means that the effect does not read that page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Effect {
    pub tag: u32,
    pub kind: u32,
    pub parameters: [u32; 8],
    pub pictures: [u32; 2],
    pub reserved: [u32; 4],
}

const _: () = assert!(core::mem::size_of::<Effect>() == 64);

/// Draws and their table travel in one allocation, including in retained frames.
pub fn split_effects(records: &[DrawRecord]) -> (&[DrawRecord], &[DrawRecord]) {
    let count = records.iter().rev().take_while(|r| matches!(r.op, op::EFFECT_DATA | op::CLIP_DATA | op::TRIANGLE)).count();
    records.split_at(records.len() - count)
}

/// Parameter words can contain any colour bits, including NaNs and signed zero.
pub fn same_effects(a: &[DrawRecord], b: &[DrawRecord]) -> bool {
    a.iter().map(DrawRecord::effect).eq(b.iter().map(DrawRecord::effect))
}

#[derive(Debug, PartialEq)]
pub enum EffectError {
    Unknown(u32),
    Invalid,
}

/// Check even unreferenced entries before publishing a scene to a device.
pub fn validate_effects(records: &[DrawRecord]) -> Result<(), EffectError> {
    let (draws, effects) = split_effects(records);
    let valid_clip = |index: u32| index == 0 || effects.get(index as usize - 1).is_some_and(|s| s.op == op::CLIP_DATA);
    for (i, slot) in effects.iter().enumerate() {
        if slot.op == op::TRIANGLE {
            if slot.extra != 1 { return Err(EffectError::Unknown(slot.extra)); }
            let [cz, id, reserved, padding] = slot.detail;
            if alpha(slot.color) != 255 || id.to_bits() == 0
                || [reserved, padding, slot.border].map(f32::to_bits) != [0; 3]
                || !slot.rect.iter().chain(&slot.clip).chain([&cz]).all(|n| n.abs() <= 4096.) {
                return Err(EffectError::Invalid);
            }
            continue;
        }
        if slot.op == op::CLIP_DATA {
            if slot.color != 1 { return Err(EffectError::Unknown(slot.color)); }
            if slot.extra as usize > i || !valid_clip(slot.extra)
                || !slot.rect.iter().all(|v| v.is_finite()) || slot.rect[2] < 0. || slot.rect[3] < 0.
                || !slot.clip.iter().all(|v| v.is_finite() && *v >= 0.)
                || slot.detail.map(f32::to_bits) != [0; 4] || slot.border.to_bits() != 0
            {
                return Err(EffectError::Invalid);
            }
            continue;
        }
        let effect = slot.effect();
        match effect.kind {
            LINEAR_GRADIENT => {}
            SHADOW | RADIAL_GRADIENT => {
                if slot.rect[2] < 0. || effect.parameters[3] != 0 || (effect.kind == SHADOW && effect.parameters[5] != 0) {
                    return Err(EffectError::Invalid);
                }
            }
            other => return Err(EffectError::Unknown(other)),
        }
        if !slot.rect.iter().all(|v| v.is_finite()) || effect.parameters[6..] != [0; 2]
            || effect.pictures != [0; 2] || effect.reserved != [0; 4]
        {
            return Err(EffectError::Invalid);
        }
    }
    let mut depth = 0usize;
    let mut filtered_at = None;
    for r in draws {
        if !valid_clip(r.clip_index()) { return Err(EffectError::Invalid); }
        match r.operation() {
            op::RECT | op::BLIT | op::IMAGE => {}
            op::EFFECT if effects.get(r.color as usize).is_some_and(|s| s.op == op::EFFECT_DATA) => {}
            op::MESH => {
                if r.extra != 1 { return Err(EffectError::Unknown(r.extra)); }
                let [focal, near, far, count] = r.detail;
                let n = count as usize;
                if !(1..=inuit_core::tree::MAX_TRIANGLES).contains(&n) || n as f32 != count
                    || !(focal > 0. && focal <= 4096. && near > 0. && near < far && far <= 4096.)
                    || !r.rect.iter().chain(&r.clip).chain([&r.border]).all(|v| v.is_finite())
                    || r.rect[2] <= 0. || r.rect[3] <= 0. || r.border < 0. || r.clip[2] < 0. || r.clip[3] < 0.
                    || !effects.get(r.color as usize..).and_then(|tail| tail.get(..n))
                        .is_some_and(|faces| faces.iter().all(|s| s.op == op::TRIANGLE)) {
                    return Err(EffectError::Invalid);
                }
            }
            op::BEGIN => {
                let valid = match r.color {
                    1 => r.detail.map(f32::to_bits) == [0; 4],
                    2 => r.detail[2].to_bits() == 0 && r.detail[3].to_bits() == 0 && Map::from_begin(r).inverse().is_some(),
                    other => return Err(EffectError::Unknown(other)),
                };
                if !valid || depth == 8 || !(0.0..=1.0).contains(&r.border) || r.extra > 64
                    || !r.rect.iter().chain(&r.clip).all(|v| v.is_finite()) {
                    return Err(EffectError::Invalid);
                }
                depth += 1;
                if r.extra != 0 && filtered_at.replace(depth).is_some() { return Err(EffectError::Invalid); }
            }
            op::END if depth > 0 && r.effect() == DrawRecord::end().effect() => {
                if filtered_at == Some(depth) { filtered_at = None; }
                depth -= 1;
            }
            other if !(1..=8).contains(&other) => return Err(EffectError::Unknown(other)),
            _ => return Err(EffectError::Invalid),
        }
    }
    if depth != 0 { return Err(EffectError::Invalid); }
    Ok(())
}

/// One thing to draw. All lengths are in device pixels.
///
/// The record has the layout of a C structure, so a guest that is not written
/// in Rust can read it as 16 words of 32 bits.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct DrawRecord {
    /// Low byte: operation. Upper bits: one-based rounded clip index, or zero.
    pub op: u32,
    /// The fill of a rectangle or the colour of a blit, as `0xRRGGBBAA`.
    pub color: u32,
    /// Where the record draws: `x`, `y`, `width` and `height`.
    pub rect: [f32; 4],
    /// The rectangle the record is confined to. Nothing is drawn outside it.
    pub clip: [f32; 4],
    /// For a rectangle, the corner radius at the top left, top right, bottom
    /// right and bottom left. For a blit, the top left and size of the mask in
    /// its page.
    pub detail: [f32; 4],
    /// For a rectangle, the colour of its border as `0xRRGGBBAA`. For a blit,
    /// the page the mask is in.
    pub extra: u32,
    /// For a rectangle, the width of its border. For a blit, zero. For a picture,
    /// its corner radius.
    pub border: f32,
}

const _: () = assert!(core::mem::size_of::<DrawRecord>() == 64);

/// Puts a picture of `width` by `height` pixels into a box, the way `fit` says.
/// Puts a picture of `width` by `height` pixels into a box, the way `fit` says.
pub fn place(
    fit: Fit,
    rect: inuit_core::math::Rect,
    width: f32,
    height: f32,
    clip: [f32; 4],
    page: u32,
    radius: f32,
) -> DrawRecord {
    let (box_width, box_height) = (rect.w, rect.h);
    let across = box_width / width;
    let down = box_height / height;
    let mut into = [rect.x, rect.y, box_width, box_height];
    let mut from = [0.0, 0.0, width, height];
    match fit {
        // Stretched: the whole picture fills the box.
        Fit::Fill => {}
        // Enlarged until the box is covered; the middle of the picture is kept.
        Fit::Cover => {
            let by = across.max(down);
            from = [(width - box_width / by) / 2.0, (height - box_height / by) / 2.0, box_width / by, box_height / by];
        }
        // Shrunk until it fits, and centred in the box.
        Fit::Contain => {
            let by = across.min(down);
            into = [rect.x + (box_width - width * by) / 2.0, rect.y + (box_height - height * by) / 2.0, width * by, height * by];
        }
    }
    let radius = radius.min(into[2].min(into[3]) / 2.0).max(0.0);
    DrawRecord { op: op::IMAGE, color: 0, rect: into, clip, detail: from, extra: page, border: radius }
}

impl DrawRecord {
    pub fn end() -> Self {
        Self { op: op::END, ..Self::fill([0.; 4], [0.; 4], 0) }
    }

    pub fn operation(&self) -> u32 { self.op & 255 }

    pub fn clip_index(&self) -> u32 { self.op >> 8 }

    pub fn rounded_clip(rect: [f32; 4], radii: [f32; 4], parent: u32) -> Self {
        Self { op: op::CLIP_DATA, extra: parent, ..Self::fill(rect, radii, 1) }
    }

    /// Interpret a slot from the table returned by [`split_effects`].
    pub fn effect(&self) -> Effect {
        let [a, b, c, d] = self.rect.map(f32::to_bits);
        let [e, f, g, h] = self.clip.map(f32::to_bits);
        let [first, second, i, j] = self.detail.map(f32::to_bits);
        Effect {
            tag: self.op, kind: self.color, parameters: [a, b, c, d, e, f, g, h],
            pictures: [first, second], reserved: [i, j, self.extra, self.border.to_bits()],
        }
    }

    /// Two stops at box-local device pixel coordinates. Words 2..10 are
    /// parameters, 10 and 11 are one-based picture references (zero for none).
    pub fn linear_gradient(points: [f32; 4], from: u32, to: u32) -> Self {
        Self {
            op: op::EFFECT_DATA,
            color: LINEAR_GRADIENT,
            rect: points,
            clip: [f32::from_bits(from), f32::from_bits(to), 0., 0.],
            ..Self::fill([0.; 4], [0.; 4], 0)
        }
    }

    pub fn shadow([dx, dy]: [f32; 2], blur: f32, color: u32) -> Self {
        Self { color: SHADOW, ..Self::linear_gradient([dx, dy, blur, 0.], color, 0) }
    }

    pub fn radial_gradient([x, y]: [f32; 2], radius: f32, from: u32, to: u32) -> Self {
        Self { color: RADIAL_GRADIENT, ..Self::linear_gradient([x, y, radius, 0.], from, to) }
    }

    /// A rectangle that fills `rect` with `color`.
    pub fn fill(rect: [f32; 4], clip: [f32; 4], color: u32) -> Self {
        Self {
            op: op::RECT,
            color,
            rect,
            clip,
            detail: [0.0; 4],
            extra: 0,
            border: 0.0,
        }
    }
}

/// A rounded clip sample for pointer targeting and transformed hit tests.
pub fn inside_rounded(rect: [f32; 4], radii: [f32; 4], px: f32, py: f32) -> bool {
    match inuit_inaug::viewport() {
        Some(inaug) => inaug.rounded(rect, radii, px, py),
        None => viewport::rounded(rect, radii, px, py),
    }
}

/// The software painter walks this chain at every pixel. Keep the matching
/// Rust arithmetic inline rather than crossing the native ABI for each parent.
pub fn inside_clips(table: &[DrawRecord], mut index: u32, x: f32, y: f32) -> bool {
    while index != 0 {
        let Some(slot) = table.get(index as usize - 1) else { return false };
        if slot.extra >= index || !viewport::rounded(slot.rect, slot.clip, x, y) { return false; }
        index = slot.extra;
    }
    true
}

pub fn clip_radii(node: &Node<'_>) -> Option<[f32; 4]> {
    let style = &node.style;
    match inuit_inaug::viewport() {
        Some(inaug) => inaug.clip_radii(style.clip, style.corners, style.corner_radius),
        None => viewport::clip_radii(style.clip, style.corners, style.corner_radius),
    }
}

fn clips_children(node: &Node<'_>) -> bool {
    node.child_count != 0 && clip_radii(node).is_some()
}

/// Something that has the pictures a screen draws.
pub trait ImageSource {
    /// Gives the page of a picture and its size in pixels. `None` when the
    /// picture is not there.
    fn image(&mut self, name: &str) -> Option<(u32, u32, u32)>;
}

/// How many rings a box draws for its border: one for a border that is as
/// wide on every side, and otherwise one for each side that has a width.
/// The sides are the top, the right, the bottom and the left.
/// How many rings a box draws for a border of four widths.
pub fn ring_count(sides: [f32; 4]) -> usize {
    if sides == [sides[0]; 4] {
        1
    } else {
        sides.iter().filter(|width| **width > 0.0).count()
    }
}

/// True when the four sides of a border are as wide.
/// True when the four sides of a border are as wide.
pub fn even(sides: [f32; 4]) -> bool {
    sides == [sides[0]; 4]
}

/// True when the four sides of a border are as wide, through Inauguration when
/// the build has linked `inaug/layout/fit.in` and through the Rust otherwise. The
/// functions above stay as they are, as the measure of the part written in
/// Inauguration.
fn even_through(sides: [f32; 4]) -> bool {
    match inuit_inaug::fit() {
        Some(inaug) => inaug.even_of(sides),
        None => even(sides),
    }
}

/// How many rings a box draws for its border of four widths, through
/// Inauguration when the build has linked `inaug/layout/fit.in` and through the Rust
/// otherwise.
fn ring_count_through(sides: [f32; 4]) -> usize {
    match inuit_inaug::fit() {
        Some(inaug) => inaug.ring_count_of(sides),
        None => ring_count(sides),
    }
}

/// Puts a picture of `width` by `height` pixels into a box, the way `fit`
/// says, through Inauguration when the build has linked `inaug/layout/fit.in` and
/// through the Rust otherwise.
fn place_through(
    fit: Fit,
    rect: inuit_core::math::Rect,
    width: f32,
    height: f32,
    clip: [f32; 4],
    page: u32,
    radius: f32,
) -> DrawRecord {
    let Some(inaug) = inuit_inaug::fit() else {
        return place(fit, rect, width, height, clip, page, radius);
    };
    let way = match fit {
        Fit::Fill => 0,
        Fit::Cover => 1,
        Fit::Contain => 2,
    };
    let words = inaug.place_of(
        way,
        [rect.x, rect.y, rect.w, rect.h],
        width,
        height,
        clip,
        page,
        radius,
    );
    let lengths = |from: usize| [0, 1, 2, 3].map(|at| f32::from_bits(words[from + at] as u32));
    DrawRecord {
        op: words[0] as u32,
        color: words[1] as u32,
        rect: lengths(2),
        clip: lengths(6),
        detail: lengths(10),
        extra: words[14] as u32,
        border: f32::from_bits(words[15] as u32),
    }
}

fn selections(screen: &Screen<'_>, node: &Node<'_>, laid: &inuit_layout::LayoutNode<'_>, marked: bool) -> impl Iterator<Item = [f32; 4]> {
    let mut range = node.caret.map_or(0..0, |c| if marked { c.marked.map_or(0..0, |(a,b)| a..b) } else { c.selection.range() });
    if !laid.plain_cells.is_empty() && !range.is_empty() {
        // Plain cells split graphemes. Highlight every grapheme touched by
        // the range, as shaped cells do, without copying the paragraph.
        use inuit_core::edit::{Field, Move, grapheme_boundary, move_grapheme};
        range.start = grapheme_boundary(node.text, range.start);
        if grapheme_boundary(node.text, range.end) != range.end {
            let field = Field { text: node.text, selection: inuit_core::Selection::at(range.end) };
            range.end = move_grapheme(&field, Move::Forward, false).selection.caret;
        }
    }
    let (x, y) = laid.selection_origin(node);
    let cells = if range.is_empty() { &[] } else { laid.cells() };
    let selected = move |c: &inuit_text::Cell| c.start < range.end && c.end > range.start;
    let covered = selected.clone();
    let mut rects = cells.chunk_by(move |a, b| {
        a.top == b.top && a.span == b.span && a.level == b.level && selected(a) == selected(b)
    }).filter_map(move |run| {
        let first = run.first().filter(|c| covered(c))?;
        let left = round(x + first.left);
        let top = round(y + first.top);
        let right = round(x + run.last()?.right);
        (right > left).then_some([left, top, right, round(y + first.bottom)])
    }).peekable();
    // Host frames expose each shaped run. Only plain cells can share a fill,
    // and only when the rasterizer samples their edges in device pixels.
    let join = !laid.plain_cells.is_empty() && !node.style.transformed() && !transformed(screen, node.parent as usize);
    core::iter::from_fn(move || {
        let [left, top, mut right, bottom] = rects.next()?;
        while join && let Some(next) = rects.next_if(|r| r[0] == right && r[1] == top && r[3] == bottom) {
            right = next[2];
        }
        Some([left, top, right - left, bottom - top])
    })
}

// Plain glyphs stay in source order for cache replay. Paint each RTL group
// in visual order so overlapping masks blend like the shaped host. Embedded
// numbers and Latin runs move as units, including across colour boundaries.
fn visual_runs(cells: &[inuit_text::Cell]) -> impl Iterator<Item = (usize, &[inuit_text::Cell])> + '_ {
    let mut end = 0;
    cells.chunk_by(|a, b| a.top == b.top && (a.level == 0) == (b.level == 0)).flat_map(move |group| {
        let start = end;
        end = group[group.len() - 1].glyph_end;
        let mut remaining = group.len();
        group.chunk_by(|a, b| a.level == b.level).rev().map(move |run| {
            remaining -= run.len();
            let left = if remaining == 0 { start } else { group[remaining - 1].glyph_end };
            (left, run)
        })
    })
}

fn visual_glyphs(cells: &[inuit_text::Cell]) -> impl Iterator<Item = usize> + '_ {
    visual_runs(cells).flat_map(|(left, run)| {
        let right = run[run.len() - 1].glyph_end;
        (left..right).map(move |i| if run[0].level == 1 { left + (right - i - 1) } else { i })
    })
}

fn link_lines(node: &Node<'_>, laid: &inuit_layout::LayoutNode<'_>, scale: f32) -> impl Iterator<Item = DrawRecord> {
    let (x, y) = laid.text_origin;
    let cells = if node.inline.iter().any(|s| s.focused) { laid.cells() } else { &[] };
    // Plain cells have no style index. Their byte offsets, like run ends,
    // refer to the resolved UTF-8 text, including spaces without glyphs.
    let run = move |cell: &inuit_text::Cell| {
        if laid.plain_cells.is_empty() { cell.span }
        else { node.inline.partition_point(|s| s.end <= cell.start) }
    };
    // Only the plain guest keeps source order. Group links after reordering:
    // a retreating run can separate two positive steps of one underline.
    let (host, plain) = cells.split_at(if laid.plain_cells.is_empty() { cells.len() } else { 0 });
    let mut visual = host.iter().chain(visual_runs(plain).flat_map(|(_, part)| {
        (0..part.len()).map(move |i| &part[if part[0].level == 1 { part.len() - 1 - i } else { i }])
    })).peekable();
    core::iter::from_fn(move || loop {
        let first = visual.next()?;
        let index = run(first);
        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut cell = first;
        loop {
            if cell.right > cell.left { left = left.min(cell.left); right = right.max(cell.right); }
            let Some(next) = visual.next_if(|c| c.top == first.top && run(c) == index) else { break };
            cell = next;
        }
        let Some(span) = node.inline.get(index).filter(|s| s.focused && alpha(s.color) != 0) else { continue };
        if span.letter_spacing >= 0. { (left, right) = (first.left, cell.right); }
        if right <= left { continue; }
        let left = round(x + left);
        let width = round(x + right) - left;
        let h = round(2. * scale).max(1.);
        if width > 0. { return Some(DrawRecord::fill([left, round(y + first.bottom) - h, width, h], [0.; 4], span.color)); }
    })
}

fn effects(node: &Node<'_>, focus: f32) -> [f32; 4] {
    node.style.shadow.map_or([focus, 0., 0., 0.], |s| [focus, s.blur, s.offset[0], s.offset[1]])
}

fn bounds(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.w, rect.h]
}

fn offscreen(node: &Node<'_>, rect: Rect, scale: f32, view: [f32; 4]) -> bool {
    // Include the focus ring, glyph overhang and offset shadow.
    let effects = effects(node, 2.0 * FOCUS_WIDTH * scale + 2.0);
    match inuit_inaug::viewport() {
        Some(inaug) => inaug.offscreen(bounds(rect), view, effects),
        None => viewport::offscreen(rect, view, effects),
    }
}

fn visible_through(rect: Rect, view: Rect, effects: Option<[f32; 4]>) -> Option<Rect> {
    match inuit_inaug::viewport() {
        Some(inaug) => inaug.visible(bounds(rect), bounds(view), effects).map(|[x, y, w, h]| Rect::new(x, y, w, h)),
        None => viewport::visible(rect, view, effects),
    }
}

fn outside(start: f32, size: f32, pad: f32, origin: f32, extent: f32) -> bool {
    match inuit_inaug::viewport() {
        Some(inaug) => inaug.outside(start, size, pad, origin, extent),
        None => viewport::outside(start, size, pad, origin, extent),
    }
}

// Siblings usually inherit the same clip. Cache hits and misses for one pass,
// including the local viewport in the key across transforms and filters.
fn clip_intersections() -> impl FnMut([f32; 4], Option<Rect>) -> Option<Rect> {
    let mut last = None;
    move |view, clip| {
        let [x, y, w, h] = view;
        let viewport = Rect::new(x, y, w, h);
        let clip = clip.unwrap_or(viewport);
        let key = (view.map(f32::to_bits), bounds(clip).map(f32::to_bits));
        if let Some((previous, result)) = last && previous == key { return result; }
        let result = visible_through(viewport, clip, None);
        last = Some((key, result));
        result
    }
}

// A box does not bound its text or its children. Only the inherited clip
// confines the shadow and focus ring; the node's own clip confines the ink.
fn box_visible(node: &Node<'_>, rect: Rect, scale: f32, view: Rect) -> bool {
    let focus = if node.focus_ring { FOCUS_WIDTH * scale } else { 0. };
    visible_through(rect, view, Some(effects(node, focus))).is_some()
}

// Keep the whole row when its box or its overflowing text reaches the screen.
// As in offscreen, reject distant rows before reserving or probing any masks.
fn distant_row(node: &Node<'_>, laid: &inuit_layout::LayoutNode<'_>, scale: f32, view: [f32; 4]) -> bool {
    if laid.caret.is_some() || !offscreen(node, laid.rect, scale, view) { return false; }
    let Some(text) = laid.text else { return true };
    let pad = node.style.font_size;
    let pad = node.inline.iter().fold(pad, |size, span| size.max(span.font_size));
    outside(laid.text_origin.1, text.height, pad, view[1], view[3])
}

/// Reserve complete node runs for `build` and `build_cached`, including
/// glyphs whose masks turn out empty or are outside the viewport.
pub fn record_buffer<'a>(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    scratch: &mut Scratch<'a>,
) -> Result<&'a mut [DrawRecord], Full> {
    scratch.filled(record_capacity(screen, layout)?, DrawRecord::fill([0.0; 4], [0.0; 4], 0))
}

/// Upper bound for callers with an existing record store.
#[doc(hidden)]
pub fn record_capacity(screen: &Screen<'_>, layout: &Layout<'_>) -> Result<usize, Full> {
    let transformed = screen.nodes.iter().any(|n| n.style.transformed());
    let whole = [0., 0., layout.width, layout.height];
    let mut is_object = mesh::object_filter(screen);
    screen.nodes.iter().zip(layout.nodes).try_fold(0usize, |total, (node, laid)| {
        if is_object(node) { return Some(total); }
        let markers = 2 * usize::from(node.style.isolated()) + usize::from(clips_children(node));
        let total = total.checked_add(markers)?;
        if !transformed && offscreen(node, laid.rect, screen.scale, whole) {
            return Some(total);
        }
        record_count(total, node, laid, screen, true, true)
    }).ok_or(Full { needed: usize::MAX })
}

/// Reserve host records for `build_viewport` and `build_viewport_cached`.
pub fn viewport_record_buffer<'a>(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    scratch: &mut Scratch<'a>,
) -> Result<&'a mut [DrawRecord], Full> {
    viewport_record_buffer_cached(screen, layout, scratch, &[])
}

// A viewport run already includes exactly the visible ink, even for a
// partially clipped paragraph. Pictures and effects need fresh table indices.
fn viewport_run<'a>(
    node: &Node<'_>, laid: &inuit_layout::LayoutNode<'_>, view: [f32; 4],
    previous: &[Option<&'a [DrawRecord]>], index: usize,
) -> Option<&'a [DrawRecord]> {
    let run = (*previous.get(index)?)?;
    if node.is_mesh() { return None; }
    if run.is_empty() { return Some(run); }
    // Leave offscreen boxes with overhanging ink to the regular visibility pass.
    let [x, y, w, h] = view;
    let visible = laid.rect.intersect(Rect::new(x, y, w, h))?;
    if let Some(clip) = laid.clip { visible.intersect(clip)?; }
    let clip = laid.clip.map_or(view, bounds);
    (node.kind != Kind::Image && !node.style.border_dashed && node.style.gradient.is_none() && node.style.shadow.is_none()
        && run.iter().all(|r| matches!(r.operation(), op::RECT | op::BLIT) && r.clip == clip)).then_some(run)
}

// A zero-width label can still have shaped glyphs. Only the ink may overflow:
// keep the box empty and apply the usual ancestor clip and mask bounds.
fn zero_width_ink(node: &Node<'_>, laid: &inuit_layout::LayoutNode<'_>) -> bool {
    laid.rect.w == 0. && laid.rect.h >= 0.
        && node.kind == Kind::Text && node.inline.is_empty() && node.style.font_size > 0.
        && laid.text.is_some_and(|text| !text.glyphs.is_empty())
        && node.classes.iter().any(|c| c.str() == Some("zero-width-ink"))
}

/// Pass the same pre-occlusion runs to reservation and `build_viewport_cached`.
/// An unchanged empty run still needs its entry in the rounded clip table.
pub fn viewport_record_buffer_cached<'a>(
    screen: &Screen<'_>, layout: &Layout<'_>, scratch: &mut Scratch<'a>,
    previous: &[Option<&[DrawRecord]>],
) -> Result<&'a mut [DrawRecord], Full> {
    let whole = [0., 0., layout.width, layout.height];
    // Outside a filter or transform the layout's cumulative clip is exact.
    // Keep a conservative reservation inside one, not for all its siblings.
    let mut layer = None;
    let mut collapsed = None;
    let mut visible = clip_intersections();
    let mut is_object = mesh::object_filter(screen);
    let mut visits = inuit_layout::paint_order(screen.nodes, !layout.paint_indices.is_empty());
    let count = visits.try_fold(0usize, |total, (index, leaving)| {
        if leaving {
            if collapsed == Some(index) { collapsed = None; }
            if layer == Some(index) { layer = None; }
            return Some(total);
        }
        let node = screen.nodes.get(index)?;
        let laid = layout.nodes.get(index)?;
        if is_object(node) { return Some(total); }
        let total = total.checked_add(usize::from(clips_children(node)))?;
        if layout.paint_indices.is_empty() && let Some(run) = viewport_run(node, laid, whole, previous, index) {
            return total.checked_add(run.len());
        }
        if collapsed.is_some() { return Some(total); }
        let outer = visible(whole, layout.nodes.get(node.parent as usize).and_then(|p| p.clip));
        if node.style.opacity == 0. || (layer.is_none() && outer.is_none()) {
            if node.style.isolated() { collapsed = Some(index); }
            return Some(total);
        }
        if layer.is_none() && (node.style.transformed() || node.style.blur != 0) { layer = Some(index); }
        let total = total.checked_add(2 * usize::from(node.style.isolated()))?;
        let empty = laid.rect.is_empty();
        if (empty && !zero_width_ink(node, laid)) || (layer.is_none() && distant_row(node, laid, screen.scale, whole)) {
            return Some(total);
        }
        let has_box = !empty && (layer.is_some() || outer.is_some_and(|v| box_visible(node, laid.rect, screen.scale, v)));
        let has_ink = (laid.text.is_some() || laid.caret.is_some()) && (layer.is_some() || visible(whole, laid.clip).is_some());
        record_count(total, node, laid, screen, has_box, has_ink)
    }).ok_or(Full { needed: usize::MAX })?;
    scratch.filled(count, DrawRecord::fill([0.0; 4], [0.0; 4], 0))
}

fn has_glyph_ink(node: &Node<'_>) -> bool {
    if node.muted {
        // The default placeholder has a minimum alpha of one.
        node.placeholder_color.is_none_or(|color| alpha(color) != 0)
    } else {
        alpha(node.style.color) != 0 || node.inline.iter().any(|span| alpha(span.color) != 0)
    }
}

// Reservation and painting must agree even when a ligature spans several
// bytes or an RTL run paints a different source glyph at this position.
fn glyph_spans<'a>(node: &Node<'a>, laid: &inuit_layout::LayoutNode<'a>, text: inuit_text::TextLayout<'a>)
    -> impl Iterator<Item = (&'a inuit_text::Placed, Option<&'a inuit_core::tree::Inline<'a>>)> {
    let mut cells = laid.cells().iter().peekable();
    let mut plain = node.text.char_indices().filter(|&(_, ch)| inuit_text::plain_ink(ch));
    let mut spans = node.inline.iter().peekable();
    let mut visual = visual_glyphs(laid.plain_cells);
    text.glyphs.iter().enumerate().map(move |(index, glyph)| {
        if node.inline.is_empty() { return (glyph, None); }
        while cells.peek().is_some_and(|c| c.glyph_end <= index) { cells.next(); }
        if laid.plain_cells.is_empty() && !text.cells().is_empty() {
            return (glyph, cells.peek().and_then(|c| node.inline.get(c.span)));
        }
        if let Some(source) = visual.next() && source != index {
            let cell = laid.plain_cells.partition_point(|c| c.glyph_end <= source);
            return (&text.glyphs[source], node.inline.get(laid.plain_cells[cell].span));
        }
        let byte = cells.peek().map(|c| c.start).or_else(|| plain.next().map(|(byte, _)| byte));
        let span = byte.and_then(|byte| {
            while spans.peek().is_some_and(|s| s.end <= byte) { spans.next(); }
            spans.peek().copied()
        });
        (glyph, span)
    })
}

fn record_count(total: usize, node: &Node<'_>, laid: &inuit_layout::LayoutNode<'_>, screen: &Screen<'_>, has_box: bool, has_ink: bool) -> Option<usize> {
    let total = if has_box {
        // Faces belong to the viewport, even when an object's own box is empty.
        let mesh = node.is_mesh();
        let total = if mesh {
            node.children().try_fold(total.checked_add(1)?, |n, id| n.checked_add(screen.node(id)?.triangle_count()))?
        } else { total };
        let sides = node.style.borders();
        let rings = if alpha(node.style.border_color) == 0 { 0 }
            else if node.style.border_dashed { 4 } else { ring_count_through(sides) };
        // A box draws its fill and, over it, a ring for a border that is
        // translucent or that has a width of its own on a side. A border that
        // is as wide and opaque on every side is drawn with the fill, as one.
        let filled = node.style.background.is_some_and(|color| alpha(color) != 0) || node.style.gradient.is_some();
        let merged = !mesh && !node.style.border_dashed && filled && rings > 0 && even_through(sides) && alpha(node.style.border_color) == 255;
        let box_records = usize::from(node.kind == Kind::Divider)
            + 2 * usize::from(node.style.shadow.is_some())
            + usize::from(filled && !merged) + usize::from(node.style.gradient.is_some())
            + rings;
        total.checked_add(box_records + usize::from(node.focus_ring) + usize::from(node.kind == Kind::Image))?
    } else { total };
    if !has_ink { return Some(total); }
    let extras = 3 * usize::from(laid.caret.is_some());
    let mut highlights = if laid.caret.is_some() { selections(screen, node, laid, false).count().saturating_sub(1) } else { 0 };
    highlights += link_lines(node, laid, screen.scale).count();
    if !laid.cells().is_empty() && node.caret.is_some_and(|c| c.marked.is_some()) {
        highlights += selections(screen, node, laid, true).count().saturating_sub(1);
    }
    let glyphs = laid.text.filter(|_| has_glyph_ink(node)).map_or(0, |text| {
        if node.muted || node.inline.is_empty() || (alpha(node.style.color) != 0 && node.inline.iter().all(|s| alpha(s.color) != 0)) {
            return text.glyphs.len();
        }
        glyph_spans(node, laid, text).filter(|(_, span)| alpha(span.map_or(node.style.color, |s| s.color)) != 0).count()
    });
    total.checked_add(extras)?.checked_add(highlights)?.checked_add(glyphs)
}

/// Turns a laid-out screen into drawing records.
///
/// The records go into `out`, in the order they are drawn: a box before what
/// is inside it. `masks` gives the mask of each glyph and may add pages as it
/// goes. The result is how many records were written.
pub fn build<'a>(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    masks: &mut impl MaskSource<'a>,
    images: &mut impl ImageSource,
    scratch: &mut Scratch<'a>,
    out: &mut [DrawRecord],
) -> Result<usize, Full> {
    build_cached(screen, layout, masks, images, scratch, out, &[], &mut [])
}

/// Return the last accepted node in drawing order, ignoring group ends.
pub fn topmost(nodes: &[Node<'_>], mut accepts: impl FnMut(usize) -> bool) -> Option<usize> {
    if !inuit_layout::tree_order(nodes) {
        return (0..nodes.len()).rfind(|&index| accepts(index));
    }
    inuit_layout::paint_order(nodes, true).filter_map(|(index, leaving)| {
        (!leaving && accepts(index)).then_some(index)
    }).last()
}

/// Reuse records from the same viewport and atlas for unchanged nodes.
/// `starts` receives each node's first record, including for empty runs.
#[allow(clippy::too_many_arguments)]
pub fn build_cached<'a>(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    masks: &mut impl MaskSource<'a>,
    images: &mut impl ImageSource,
    scratch: &mut Scratch<'a>,
    out: &mut [DrawRecord],
    previous: &[Option<&[DrawRecord]>],
    starts: &mut [usize],
) -> Result<usize, Full> {
    emit::<false>(screen, layout, masks, images, scratch, out, previous, starts, |_, _| {})
}

/// Draw only visible host ink. Masks must be stable per font and glyph
/// throughout this call. Allocate `out` with `viewport_record_buffer`.
pub fn build_viewport<'a>(
    screen: &Screen<'_>, layout: &Layout<'_>, masks: &mut impl MaskSource<'a>,
    images: &mut impl ImageSource, scratch: &mut Scratch<'a>, out: &mut [DrawRecord],
) -> Result<usize, Full> {
    build_viewport_cached(screen, layout, masks, images, scratch, out, &[], &mut [], |_, _| {})
}

/// Like `build_viewport`, reusing unchanged runs from the same viewport and atlas.
/// `save` sees the runs before occlusion removes glyphs. Only pass runs from
/// that callback, and only for nodes with identical placement, content and clip.
/// Pass `None` when scrolling changes placement or the viewport changes:
/// a run contains neither the old text origin nor glyphs outside the old view.
/// `Some(&[])` means no ink, not a cache miss. Grouped paint has no per-node
/// runs: pass `None` for nodes saved while grouping was active.
#[allow(clippy::too_many_arguments)]
pub fn build_viewport_cached<'a>(
    screen: &Screen<'_>, layout: &Layout<'_>, masks: &mut impl MaskSource<'a>,
    images: &mut impl ImageSource, scratch: &mut Scratch<'a>, out: &mut [DrawRecord],
    previous: &[Option<&[DrawRecord]>], starts: &mut [usize],
    save: impl FnOnce(&[usize], &[DrawRecord]),
) -> Result<usize, Full> {
    emit::<true>(screen, layout, masks, images, scratch, out, previous, starts, save)
}

fn copy_run(out: &mut [DrawRecord], written: usize, run: &[DrawRecord], inherited: u32) -> Result<usize, Full> {
    let end = written + run.len();
    let dest = out.get_mut(written..end).ok_or(Full { needed: end * core::mem::size_of::<DrawRecord>() })?;
    dest.copy_from_slice(run);
    // An earlier sibling can change the numbering of rounded clips.
    for draw in dest { draw.op = draw.operation() | (inherited << 8); }
    Ok(end)
}

#[allow(clippy::too_many_arguments)]
fn emit<'a, const VIEWPORT: bool>(
    screen: &Screen<'_>, layout: &Layout<'_>, masks: &mut impl MaskSource<'a>,
    images: &mut impl ImageSource, scratch: &mut Scratch<'a>, out: &mut [DrawRecord],
    previous: &[Option<&[DrawRecord]>], starts: &mut [usize],
    save: impl FnOnce(&[usize], &[DrawRecord]),
) -> Result<usize, Full> {
    let whole = [0.0, 0.0, layout.width, layout.height];
    // Parents precede children. Keep the nearest clip for each branch even
    // if its owner draws nothing or is outside the viewport.
    let clips = if screen.nodes.iter().any(clips_children) {
        scratch.filled(screen.nodes.len(), 0u32)?
    } else { &mut [][..] };
    let mut clip_count = 0u32;
    for (index, node) in screen.nodes.iter().take(clips.len()).enumerate() {
        let inherited = clips.get(node.parent as usize).copied().unwrap_or(0);
        if let Some(chain) = clips.get_mut(index) {
            *chain = if clips_children(node) {
                // Bit 31 belongs to hidden::compact until all draws are emitted.
                if clip_count == 0x7f_ffff { return Err(Full { needed: usize::MAX }); }
                clip_count += 1;
                clip_count
            } else if node.style.blur != 0 || node.style.transformed() { 0 } else { inherited };
        }
    }
    let grouped = !layout.paint_indices.is_empty();
    // Grouped runs are not contiguous in layout order. Cache one indivisible
    // run, which the ordinary frame path also excludes from reuse below.
    if grouped { starts.fill(0); }
    let mut written = 0usize;
    let mut root = None;
    let mut local_view = whole;
    let mut visible = clip_intersections();
    let mut saved = [(None, whole); 8];
    let mut depth = 0usize;
    let mut collapsed = None;
    // Placed positions include shaping offsets but no ink bounds. Remember
    // actual bearings and dimensions, not a guessed multiple of the em. A
    // repeated line then needs no atlas probes, even far outside the view.
    let mut font = None;
    let quarter_pixels = masks.quarter_pixels();
    let mut recent = [None; 32];
    let mut recent_paths = [None; 2];
    let mut is_object = mesh::object_filter(screen);
    for (index, leaving) in inuit_layout::paint_order(screen.nodes, grouped) {
        if let Some(skip) = collapsed {
            if leaving && index == skip { collapsed = None; }
            continue;
        }
        let Some(node) = screen.nodes.get(index) else { continue };
        let Some(laid) = layout.nodes.get(index) else { continue };
        let mut inherited = clips.get(node.parent as usize).copied().unwrap_or(0);
        if !grouped && let Some(start) = starts.get_mut(index) { *start = written; }
        if is_object(node) { continue; }
        if VIEWPORT && !grouped && let Some(run) = viewport_run(node, laid, whole, previous, index) {
            written = copy_run(out, written, run, inherited)?;
            continue;
        }
        let mut outer = layout.nodes.get(node.parent as usize).and_then(|p| p.clip);
        // Only intersect clips in the same coordinate system and filter layer.
        if let Some(root) = root && !leaving {
            outer = None;
            let mut parent = node.parent as usize;
            while let Some(ancestor) = screen.nodes.get(parent) {
                if ancestor.style.clip && let Some(box_) = layout.nodes.get(parent) {
                    outer = inuit_layout::clipped(outer, box_.rect);
                }
                if parent == root { break; }
                parent = ancestor.parent as usize;
            }
        }
        // This clip applies to the composited result, before entering any
        // new coordinate system. An unclipped parent may overflow freely.
        if VIEWPORT && !leaving && (node.style.opacity == 0. || visible(local_view, outer).is_none()) {
            if node.style.isolated() { collapsed = Some(index); }
            continue;
        }
        if node.style.isolated() {
            let slot = out.get_mut(written).ok_or(Full { needed: (written + 1) * 64 })?;
            written += 1;
            if leaving {
                depth -= 1;
                (root, local_view) = *saved.get(depth).expect("paired group");
                *slot = DrawRecord::end();
                continue;
            }
            let clip = outer.map_or(local_view, |r| [r.x, r.y, r.w, r.h]);
            *slot = DrawRecord { op: op::BEGIN | inherited << 8, border: node.style.opacity,
                extra: u32::from(node.style.blur), ..DrawRecord::fill(whole, clip, 1) };
            *saved.get_mut(depth).ok_or(Full { needed: usize::MAX })? = (root, local_view);
            if node.style.transformed() {
                let Some(map) = mapping(screen, layout, index) else {
                    collapsed = Some(index);
                    written -= 1;
                    continue;
                };
                slot.color = 2;
                slot.rect = map.linear;
                slot.detail = [map.offset[0], map.offset[1], 0., 0.];
                let v = map.bounds(Rect::new(0., 0., layout.width, layout.height)).inflated(1., 1.);
                local_view = [v.x, v.y, v.w, v.h];
            }
            depth += 1;
            if node.style.blur != 0 || node.style.transformed() {
                root = Some(index);
                inherited = 0;
                outer = None;
            }
        }
        let [x, y, w, h] = [laid.rect.x, laid.rect.y, laid.rect.w, laid.rect.h];
        let empty = laid.rect.is_empty();
        if empty && !(VIEWPORT && zero_width_ink(node, laid)) { continue; }
        if VIEWPORT {
            if distant_row(node, laid, screen.scale, local_view) { continue; }
        } else if offscreen(node, laid.rect, screen.scale, local_view) {
            continue;
        }
        let local = if root.is_none() { laid.clip } else if node.style.clip {
            inuit_layout::clipped(outer, laid.rect)
        } else { outer };
        let ink_view = if VIEWPORT { visible(local_view, local) } else { Some(Rect::ZERO) };
        let has_box = !empty && (!VIEWPORT || visible(local_view, outer).is_some_and(|v| box_visible(node, laid.rect, screen.scale, v)));
        if !has_box && (ink_view.is_none() || (laid.text.is_none() && laid.caret.is_none())) {
            continue;
        }
        // A cover that moved may reveal a whole node or just a few glyphs.
        // The last cached run can include the previous frame's table. Indices
        // depend on which boxes survive compaction, so rebuild effect draws.
        let camera = node.mesh_camera();
        if !VIEWPORT && !grouped && camera.is_none() && node.kind != Kind::Image && !node.style.border_dashed && let Some(Some(run)) = previous.get(index)
            && let (run, _) = split_effects(run) && !run.is_empty() && node.style.gradient.is_none()
            && node.style.shadow.is_none()
            && !run.iter().any(|r| matches!(r.operation(), op::EFFECT | op::BEGIN | op::MESH))
            && laid.text.is_none_or(|text| run.iter().filter(|r| r.operation() == op::BLIT).count() == text.glyphs.len())
        {
            written = copy_run(out, written, run, inherited)?;
            continue;
        }
        let mut push = |record: DrawRecord| -> Result<(), Full> {
            if record.op == op::RECT && alpha(record.color) == 0 && record.border == 0.0 {
                return Ok(());
            }
            let slot = out.get_mut(written).ok_or(Full { needed: (written + 1) * core::mem::size_of::<DrawRecord>() })?;
            *slot = record;
            slot.op |= inherited << 8;
            written += 1;
            Ok(())
        };
        let clip = local.map_or(local_view, |clip| [clip.x, clip.y, clip.w, clip.h]);
        let rect = laid.rect;
        let style = node.style;
        let short = rect.w.min(rect.h) / 2.0;
        let radii = style.corners.unwrap_or([style.corner_radius; 4])
            .map(|radius| radius.min(short).max(0.0));
        let sides = style.borders().map(|width| width.min(short));
        let visible_border = ring_count_through(sides) > 0 && style.border_color & 0xff != 0;
        if has_box && let Some(shadow) = style.shadow {
            let [dx, dy] = shadow.offset;
            let b = shadow.blur;
            push(DrawRecord {
                op: op::EFFECT, color: index as u32,
                rect: [x + dx - b, y + dy - b, w + 2. * b, h + 2. * b],
                clip: outer.map_or(local_view, |r| [r.x, r.y, r.w, r.h]),
                detail: radii,
                // A temporary tag until compaction. A merged border is always opaque.
                extra: SHADOW, border: 0.,
            })?;
        }
        if has_box && node.kind == Kind::Divider {
            push(DrawRecord::fill([rect.x, rect.y, rect.w, rect.h], clip, style.border_color))?;
        } else if has_box {
            let drawn = [rect.x, rect.y, rect.w, rect.h];
            // The ring of a border, of the width `width`, drawn only inside `within`.
            let ring = |width: f32, within: [f32; 4]| DrawRecord {
                op: op::RECT,
                color: 0,
                rect: drawn,
                clip: within,
                detail: radii,
                extra: style.border_color,
                border: width,
            };
            // The part of the clip of the node that the border on `side` covers.
            let strip = |side: usize, width: f32| {
                let [x, y, w, h] = drawn;
                let over = match side {
                    0 => Rect::new(x, y, w, width),
                    1 => Rect::new(x + w - width, y, width, h),
                    2 => Rect::new(x, y + h - width, w, width),
                    _ => Rect::new(x, y, width, h),
                };
                over.intersect(Rect::new(clip[0], clip[1], clip[2], clip[3])).filter(|part| !part.is_empty()).map(|part| [part.x, part.y, part.w, part.h])
            };
            // A border as wide and opaque on every side is drawn with the fill, as one.
            let merged = camera.is_none() && !style.border_dashed && visible_border && even_through(sides) && style.border_color & 0xff == 255
                && (style.background.is_some() || style.gradient.is_some());
            if let Some(background) = style.gradient.map(|_| index as u32).or(style.background) {
                if node.focus_ring {
                    let width = FOCUS_WIDTH * screen.scale;
                    // A field clips its own text, but only ancestors clip the outline.
                    push(DrawRecord {
                        op: op::RECT,
                        color: 0,
                        rect: [rect.x - width, rect.y - width, rect.w + 2.0 * width, rect.h + 2.0 * width],
                        clip: outer.map_or(local_view, |r| [r.x, r.y, r.w, r.h]),
                        detail: radii.map(|r| r + width),
                        extra: 0x3b82f6ff,
                        border: width,
                    })?;
                }
                // A border lies over the fill of its own box, as a style sheet
                // draws it: one that is translucent shows the box under it
                // and not what lies behind the box. So the fill covers the
                // whole box, and the rings of the border are drawn alone, over it.
                push(DrawRecord {
                    op: if style.gradient.is_some() { op::EFFECT } else { op::RECT },
                    color: background,
                    rect: drawn,
                    clip,
                    detail: radii,
                    extra: if merged { style.border_color } else { 0 },
                    border: if merged { sides[0] } else { 0.0 },
                })?;
            }
            if let Some(camera) = camera {
                push(mesh::draw(index, drawn, clip, radii[0], camera))?;
            }
            if visible_border && !merged {
                // A box without a fill still draws its border, over a fill that shows nothing.
                if style.border_dashed {
                    dash::paint(rect, clip, sides, radii, style.border_color, masks, scratch, &mut push)?;
                } else if even_through(sides) {
                    push(ring(sides[0], clip))?;
                } else {
                    for (side, width) in sides.iter().enumerate().filter(|(_, width)| **width > 0.0) {
                        if let Some(within) = strip(side, *width) {
                            push(ring(*width, within))?;
                        }
                    }
                }
            }
        }
        if has_box && node.kind == Kind::Image && !node.src.is_empty() {
            if node.src.starts_with("path:") {
                let commands = screen.paths.binary_search_by_key(&(index as u32), |p| p.0)
                    .ok().and_then(|i| screen.paths.get(i)).ok_or(Full { needed: usize::MAX })?.1;
                let paint = path::image_paint(node, screen.scale);
                let draw = path::image(commands, paint, rect, style.color, masks, scratch, &mut recent_paths)?;
                push(DrawRecord { clip, ..draw })?;
            } else if let Some((page, width, height)) = images.image(node.src) {
                push(place_through(node.style.fit, rect, width.max(1) as f32, height.max(1) as f32, clip, page, node.style.corner_radius))?;
            }
        }
        let Some(ink_view) = ink_view else { continue };
        let mut push = |record: DrawRecord| {
            if VIEWPORT && record.op == op::RECT {
                let [x, y, w, h] = record.rect;
                if visible_through(Rect::new(x, y, w, h).inflated(0.5, 0.5), ink_view, None).is_none() {
                    return Ok(());
                }
            }
            push(record)
        };
        // The highlight of a selection goes under the glyphs, the caret and
        // the underline of a composition over them.
        let caret = laid.caret;
        if let Some(caret) = caret {
            let (from, to) = (round(caret.anchor_x.min(caret.x)), round(caret.anchor_x.max(caret.x)));
            let selection = inuit_inaug::field_ink(style.color, true);
            if !laid.cells().is_empty() {
                for rect in selections(screen, node, laid, false) { push(DrawRecord::fill(rect, clip, selection))?; }
            } else if to > from {
                push(DrawRecord::fill([from, round(caret.top), to - from, round(caret.bottom) - round(caret.top)], clip, selection))?;
            }
        }
        if let Some(text) = laid.text.filter(|_| has_glyph_ink(node)) {
            // Snap the block once, not each line. Measured baselines already
            // include fractional line advances and subtract half the font gap.
            let aligned = if node.kind == Kind::Text && node.inline.is_empty() {
                masks.aligned_line_gap(style.family, style.font_weight, style.axes)
                    .map(|gap| round(laid.text_origin.1) + gap * style.font_size * 0.5)
            } else { None };
            for line in link_lines(node, laid, screen.scale) { push(DrawRecord { clip, ..line })?; }
            let placeholder = node.muted.then(|| node.placeholder_color.unwrap_or_else(|| inuit_inaug::field_ink(style.color, false)));
            for (glyph, span) in glyph_spans(node, laid, text) {
                let ink = span.map_or(style.color, |s| s.color);
                if alpha(ink) == 0 && !node.muted { continue; }
                let (size, weight, family, axes) = if let Some(s) = span {
                    let family = if text.cells().is_empty() { style.family } else { s.family };
                    (s.font_size, s.font_weight, family, s.axes)
                } else {
                    (style.font_size, style.font_weight, style.family, style.axes)
                };
                let mask = if VIEWPORT && !quarter_pixels {
                    let instance = (size, weight, family, axes);
                    if font != Some(instance) {
                        recent.fill(None);
                        font = Some(instance);
                    }
                    let key = (glyph.glyph, glyph.fallback);
                    let slot = recent.get_mut(usize::from(glyph.glyph) % 32).expect("bounded mask slot");
                    match *slot {
                        Some((found, mask)) if found == key => mask,
                        _ => {
                            let mask = masks.variable_mask(glyph, size, weight, family, axes, scratch)?;
                            *slot = Some((key, mask));
                            mask
                        }
                    }
                } else {
                    masks.variable_mask(glyph, size, weight, family, axes, scratch)?
                };
                if mask.is_empty() {
                    continue;
                }
                let baseline = match aligned {
                    Some(top) => inuit_core::math::floor(top + glyph.baseline),
                    None => round(laid.text_origin.1 + glyph.baseline),
                };
                let y = (baseline as i32).saturating_sub(mask.top) as f32;
                if VIEWPORT && outside(y, mask.height as f32, 0., ink_view.y, ink_view.h) { continue; }
                let pen = if quarter_pixels && mask.page & inuit_text::GlyphMask::PICTURE == 0 {
                    round(laid.text_origin.0) + inuit_core::math::floor(glyph.x)
                } else {
                    round(laid.text_origin.0 + glyph.x)
                };
                let x = (pen as i32).saturating_add(mask.left) as f32;
                if VIEWPORT && outside(x, mask.width as f32, 0., ink_view.x, ink_view.w) { continue; }
                push(DrawRecord {
                    op: op::BLIT,
                    color: placeholder.unwrap_or(ink),
                    rect: [x, y, mask.width as f32, mask.height as f32],
                    clip,
                    detail: [mask.x as f32, mask.y as f32, mask.width as f32, mask.height as f32],
                    extra: mask.page,
                    border: 0.0,
                })?;
            }
        }
        // The caret is a bar as wide as a device pixel after the character it
        // follows. The text being composed is underlined at the foot of the line.
        if let Some(caret) = caret {
            let thickness = round(screen.scale.max(1.0));
            let bottom = round(caret.bottom);
            if !laid.cells().is_empty() && node.caret.is_some_and(|c| c.marked.is_some()) {
                for [x, y, w, h] in selections(screen, node, laid, true) {
                    push(DrawRecord::fill([x, y + h - thickness, w, thickness], clip, style.color))?;
                }
            } else if let Some((from, to)) = caret.marked {
                let left = round(from);
                let width = round(to) - left;
                if width > 0. {
                    push(DrawRecord::fill([left, bottom - thickness, width, thickness], clip, style.color))?;
                }
            }
            push(DrawRecord::fill([round(caret.x), round(caret.top), thickness, bottom - round(caret.top)], clip, style.color))?;
        }
    }
    let runs = starts.len().min(screen.nodes.len());
    save(starts, if grouped { &[] } else { &out[..written] });
    let count = hidden::compact(out.split_at_mut(written).0, starts.split_at_mut(runs).0);
    let (draws, table) = out.split_at_mut(count);
    let mut entries = 0;
    if clip_count != 0 {
        for (node, laid) in screen.nodes.iter().zip(layout.nodes) {
            if node.child_count == 0 { continue; }
            let Some(radii) = clip_radii(node) else { continue };
            let parent = if node.style.blur != 0 || node.style.transformed() { 0 } else {
                clips.get(node.parent as usize).copied().unwrap_or(0)
            };
            let r = laid.rect;
            let slot = table.get_mut(entries).ok_or(Full { needed: (count + entries + 1) * 64 })?;
            *slot = DrawRecord::rounded_clip([r.x, r.y, r.w, r.h], radii, parent);
            entries += 1;
        }
    }
    for draw in draws.iter_mut().filter(|r| matches!(r.operation(), op::EFFECT | op::MESH)) {
        let node = screen.nodes.get(draw.color as usize).expect("effect or mesh names its node");
        if draw.operation() == op::MESH {
            let first = entries;
            for face in mesh::faces(screen, node) {
                let slot = table.get_mut(entries).ok_or(Full { needed: (count + entries + 1) * 64 })?;
                *slot = face;
                entries += 1;
            }
            draw.color = first as u32;
            draw.detail[3] = (entries - first) as f32;
            continue;
        }
        let style = node.style;
        let slot = table.get_mut(entries).ok_or(Full { needed: (count + entries + 1) * 64 })?;
        *slot = if draw.extra == SHADOW {
            draw.extra = 0;
            let shadow = style.shadow.expect("shadow draw names its caster");
            DrawRecord::shadow(shadow.offset, shadow.blur, shadow.color)
        } else {
            let gradient = style.gradient.expect("gradient draw names its box");
            let [dx, dy] = gradient.direction;
            let [_, _, w, h] = draw.rect;
            if [dx, dy] == [0, 0] {
                DrawRecord::radial_gradient([w / 2., h / 2.], w.min(h) / 2., gradient.from, gradient.to)
            } else {
                let points = [if dx < 0 { w } else { 0. }, if dy < 0 { h } else { 0. },
                              if dx > 0 { w } else { 0. }, if dy > 0 { h } else { 0. }];
                DrawRecord::linear_gradient(points, gradient.from, gradient.to)
            }
        };
        draw.color = entries as u32;
        entries += 1;
    }
    Ok(count + entries)
}
