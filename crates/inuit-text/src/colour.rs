//! An sbix strike gives the bottom left of a PNG relative to the pen.

use crate::{Face, GlyphMask};
use inuit_core::math::{ceil, round};
use inuit_image::Image;
use ttf_parser::GlyphId;

pub(super) fn read(face: &Face<'_>, glyph: u16, px: f32) -> Option<(GlyphMask, Image)> {
    let strike = face.face.tables().sbix?.best_strike(ceil(px) as u16)?;
    let bitmap = strike.get(GlyphId(glyph))?;
    if bitmap.pixels_per_em == 0 {
        return None;
    }
    let image = inuit_image::decode(bitmap.data).ok()?;
    let scale = px / f32::from(bitmap.pixels_per_em);
    let mask = GlyphMask {
        left: round(f32::from(bitmap.x) * scale) as i32,
        top: round((f32::from(bitmap.y) + image.height as f32) * scale) as i32,
        width: round(image.width as f32 * scale) as u32,
        height: round(image.height as f32 * scale) as u32,
        ..GlyphMask::EMPTY
    };
    Some((mask, image))
}
