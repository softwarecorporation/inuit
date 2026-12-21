//! The scene of a screen: a flat list of drawing records.
//!
//! Every visible thing is one [`DrawRecord`] of 64 bytes. A record holds
//! numbers only: no pointer, no handle and no code. The same list feeds the
//! graphics processor through [`inuit-gpu`] and the processor's twin in
//! [`inuit-soft`], so both draw the same picture from the same data.
//!
//! A record is one of two kinds. A rectangle has a fill, a border and a corner
//! radius for each corner. A blit copies a glyph's mask out of a page of masks
//! and colours it. Every record names the rectangle it is confined to.
//!
//! [`inuit-gpu`]: https://github.com/softwarecorporation/inuit

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]

use inuit_core::math::round;
use inuit_core::scratch::{Full, Scratch};
use inuit_core::tree::{Kind, Screen};
use inuit_layout::Layout;
use inuit_text::MaskSource;

/// What kind of drawing a record describes.
pub mod op {
    /// A filled rectangle with a border and rounded corners.
    pub const RECT: u32 = 1;
    /// A glyph's mask, copied from a page and coloured.
    pub const BLIT: u32 = 2;
}

/// One thing to draw. All lengths are in device pixels.
///
/// The record has the layout of a C structure, so a guest that is not written
/// in Rust can read it as 16 words of 32 bits.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct DrawRecord {
    /// One of [`op::RECT`] and [`op::BLIT`].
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
    /// For a rectangle, the width of its border. For a blit, zero.
    pub border: f32,
}

const _: () = assert!(core::mem::size_of::<DrawRecord>() == 64);

impl DrawRecord {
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

/// Turns a laid-out screen into drawing records.
///
/// The records go into `out`, in the order they are drawn: a box before what
/// is inside it. `masks` gives the mask of each glyph and may add pages as it
/// goes. The result is how many records were written.
pub fn build(
    screen: &Screen<'_>,
    layout: &Layout<'_>,
    masks: &mut impl MaskSource,
    scratch: &mut Scratch<'_>,
    out: &mut [DrawRecord],
) -> Result<usize, Full> {
    let whole = [0.0, 0.0, layout.width, layout.height];
    let mut written = 0usize;
    let mut push = |record: DrawRecord| -> Result<(), Full> {
        match out.get_mut(written) {
            Some(slot) => {
                *slot = record;
                written += 1;
                Ok(())
            }
            None => Err(Full { needed: (written + 1) * core::mem::size_of::<DrawRecord>() }),
        }
    };
    for (index, node) in screen.nodes.iter().enumerate() {
        let Some(laid) = layout.nodes.get(index) else { continue };
        let clip = laid.clip.map_or(whole, |clip| [clip.x, clip.y, clip.w, clip.h]);
        let rect = laid.rect;
        let style = node.style;
        if rect.w <= 0.0 || rect.h <= 0.0 {
            continue;
        }
        if node.kind == Kind::Divider {
            push(DrawRecord::fill([rect.x, rect.y, rect.w, rect.h], clip, style.border_color))?;
        } else if let Some(background) = style.background {
            let short = rect.w.min(rect.h) / 2.0;
            let radius = style.corner_radius.min(short).max(0.0);
            let border = style.border_width.min(short);
            let visible_border = border > 0.0 && style.border_color & 0xff != 0;
            push(DrawRecord {
                op: op::RECT,
                color: background,
                rect: [rect.x, rect.y, rect.w, rect.h],
                clip,
                detail: [radius; 4],
                extra: if visible_border { style.border_color } else { 0 },
                border: if visible_border { border } else { 0.0 },
            })?;
        }
        let Some(text) = laid.text else { continue };
        for glyph in text.glyphs {
            let mask = masks.mask(glyph.glyph, style.font_size, style.font_weight, scratch)?;
            if mask.is_empty() {
                continue;
            }
            let x = round(laid.text_origin.0 + glyph.x) as i32 + mask.left;
            let y = round(laid.text_origin.1 + glyph.baseline) as i32 - mask.top;
            let color = if node.muted { (style.color & 0xffff_ff00) | ((style.color & 0xff) / 2).max(1) } else { style.color };
            push(DrawRecord {
                op: op::BLIT,
                color,
                rect: [x as f32, y as f32, mask.width as f32, mask.height as f32],
                clip,
                detail: [mask.x as f32, mask.y as f32, mask.width as f32, mask.height as f32],
                extra: mask.page,
                border: 0.0,
            })?;
        }
    }
    Ok(written)
}
