//! Reads PNG and JPEG pictures, without an operating system.
//!
//! A picture comes out as red, green, blue and alpha bytes for each pixel, a
//! row at a time. PNG is read here, with a library only to unpack its
//! compressed data. JPEG is read with `zune-jpeg`. Both need an allocator and
//! nothing else.
//!
//! PNG accepts 8- and 16-bit samples in ordinary or Adam7 order. It keeps
//! the high byte of each 16-bit sample after matching transparency.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod png;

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
        return png::decode(&bytes[8..]);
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
