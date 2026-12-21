//! Reads PNG and JPEG pictures, without an operating system.
//!
//! A picture comes out as red, green, blue and alpha bytes for each pixel, a
//! row at a time. PNG is read here, with a library only to unpack its
//! compressed data. JPEG is read with `zune-jpeg`. Both need an allocator and
//! nothing else.
//!
//! What is read is what a card needs. A PNG that is not read is refused by
//! name: one with 16-bit samples, with fewer than 8 bits to a sample, or one
//! written in interlaced order.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

/// A picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and alpha for each pixel, a row at a time.
    pub pixels: Vec<u8>,
}

/// Why a picture could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    /// The bytes are neither a PNG nor a JPEG picture.
    UnknownFormat,
    /// The picture is of a kind that is not read.
    NotSupported(&'static str),
    /// The picture is cut short or does not follow its format.
    Damaged(&'static str),
}

/// Reads a picture from a PNG or a JPEG file.
pub fn decode(bytes: &[u8]) -> Result<Image, ImageError> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return png(bytes);
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        return jpeg(bytes);
    }
    Err(ImageError::UnknownFormat)
}

/// Reads a JPEG file. Its samples come out as red, green and blue.
fn jpeg(bytes: &[u8]) -> Result<Image, ImageError> {
    let mut decoder = zune_jpeg::JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(bytes));
    let samples = decoder
        .decode()
        .map_err(|_| ImageError::Damaged("a JPEG that could not be read"))?;
    let info = decoder.info().ok_or(ImageError::Damaged("a JPEG without a size"))?;
    let (width, height) = (info.width as u32, info.height as u32);
    let count = width as usize * height as usize;
    let mut pixels = Vec::with_capacity(count * 4);
    match samples.len() {
        size if size == count => {
            for sample in &samples {
                pixels.extend_from_slice(&[*sample, *sample, *sample, 255]);
            }
        }
        size if size == count * 3 => {
            for pixel in samples.chunks_exact(3) {
                pixels.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        _ => return Err(ImageError::NotSupported("a JPEG with four components")),
    }
    Ok(Image { width, height, pixels })
}

/// Reads a PNG file of 8-bit samples in the ordinary order.
fn png(bytes: &[u8]) -> Result<Image, ImageError> {
    let word = |at: usize| -> usize {
        u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize
    };
    let mut header: Option<(usize, usize, u8)> = None;
    let mut palette: &[u8] = &[];
    let mut transparency: &[u8] = &[];
    let mut zipped = Vec::new();
    let mut at = 8;
    while at + 12 <= bytes.len() {
        let length = word(at);
        let kind = &bytes[at + 4..at + 8];
        let Some(data) = bytes.get(at + 8..at + 8 + length) else {
            return Err(ImageError::Damaged("a PNG part that is cut short"));
        };
        match kind {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err(ImageError::Damaged("a PNG header that is cut short"));
                }
                if data[8] != 8 {
                    return Err(ImageError::NotSupported("a PNG whose samples are not 8 bits"));
                }
                if data[12] != 0 {
                    return Err(ImageError::NotSupported("an interlaced PNG"));
                }
                header = Some((word(at + 8), word(at + 12), data[9]));
            }
            b"PLTE" => palette = data,
            b"tRNS" => transparency = data,
            b"IDAT" => zipped.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + length;
    }
    let Some((width, height, colour)) = header else {
        return Err(ImageError::Damaged("a PNG without a header"));
    };
    let channels = match colour {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err(ImageError::NotSupported("a PNG with an unknown colour type")),
    };
    if width == 0 || height == 0 || width > 65535 || height > 65535 {
        return Err(ImageError::NotSupported("a PNG with no size, or one too large"));
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&zipped)
        .map_err(|_| ImageError::Damaged("PNG data that could not be unpacked"))?;
    let stride = width * channels;
    if raw.len() < height * (stride + 1) {
        return Err(ImageError::Damaged("PNG data that is shorter than its size"));
    }

    // Undo the filter of each row. A row is read against the row above it.
    let mut lines = vec![0u8; height * stride];
    let mut above = vec![0u8; stride];
    for row in 0..height {
        let start = row * (stride + 1);
        let (filter, source) = (raw[start], &raw[start + 1..start + 1 + stride]);
        let line = &mut lines[row * stride..(row + 1) * stride];
        for x in 0..stride {
            let left = if x >= channels { line[x - channels] } else { 0 };
            let up = above[x];
            let corner = if x >= channels { above[x - channels] } else { 0 };
            line[x] = match filter {
                0 => source[x],
                1 => source[x].wrapping_add(left),
                2 => source[x].wrapping_add(up),
                3 => source[x].wrapping_add(((u16::from(left) + u16::from(up)) / 2) as u8),
                4 => source[x].wrapping_add(paeth(left, up, corner)),
                _ => return Err(ImageError::Damaged("a PNG row with an unknown filter")),
            };
        }
        above.copy_from_slice(line);
    }

    let mut pixels = Vec::with_capacity(width * height * 4);
    for pixel in lines.chunks_exact(channels) {
        let rgba = match colour {
            0 => {
                let clear = transparency.len() >= 2 && u16::from(pixel[0]) == u16::from_be_bytes([transparency[0], transparency[1]]);
                let alpha = if clear { 0 } else { 255 };
                [pixel[0], pixel[0], pixel[0], alpha]
            }
            2 => {
                let clear = transparency.len() >= 6
                    && (0..3).all(|channel| u16::from(pixel[channel]) == u16::from_be_bytes([transparency[channel * 2], transparency[channel * 2 + 1]]));
                [pixel[0], pixel[1], pixel[2], if clear { 0 } else { 255 }]
            }
            3 => {
                let index = pixel[0] as usize * 3;
                let Some(colour) = palette.get(index..index + 3) else {
                    return Err(ImageError::Damaged("a PNG pixel outside its palette"));
                };
                [colour[0], colour[1], colour[2], transparency.get(pixel[0] as usize).copied().unwrap_or(255)]
            }
            4 => [pixel[0], pixel[0], pixel[0], pixel[1]],
            _ => [pixel[0], pixel[1], pixel[2], pixel[3]],
        };
        pixels.extend_from_slice(&rgba);
    }
    Ok(Image { width: width as u32, height: height as u32, pixels })
}

/// The filter of the PNG format: the nearer of the left, the upper and the
/// upper-left sample, chosen as the format's rule says.
fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let estimate = i32::from(left) + i32::from(up) - i32::from(corner);
    let (to_left, to_up, to_corner) =
        ((estimate - i32::from(left)).abs(), (estimate - i32::from(up)).abs(), (estimate - i32::from(corner)).abs());
    if to_left <= to_up && to_left <= to_corner {
        left
    } else if to_up <= to_corner {
        up
    } else {
        corner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paeth_takes_the_upper_sample_when_it_is_nearest() {
        // The estimate is 90: up is 10 away, the corner 60 and left 70.
        assert_eq!(paeth(20, 100, 30), 100);
    }

    /// A PNG of two pixels: red and blue. Its compressed data holds the rows
    /// unfiltered, so the file is written here by hand.
    fn two_pixels() -> Vec<u8> {
        fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(kind);
            out.extend_from_slice(data);
            out.extend_from_slice(&checksum(out, out.len() - data.len() - 4));
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut out, b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
        let rows = [0, 255, 0, 0, 0, 0, 255];
        let zipped = miniz_oxide::deflate::compress_to_vec_zlib(&rows, 6);
        chunk(&mut out, b"IDAT", &zipped);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    fn checksum(bytes: &[u8], from: usize) -> [u8; 4] {
        let mut sum = 0xffff_ffffu32;
        for byte in &bytes[from..] {
            sum ^= u32::from(*byte);
            for _ in 0..8 {
                let odd = sum & 1;
                sum >>= 1;
                if odd == 1 {
                    sum ^= 0xedb8_8320;
                }
            }
        }
        (!sum).to_be_bytes()
    }

    #[test]
    fn a_png_is_read() {
        let image = decode(&two_pixels()).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.pixels, [255, 0, 0, 255, 0, 0, 255, 255]);
    }

    #[test]
    fn other_bytes_are_refused_by_name() {
        assert_eq!(decode(b"not a picture"), Err(ImageError::UnknownFormat));
        let mut bytes = two_pixels();
        bytes[24] = 16;
        assert_eq!(decode(&bytes), Err(ImageError::NotSupported("a PNG whose samples are not 8 bits")));
    }
}
