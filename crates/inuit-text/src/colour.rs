//! Colour glyphs use ordinary RGBA pictures. Bearings are relative to the
//! shaped pen; none of the picture dimensions replaces the font advance.

#[path = "colour/bitmap.rs"]
mod bitmap;
#[path = "colour/layers.rs"]
mod layers;

use crate::{Face, GlyphMask};
use alloc::vec::Vec;
use inuit_core::scratch::{Full, Scratch};
use inuit_image::Image;
use ttf_parser::GlyphId;

pub(super) fn read(
    face: &Face<'_>,
    glyph: u16,
    px: f32,
    scratch: &mut Scratch<'_>,
) -> Result<Option<(GlyphMask, Image)>, Full> {
    let id = GlyphId(glyph);
    if face.face.is_color_glyph(id)
        && let Some(image) = layers::read(face, id, px, scratch)?
    {
        return Ok(Some(image));
    }
    if let Some(doc) = face.face.glyph_svg_image(id) {
        let expanded;
        let bytes = if doc.data.starts_with(&[31, 139]) {
            expanded = gunzip(doc.data);
            expanded.as_deref().unwrap_or_default()
        } else {
            doc.data
        };
        if let Ok((image, left, top)) =
            inuit_image::decode_svg_glyph(bytes, glyph, face.face.units_per_em(), px)
        {
            return Ok(Some((
                GlyphMask {
                    left,
                    top,
                    width: image.width,
                    height: image.height,
                    ..GlyphMask::EMPTY
                },
                image,
            )));
        }
    }
    Ok(bitmap::read(face, glyph, px))
}

// OpenType SVG documents can be a single gzip member. Limit expansion before
// handing any XML to the image reader, even when the advertised size is small.
fn gunzip(data: &[u8]) -> Option<Vec<u8>> {
    let [31, 139, 8, flags, ..] = data else {
        return None;
    };
    if flags & 0xe0 != 0 {
        return None;
    }
    let (body, trailer) = data.split_last_chunk::<8>()?;
    let mut rest = body.get(10..)?;
    if flags & 4 != 0 {
        let (len, after) = rest.split_first_chunk::<2>()?;
        rest = after.get(usize::from(u16::from_le_bytes(*len))..)?;
    }
    for bit in [8, 16] {
        if flags & bit != 0 {
            rest = rest.get(rest.iter().position(|b| *b == 0)? + 1..)?;
        }
    }
    if flags & 2 != 0 {
        rest = rest.get(2..)?;
    }
    let (crc, size) = trailer.split_first_chunk::<4>()?;
    let size = u32::from_le_bytes(size.try_into().ok()?) as usize;
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }
    let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(rest, size).ok()?;
    let mut sum = !0u32;
    for b in &bytes {
        sum ^= u32::from(*b);
        for _ in 0..8 {
            sum = (sum >> 1) ^ (0xedb88320 & (sum & 1).wrapping_neg());
        }
    }
    (bytes.len() == size && !sum == u32::from_le_bytes(*crc)).then_some(bytes)
}
