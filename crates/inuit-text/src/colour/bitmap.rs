//! Both sbix and ttf-parser's CBDT images give the bottom left relative to the pen.

use crate::{Face, GlyphMask};
use inuit_core::math::{ceil, round};
use inuit_image::Image;
use ttf_parser::{GlyphId, RasterGlyphImage, RasterImageFormat, Tag};

pub(super) fn read(face: &Face<'_>, glyph: u16, px: f32) -> Option<(GlyphMask, Image)> {
    if !px.is_finite() || px <= 0.0 || glyph >= face.face.number_of_glyphs() {
        return None;
    }
    let size = ceil(px) as u16;
    let tables = face.face.tables();
    let (x, y, ppem, image) = tables
        .sbix
        .and_then(|table| {
            let strike = table.best_strike(size)?;
            if let Some(bitmap) = strike.get(GlyphId(glyph)) {
                return decode(bitmap);
            }
            // ttf-parser handles PNG and its dupes, but doesn't expose JPEG records.
            let index = table
                .strikes
                .into_iter()
                .position(|s| s.pixels_per_em == strike.pixels_per_em)?;
            let data = face.face.raw_face().table(Tag::from_bytes(b"sbix"))?;
            let offsets = data.get(8..)?.as_chunks::<4>().0;
            let start = u32::from_be_bytes(*offsets.get(index)?) as usize;
            let end = if index + 1 < table.strikes.len() as usize {
                u32::from_be_bytes(*offsets.get(index + 1)?) as usize
            } else {
                data.len()
            };
            let (x, y, image) = jpeg(data.get(start..end)?, strike.len(), glyph)?;
            Some((x, y, strike.pixels_per_em, image))
        })
        .or_else(|| {
            let bitmap = tables.cbdt?.get(GlyphId(glyph), size)?;
            let cblc = face.face.raw_face().table(Tag::from_bytes(b"CBLC"))?;
            check_record(cblc, glyph, &bitmap)?;
            decode(bitmap)
        })?;
    if ppem == 0 {
        return None;
    }
    let scale = px / f32::from(ppem);
    let mask = GlyphMask {
        left: round(f32::from(x) * scale) as i32,
        top: round((f32::from(y) + image.height as f32) * scale) as i32,
        width: round(image.width as f32 * scale) as u32,
        height: round(image.height as f32 * scale) as u32,
        ..GlyphMask::EMPTY
    };
    Some((mask, image))
}

// ttf-parser reads only the starting offset. An empty entry would otherwise
// borrow the next glyph's metrics and image, including its embedded PNG length.
fn check_record(cblc: &[u8], glyph: u16, bitmap: &RasterGlyphImage<'_>) -> Option<()> {
    fn short(data: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_be_bytes(*data.get(at..)?.first_chunk()?))
    }
    fn long(data: &[u8], at: usize) -> Option<usize> {
        Some(u32::from_be_bytes(*data.get(at..)?.first_chunk()?) as usize)
    }

    // Use the selected ppem, not the requested size. For ties ttf-parser
    // takes the first strike covering this glyph, then the first matching index.
    let covers = |range: &[u8]| {
        u16::from_be_bytes([range[0], range[1]]) <= glyph
            && glyph <= u16::from_be_bytes([range[2], range[3]])
    };
    let strike = cblc
        .get(8..)?
        .chunks_exact(48)
        .take(long(cblc, 4)?)
        .find(|s| u16::from(s[44]) == bitmap.pixels_per_em && covers(&s[40..44]))?;
    let array = cblc.get(long(strike, 0)?..)?.get(..long(strike, 4)?)?;
    let entry = array
        .chunks_exact(8)
        .take(long(strike, 8)?)
        .find(|e| covers(e))?;
    let index = usize::from(glyph - short(entry, 0)?);
    let table = array.get(long(entry, 4)?..)?;
    let offsets = table.get(8..)?;
    let length = match short(table, 0)? {
        1 => long(offsets, 4 * index + 4)?.checked_sub(long(offsets, 4 * index)?)?,
        3 => usize::from(short(offsets, 2 * index + 2)?.checked_sub(short(offsets, 2 * index)?)?),
        4 => {
            // Sparse glyph/offset pairs end with a sentinel offset.
            let pairs = offsets.get(4..)?.as_chunks::<4>().0;
            let pair = pairs
                .windows(2)
                .take(long(offsets, 0)?)
                .find(|p| short(&p[0], 0) == Some(glyph))?;
            usize::from(short(&pair[1], 2)?.checked_sub(short(&pair[0], 2)?)?)
        }
        2 | 5 => long(offsets, 0)?,
        _ => return None,
    };
    let header = match short(table, 2)? {
        1 | 2 => 5,
        5 => 0,
        6 | 7 => 8,
        17 => 5 + 4,
        18 => 8 + 4,
        19 => 4,
        _ => return None,
    };
    (bitmap.data.len() <= length.checked_sub(header)?).then_some(())
}

fn decode(bitmap: RasterGlyphImage<'_>) -> Option<(i16, i16, u16, Image)> {
    let width = u32::from(bitmap.width);
    let height = u32::from(bitmap.height);
    if width == 0 || height == 0 {
        return None;
    }
    let image = match bitmap.format {
        RasterImageFormat::PNG if bitmap.data.starts_with(b"\x89PNG\r\n\x1a\n") => {
            let image = inuit_image::decode(bitmap.data).ok()?;
            if (image.width, image.height) != (width, height) {
                return None;
            }
            image
        }
        RasterImageFormat::BitmapPremulBgra32 => {
            if bitmap.data.len() != (width * height).checked_mul(4)? as usize {
                return None;
            }
            // Image stores straight RGBA. Round to the nearest channel value.
            let mut pixels = bitmap.data.to_vec();
            for pixel in pixels.as_chunks_mut::<4>().0 {
                let [b, g, r, a] = *pixel;
                let alpha = u16::from(a);
                let straight =
                    |c: u8| ((u16::from(c.min(a)) * 255 + alpha / 2) / alpha.max(1)) as u8;
                *pixel = [straight(r), straight(g), straight(b), a];
            }
            Image {
                width,
                height,
                pixels,
            }
        }
        _ => return None,
    };
    Some((bitmap.x, bitmap.y, bitmap.pixels_per_em, image))
}

fn jpeg(strike: &[u8], count: u16, mut glyph: u16) -> Option<(i16, i16, Image)> {
    let header = 4 + (usize::from(count) + 1) * 4;
    let offsets = strike.get(4..header)?.as_chunks::<4>().0;
    // Match Strike::get's ten-record limit and use the referenced glyph's origin.
    for _ in 0..10 {
        let index = usize::from(glyph);
        let start = u32::from_be_bytes(*offsets.get(index)?) as usize;
        let end = u32::from_be_bytes(*offsets.get(index + 1)?) as usize;
        if start < header {
            return None;
        }
        let record = strike.get(start..end)?;
        let data = record.get(8..)?;
        match record.get(4..8)? {
            b"dupe" => glyph = u16::from_be_bytes(data.try_into().ok()?),
            b"jpg " | b"jpeg" if data.starts_with(&[0xff, 0xd8]) => {
                let x = i16::from_be_bytes(record.get(..2)?.try_into().ok()?);
                let y = i16::from_be_bytes(record.get(2..4)?.try_into().ok()?);
                return Some((x, y, inuit_image::decode(data).ok()?));
            }
            _ => return None,
        }
    }
    None
}
