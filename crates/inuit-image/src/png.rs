use super::{Image, ImageError};
use ImageError::{Damaged, NotSupported};
use alloc::vec::Vec;
use miniz_oxide::inflate::{
    TINFLStatus,
    core::{DecompressorOxide, decompress, inflate_flags::*},
};

// First column, first row, column step and row step.
const ADAM7: &[[u8; 4]] = &[
    [0, 0, 8, 8],
    [4, 0, 8, 8],
    [0, 4, 4, 8],
    [2, 0, 4, 4],
    [0, 2, 2, 4],
    [1, 0, 2, 2],
    [0, 1, 1, 2],
];
const TOO_LARGE: ImageError = NotSupported("a PNG too large to decode");

pub(super) fn decode(mut bytes: &[u8]) -> Result<Image, ImageError> {
    let (kind, header) = chunk(&mut bytes)?;
    if kind != b"IHDR" || header.len() != 13 || header[10..12] != [0, 0] || header[12] > 1 {
        return Err(Damaged("an invalid PNG header"));
    }
    let (width, height) = (word(header), word(&header[4..]));
    if width == 0 || height == 0 || width > 65535 || height > 65535 {
        return Err(TOO_LARGE);
    }
    let (depth, colour) = (header[8], header[9]);
    let channels = match (colour, depth) {
        (0 | 3, 1 | 2 | 4 | 8) | (0, 16) => 1,
        (2, 8 | 16) => 3,
        (4, 8 | 16) => 2,
        (6, 8 | 16) => 4,
        _ => return Err(Damaged("an invalid PNG colour type or depth")),
    };
    let sample = usize::from(depth / 8);
    let bits = channels * usize::from(depth);
    let bpp = bits.div_ceil(8);
    let stride = |x: usize, dx| ((width - x).div_ceil(dx) * bits).div_ceil(8);
    let passes = if header[12] == 1 {
        ADAM7
    } else {
        &[[0, 0, 1, 1]]
    };
    let count = width * height;
    let expected = match inuit_inaug::png_size(width, height, bits, passes) {
        Some(0) => return Err(TOO_LARGE),
        Some(size) => size,
        None => {
            const LIMIT: usize = 128 * 1024 * 1024;
            if count >= LIMIT / 4 {
                return Err(TOO_LARGE);
            }
            let size: usize = passes
                .iter()
                .map(|pass| pass.map(usize::from))
                .filter(|&[x, _, _, _]| x < width)
                .map(|[x, y, dx, dy]| (1 + stride(x, dx)) * height.saturating_sub(y).div_ceil(dy))
                .sum();
            if count * 4 + size + 1 > LIMIT {
                return Err(TOO_LARGE);
            }
            size
        }
    };
    let mut raw = Vec::new();
    let mut palette: &[u8] = &[];
    let mut transparency = None;
    let mut inflater = DecompressorOxide::new();
    let mut written = 0;
    let mut done = false;
    let mut after_data = false;
    loop {
        let (kind, data) = chunk(&mut bytes)?;
        match kind {
            b"PLTE" => {
                if !raw.is_empty()
                    || !palette.is_empty()
                    || transparency.is_some()
                    || matches!(colour, 0 | 4)
                    || !(3..=768).contains(&data.len())
                    || data.len() % 3 != 0
                    || (colour == 3 && data.len() / 3 > 1 << depth)
                {
                    return Err(Damaged("an invalid PNG palette"));
                }
                palette = data;
            }
            b"tRNS" => {
                let valid = match colour {
                    0 | 2 => data.len() == channels * 2,
                    3 => !palette.is_empty() && data.len() <= palette.len() / 3,
                    _ => false,
                };
                if !raw.is_empty() || transparency.is_some() || !valid {
                    return Err(Damaged("invalid PNG transparency"));
                }
                transparency = Some(data);
            }
            b"IDAT" => {
                if after_data || (colour == 3 && palette.is_empty()) || (done && !data.is_empty()) {
                    return Err(Damaged("misplaced PNG data"));
                }
                if raw.is_empty() {
                    // Leave one spare byte so miniz can request a split end-of-block
                    // marker even after the last pixel filled the expected space.
                    raw = buffer(expected + 1)?;
                }
                if data.is_empty() {
                    continue;
                }
                let flags = TINFL_FLAG_PARSE_ZLIB_HEADER
                    | TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF
                    | TINFL_FLAG_HAS_MORE_INPUT;
                let (status, read, n) = decompress(&mut inflater, data, &mut raw, written, flags);
                written += n;
                if read != data.len()
                    || !matches!(status, TINFLStatus::NeedsMoreInput | TINFLStatus::Done)
                {
                    return Err(Damaged("invalid or excess compressed PNG data"));
                }
                done = status == TINFLStatus::Done;
            }
            b"IEND" => {
                if !data.is_empty() || !bytes.is_empty() || !done || written != expected {
                    return Err(Damaged("invalid PNG ending or data length"));
                }
                break;
            }
            b"IHDR" => return Err(Damaged("a repeated PNG header")),
            _ if kind[0].is_ascii_uppercase() => {
                return Err(NotSupported("an unknown critical PNG chunk"));
            }
            _ => after_data = !raw.is_empty(),
        }
    }

    if colour == 6 && depth == 8 && header[12] == 0
        && inuit_inaug::png_compact(&mut raw[..written], width, height)
    {
        raw.truncate(count * 4);
        return Ok(Image { width: width as u32, height: height as u32, pixels: raw });
    }

    // PNG §11.3.1.1: ignore unused high bits of each 16-bit key sample.
    // Match the unpacked pixel bytes, before scaling greys or stripping 16-bit samples.
    let mut key = [0; 3];
    let transparency = match transparency {
        Some(data) if colour != 3 && depth < 16 => {
            for (dst, pair) in key.iter_mut().zip(data.as_chunks::<2>().0) {
                *dst = pair[1] & (255 >> (8 - depth));
            }
            &key[..channels]
        }
        other => other.unwrap_or_default(),
    };

    // Packed greys form a small palette too. Match tRNS before scaling.
    let mut colors = [[0; 4]; 16];
    let entries = if depth >= 8 {
        0
    } else if colour == 3 {
        palette.len() / 3
    } else {
        1 << depth
    };
    let colors = &mut colors[..entries];
    for (i, color) in colors.iter_mut().enumerate() {
        *color = rgba(&[i as u8], colour, 1, palette, transparency)?;
        if colour == 0 {
            color[..3].fill((i * 255 / (entries - 1)) as u8);
        }
    }
    let mut pixels = buffer(count * 4)?;
    let mut rest = raw.as_mut_slice();
    for pass in passes {
        let [x, y, dx, dy] = pass.map(usize::from);
        if x >= width {
            continue;
        }
        let stride = stride(x, dx);
        let mut above: &[u8] = &[];
        for row in (y..height).step_by(dy) {
            let (line, tail) = rest.split_at_mut(stride + 1);
            rest = tail;
            let filter = line[0];
            let line = &mut line[1..];
            unfilter(filter, line, above, bpp)?;
            let out = &mut pixels.as_chunks_mut::<4>().0[row * width + x..(row + 1) * width];
            match colour {
                _ if depth < 8 => packed_row(line, depth, colors, out, dx)?,
                0 | 2 if !transparency.is_empty() && inuit_inaug::png_keyed(line, transparency, out, dx) => {}
                // Avoid a call per row on narrow images, including their short Adam7 passes.
                0 if width >= 16 && transparency.is_empty() && inuit_inaug::png_alpha(line, depth, colour, out, dx) => {}
                2 if depth == 16 && width >= 16 && transparency.is_empty() && inuit_inaug::png_alpha(line, depth, colour, out, dx) => {}
                4 | 6 if inuit_inaug::png_alpha(line, depth, colour, out, dx) => {}
                _ => {
                    for (dst, pixel) in out.iter_mut().step_by(dx).zip(line.chunks_exact(bpp)) {
                        *dst = rgba(pixel, colour, sample, palette, transparency)?;
                    }
                }
            }
            above = line;
        }
    }
    Ok(Image {
        width: width as u32,
        height: height as u32,
        pixels,
    })
}

fn packed_row(
    line: &[u8],
    depth: u8,
    colors: &[[u8; 4]],
    out: &mut [[u8; 4]],
    step: usize,
) -> Result<(), ImageError> {
    let invalid = Damaged("a PNG pixel outside its palette");
    if let Some(valid) = inuit_inaug::png_row(line, depth, colors, out, step) {
        return valid.then_some(()).ok_or(invalid);
    }
    let depth = usize::from(depth);
    for (i, dst) in out.iter_mut().step_by(step).enumerate() {
        let bit = i * depth;
        let index = (line[bit / 8] >> (8 - depth - bit % 8)) & ((1 << depth) - 1);
        *dst = *colors.get(usize::from(index)).ok_or(invalid)?;
    }
    Ok(())
}

fn buffer(len: usize) -> Result<Vec<u8>, ImageError> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|_| TOO_LARGE)?;
    bytes.resize(len, 0);
    Ok(bytes)
}

fn word(bytes: &[u8]) -> usize {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
}

fn chunk<'a>(bytes: &mut &'a [u8]) -> Result<(&'a [u8], &'a [u8]), ImageError> {
    const SHORT: ImageError = Damaged("a PNG chunk that is cut short");
    const INVALID: ImageError = Damaged("an invalid PNG chunk or checksum");
    let end = match inuit_inaug::png_chunk_end(bytes) {
        Some(-1) => return Err(SHORT),
        Some(-2) => return Err(INVALID),
        Some(end) => end as usize,
        None => {
            if bytes.len() < 12 || word(bytes) > bytes.len() - 12 {
                return Err(SHORT);
            }
            let end = 8 + word(bytes);
            if !bytes[4..8].iter().all(u8::is_ascii_alphabetic)
                || checksum(&bytes[4..end]) != bytes[end..end + 4]
            {
                return Err(INVALID);
            }
            end
        }
    };
    let kind = &bytes[4..8];
    let data = &bytes[8..end];
    *bytes = &bytes[end + 4..];
    Ok((kind, data))
}

fn checksum(bytes: &[u8]) -> [u8; 4] {
    let mut sum = 0xffff_ffffu32;
    for byte in bytes {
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

fn rgba(
    pixel: &[u8],
    colour: u8,
    sample: usize,
    palette: &[u8],
    transparency: &[u8],
) -> Result<[u8; 4], ImageError> {
    let alpha = || if transparency == pixel { 0 } else { 255 };
    let first = pixel[0];
    Ok(match colour {
        0 => [first, first, first, alpha()],
        2 => [first, pixel[sample], pixel[2 * sample], alpha()],
        3 => {
            let index = usize::from(first);
            let rgb = palette
                .get(index * 3..index * 3 + 3)
                .ok_or(Damaged("a PNG pixel outside its palette"))?;
            [
                rgb[0],
                rgb[1],
                rgb[2],
                transparency.get(index).copied().unwrap_or(255),
            ]
        }
        4 => [first, first, first, pixel[sample]],
        _ => [first, pixel[sample], pixel[2 * sample], pixel[3 * sample]],
    })
}

fn unfilter(filter: u8, line: &mut [u8], above: &[u8], bpp: usize) -> Result<(), ImageError> {
    if filter == 0
        || (filter == 1 && bpp == 8 && inuit_inaug::png_add(line, None))
        || (filter == 2 && (above.is_empty() || inuit_inaug::png_add(line, Some(above))))
        || (filter == 3 && bpp == 8 && inuit_inaug::png_average16(line, above))
    {
        return Ok(());
    }
    for x in 0..line.len() {
        let left = if x >= bpp { line[x - bpp] } else { 0 };
        let up = above.get(x).copied().unwrap_or(0);
        let prediction = match filter {
            1 => left,
            2 => up,
            3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
            4 => {
                let corner = if x >= bpp && !above.is_empty() {
                    above[x - bpp]
                } else {
                    0
                };
                paeth(left, up, corner)
            }
            _ => return Err(Damaged("a PNG row with an unknown filter")),
        };
        line[x] = line[x].wrapping_add(prediction);
    }
    Ok(())
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let estimate = i32::from(left) + i32::from(up) - i32::from(corner);
    let (to_left, to_up, to_corner) = (
        (estimate - i32::from(left)).abs(),
        (estimate - i32::from(up)).abs(),
        (estimate - i32::from(corner)).abs(),
    );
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
    use super::{TOO_LARGE, checksum, paeth, unfilter};
    use crate::{ImageError, decode};

    #[test]
    fn paeth_takes_the_upper_sample_when_it_is_nearest() {
        assert_eq!(paeth(20, 100, 30), 100);
    }

    #[test]
    fn rgba16_average_rounds_each_byte_down_and_restarts_each_pass() {
        let pixels: [u8; 133] = core::array::from_fn(|i| (i * 59 + 231) as u8);
        let above: [u8; 133] = core::array::from_fn(|i| (i * 37 + 247) as u8);
        let linked = inuit_inaug::png_average16(&mut [0; 8], &above[..8]);
        match option_env!("INUIT_INAUGURATION") {
            Some("required") => assert!(linked),
            Some("off") => assert!(!linked),
            _ => {}
        }
        for len in 0..=130 {
            for previous in [&[][..], &above[2..len + 2]] {
                let mut filtered = pixels;
                for x in 0..len {
                    let left = if x < 8 { 0 } else { pixels[1 + x - 8] };
                    let up = previous.get(x).copied().unwrap_or(0);
                    filtered[x + 1] = pixels[x + 1].wrapping_sub(left.midpoint(up));
                }
                unfilter(3, &mut filtered[1..1 + len], previous, 8).unwrap();
                assert_eq!(filtered, pixels, "length {len}");
            }
        }
    }

    #[test]
    fn paeth_prefers_left_then_up_over_an_equidistant_corner() {
        // The second pixel has left = [0, 0, 3, 3], up = [3, 3, 0, 0].
        let mut header = RGB;
        header[7] = 2;
        header[9] = 6;
        let rows = [0, 2, 1, 1, 2, 3, 3, 0, 0, 4, 254, 255, 2, 1, 255, 255, 255, 255];
        let image = decode(&picture(header, &[], &rows)).unwrap();
        assert_eq!(&image.pixels[8..], &[0, 0, 3, 3, 255, 2, 2, 255]);
    }

    #[test]
    fn up_and_sub_wrap_each_byte_without_touching_the_next_row() {
        let linked = inuit_inaug::png_add(&mut [], Some(&[]));
        match option_env!("INUIT_INAUGURATION") {
            Some("required") => assert!(linked),
            Some("off") => assert!(!linked),
            _ => {}
        }
        let above: [u8; 259] = core::array::from_fn(|i| (i * 113 + 239) as u8);
        let raw: [u8; 259] = core::array::from_fn(|i| (i * 47 + 201) as u8);
        for bpp in 1..=8 {
            for width in 1..=32 {
                let len = bpp * width;
                let mut actual = raw;
                unfilter(2, &mut actual[1..=len], &[], bpp).unwrap();
                assert_eq!(actual, raw, "the first row of each pass has no predecessor");
                let mut expected = raw;
                for i in 1..=len {
                    expected[i] = raw[i].wrapping_add(above[i + 1]);
                }
                unfilter(2, &mut actual[1..=len], &above[2..len + 2], bpp).unwrap();
                assert_eq!(actual, expected, "stride {bpp}, width {width}");
                let mut actual = raw;
                let mut expected = raw;
                for i in bpp + 1..=len {
                    expected[i] = raw[i].wrapping_add(expected[i - bpp]);
                }
                unfilter(1, &mut actual[1..=len], &above[2..len + 2], bpp).unwrap();
                assert_eq!(actual, expected, "Sub stride {bpp}, width {width}");
            }
        }
    }

    fn append(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&checksum(&out[start..]));
    }

    fn picture(header: [u8; 13], transparency: &[u8], rows: &[u8]) -> Vec<u8> {
        with_palette(header, &[9, 8, 7, 6, 5, 4], transparency, rows)
    }

    fn with_palette(header: [u8; 13], palette: &[u8], transparency: &[u8], rows: &[u8]) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        append(&mut out, b"IHDR", &header);
        if header[9] == 3 && !palette.is_empty() {
            append(&mut out, b"PLTE", palette);
        }
        if !transparency.is_empty() {
            append(&mut out, b"tRNS", transparency);
        }
        let zipped = miniz_oxide::deflate::compress_to_vec_zlib(rows, 6);
        for part in zipped.chunks(1) {
            append(&mut out, b"IDAT", part);
        }
        append(&mut out, b"IEND", &[]);
        out
    }

    const RGB: [u8; 13] = [0, 0, 0, 2, 0, 0, 0, 1, 8, 2, 0, 0, 0];

    #[test]
    fn a_png_is_read_across_single_byte_chunks() {
        let bytes = picture(RGB, &[], &[0, 255, 0, 0, 0, 0, 255]);
        let image = decode(&bytes).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.pixels, [255, 0, 0, 255, 0, 0, 255, 255]);
    }

    #[test]
    fn empty_data_chunks_are_allowed_only_in_the_contiguous_stream() {
        let bytes = picture(RGB, &[], &[0, 1, 2, 3, 4, 5, 6]);
        let mut stream = bytes[..33].to_vec();
        for part in bytes[33..bytes.len() - 12].chunks_exact(13) {
            append(&mut stream, b"IDAT", &[]);
            stream.extend_from_slice(part);
        }
        append(&mut stream, b"IDAT", &[]);
        append(&mut stream, b"tEXt", b"key\0value");
        let mut valid = stream.clone();
        append(&mut valid, b"IEND", &[]);
        assert_eq!(decode(&valid).unwrap().pixels, [1, 2, 3, 255, 4, 5, 6, 255]);
        append(&mut stream, b"IDAT", &[]);
        append(&mut stream, b"IEND", &[]);
        assert_eq!(decode(&stream), Err(ImageError::Damaged("misplaced PNG data")));
    }

    #[test]
    fn adam7_skips_empty_passes_and_matches_the_entire_transparency_key() {
        let mut header = RGB;
        header[8] = 16;
        header[12] = 1;
        let key = [42, 1, 53, 2, 64, 3];
        let rows = [0, 42, 1, 53, 2, 64, 3, 2, 42, 1, 53, 2, 64, 4];
        let image = decode(&picture(header, &key, &rows)).unwrap();
        assert_eq!(image.pixels, [42, 53, 64, 0, 42, 53, 64, 255]);
        header[9] = 0;
        let image = decode(&picture(header, &[9, 1], &[0, 9, 1, 4, 9, 2])).unwrap();
        assert_eq!(image.pixels, [9, 9, 9, 0, 9, 9, 9, 255]);

        // Without a key, keep only the high byte, even in the short first pass.
        header[3] = 17;
        let mut grey = Vec::new();
        let mut rgb = Vec::new();
        for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
            grey.push(0);
            rgb.push(0);
            for x in (start..17).step_by(step) {
                grey.extend_from_slice(&[x, 255 - x]);
                rgb.extend_from_slice(&[x, 1, x + 80, 2, 255 - x, 3]);
            }
        }
        let image = decode(&picture(header, &[], &grey)).unwrap();
        assert_eq!(image.pixels, (0..17).flat_map(|x| [x, x, x, 255]).collect::<Vec<_>>());
        header[9] = 2;
        let image = decode(&picture(header, &[], &rgb)).unwrap();
        assert_eq!(image.pixels, (0..17).flat_map(|x| [x, x + 80, 255 - x, 255]).collect::<Vec<_>>());
    }

    #[test]
    fn grey_alpha_and_indexed_alpha_in_adam7_order() {
        let mut header = [0, 0, 0, 3, 0, 0, 0, 1, 16, 4, 0, 0, 1];
        // Passes 1, 4 and 6 visit columns 0, 2 and 1 respectively.
        let rows = [0, 1, 255, 2, 255, 0, 5, 255, 6, 255, 0, 3, 255, 4, 255];
        let image = decode(&picture(header, &[], &rows)).unwrap();
        assert_eq!(image.pixels, [1, 1, 1, 2, 3, 3, 3, 4, 5, 5, 5, 6]);
        header[8] = 8;
        header[9] = 3;
        let image = decode(&picture(header, &[32], &[0, 0, 0, 0, 0, 1])).unwrap();
        assert_eq!(image.pixels, [9, 8, 7, 32, 6, 5, 4, 255, 9, 8, 7, 32]);
    }

    #[test]
    fn rejects_truncation_bad_checksums_filters_and_wrong_inflated_sizes() {
        let mut bytes = picture(RGB, &[], &[0; 7]);
        for cut in 0..bytes.len() {
            assert!(decode(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        // Remove the last IDAT (one byte of the zlib checksum), keeping IEND.
        bytes.drain(bytes.len() - 25..bytes.len() - 12);
        assert!(decode(&bytes).is_err());
        let mut corrupt = picture(RGB, &[], &[0; 7]);
        corrupt[32] ^= 1;
        assert!(decode(&corrupt).is_err());
        // A valid checksum cannot make a non-letter into a chunk type.
        let mut extra = Vec::new();
        append(&mut extra, b"a[Cd", b"ignored");
        let mut invalid = picture(RGB, &[], &[0; 7]);
        invalid.splice(33..33, extra);
        assert_eq!(decode(&invalid), Err(ImageError::Damaged("an invalid PNG chunk or checksum")));
        invalid[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(decode(&invalid), Err(ImageError::Damaged("a PNG chunk that is cut short")));
        for rows in [&[0; 6][..], &[0; 8], &[0; 4096], &[5; 7]] {
            assert!(decode(&picture(RGB, &[], rows)).is_err());
        }
    }

    #[test]
    fn packed_samples_match_the_original_pixels() {
        // Inflated IDAT rows from libpng 1.6.48 (png_set_packing), for the
        // 5x5 source pattern below. The second order visits all seven passes.
        let cases: &[(u8, u8, &[u8])] = &[
            (1, 0, &[0, 80, 0, 248, 0, 80, 0, 248, 0, 80]),
            (
                1,
                1,
                &[
                    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 192, 0, 192, 0, 248, 0, 248,
                ],
            ),
            (
                2,
                0,
                &[0, 27, 0, 0, 221, 192, 0, 147, 128, 0, 85, 64, 0, 27, 0],
            ),
            (
                2,
                1,
                &[
                    0, 0, 0, 0, 0, 0, 0, 128, 0, 128, 0, 136, 0, 112, 0, 112, 0, 112, 0, 221, 192,
                    0, 85, 64,
                ],
            ),
            (
                4,
                0,
                &[
                    0, 1, 35, 64, 0, 53, 121, 176, 0, 105, 207, 32, 0, 157, 21, 144, 0, 193, 107, 0,
                ],
            ),
            (
                4,
                1,
                &[
                    0, 0, 0, 64, 0, 192, 0, 32, 0, 96, 0, 108, 32, 0, 19, 0, 159, 0, 27, 0, 53,
                    121, 176, 0, 157, 21, 144,
                ],
            ),
        ];
        for &(depth, order, rows) in cases {
            let n = 1u8 << depth;
            let palette: Vec<_> = (0..n).flat_map(|i| [9 + i, 88 - i, 7 * i]).collect();
            for colour in [0, 3] {
                let header = [0, 0, 0, 5, 0, 0, 0, 5, depth, colour, 0, 0, order];
                let key: &[u8] = if colour == 0 { &[0, 1] } else { &[37] };
                let image = decode(&with_palette(header, &palette, key, rows)).unwrap();
                assert_eq!((image.width, image.height), (5, 5));
                for at in 0..25u8 {
                    let (x, y) = (at % 5, at / 5);
                    let i = (x + 3 * y + x * y) % n;
                    let expected = if colour == 0 {
                        let g = i * (255 / (n - 1));
                        [g, g, g, if i == 1 { 0 } else { 255 }]
                    } else {
                        [9 + i, 88 - i, 7 * i, if i == 0 { 37 } else { 255 }]
                    };
                    assert_eq!(
                        image.pixels.as_chunks::<4>().0[at as usize],
                        expected,
                        "{header:?} at ({x},{y})"
                    );
                }
            }
        }
    }

    #[test]
    fn filters_packed_bytes_and_ignores_padding() {
        let header = [0, 0, 0, 3, 0, 0, 0, 2, 4, 3, 0, 0, 0];
        // Sub then Up reconstruct 01 1f and 10 0e. Neither pad nibble is an index.
        let image = decode(&picture(header, &[], &[1, 1, 30, 2, 15, 239])).unwrap();
        let (a, b) = ([9, 8, 7, 255], [6, 5, 4, 255]);
        assert_eq!(image.pixels.as_chunks::<4>().0, [a, b, b, b, a, a]);
    }

    #[test]
    fn transparency_ignores_unused_sample_bits_before_expansion() {
        // libpng 1.6.48 with png_set_expand and png_set_strip_16. The key
        // names sample one even with every unused bit set (PNG §11.3.1.1).
        for (depth, byte, grey) in [(1, 0x40, 255), (2, 0x10, 85), (4, 0x01, 17)] {
            let header = [0, 0, 0, 2, 0, 0, 0, 1, depth, 0, 0, 0, 0];
            let key = [255, (255 << depth) | 1];
            let image = decode(&picture(header, &key, &[0, byte])).unwrap();
            assert_eq!(image.pixels, [0, 0, 0, 255, grey, grey, grey, 0]);
        }
        let mut grey = RGB;
        grey[9] = 0;
        let image = decode(&picture(grey, &[255, 193], &[1, 192, 1])).unwrap();
        assert_eq!(image.pixels, [192, 192, 192, 255, 193, 193, 193, 0]);
        let key = [255, 7, 128, 8, 1, 9];
        let image = decode(&picture(RGB, &key, &[0, 7, 8, 9, 7, 8, 10])).unwrap();
        assert_eq!(image.pixels, [7, 8, 9, 0, 7, 8, 10, 255]);
    }

    #[test]
    fn an_empty_indexed_alpha_table_defaults_to_opaque_but_cannot_repeat() {
        let header = [0, 0, 0, 2, 0, 0, 0, 1, 1, 3, 0, 0, 0];
        let mut bytes = picture(header, &[], &[0, 0x40]);
        let at = bytes.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
        let mut chunk = Vec::new();
        append(&mut chunk, b"tRNS", &[]);
        bytes.splice(at..at, chunk.iter().copied());
        assert_eq!(decode(&bytes).unwrap().pixels, [9, 8, 7, 255, 6, 5, 4, 255]);
        bytes.splice(at..at, chunk);
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn rejects_invalid_packed_rows_palettes_and_key_lengths() {
        let mut header = [0, 0, 0, 3, 0, 0, 0, 1, 1, 3, 0, 0, 0];
        for palette in [&[][..], &[0; 9]] {
            assert!(matches!(
                decode(&with_palette(header, palette, &[], &[0, 0])),
                Err(ImageError::Damaged(_))
            ));
        }
        for depth in [1, 2, 4] {
            header[8] = depth;
            let len = 1 + (3 * depth as usize).div_ceil(8);
            for size in [len - 1, len + 1] {
                assert!(matches!(
                    decode(&picture(header, &[], &vec![0; size])),
                    Err(ImageError::Damaged(_))
                ));
            }
            let rows = &[0, 255, 255][..len];
            assert!(matches!(
                decode(&with_palette(header, &[1, 2, 3], &[], rows)),
                Err(ImageError::Damaged(_))
            ));
            assert!(matches!(
                decode(&picture(header, &[1, 2, 3], &[0; 3][..len])),
                Err(ImageError::Damaged(_))
            ));
            let mut grey = header;
            grey[9] = 0;
            assert!(matches!(
                decode(&picture(grey, &[0], rows)),
                Err(ImageError::Damaged(_))
            ));
        }
    }

    #[test]
    fn adam7_filter_bytes_count_against_the_image_budget() {
        // 511 rows of (32832 * 8 + 1) bytes plus the inflater's spare byte
        // exactly fill 128 MiB. Stop at IEND so the test never allocates it.
        let mut header = RGB;
        header[4..8].copy_from_slice(&511u32.to_be_bytes());
        header[9] = 6;
        let end = ImageError::Damaged("invalid PNG ending or data length");
        for (width, interlace, error) in [(32832u32, 0, end), (32832, 1, TOO_LARGE), (32833, 0, TOO_LARGE)] {
            header[..4].copy_from_slice(&width.to_be_bytes());
            header[12] = interlace;
            let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
            append(&mut bytes, b"IHDR", &header);
            append(&mut bytes, b"IEND", &[]);
            assert_eq!(decode(&bytes), Err(error));
        }
    }

    #[test]
    fn rejects_huge_or_invalid_headers() {
        let mut header = RGB;
        header[..8].copy_from_slice(&[0, 0, 255, 255, 0, 0, 255, 255]);
        assert_eq!(decode(&picture(header, &[], &[])), Err(TOO_LARGE));
        for (index, value) in [(8, 7), (9, 1), (10, 1), (11, 1), (12, 2)] {
            header = RGB;
            header[index] = value;
            assert!(decode(&picture(header, &[], &[0; 7])).is_err());
        }
        header = RGB;
        header[9] = 3;
        header[8] = 16;
        assert!(decode(&picture(header, &[], &[0; 5])).is_err());
        assert_eq!(decode(b"not a picture"), Err(ImageError::UnknownFormat));
    }

    #[test]
    fn rgba_paeth_matches_sub_only_when_the_row_above_is_empty() {
        let mut header = RGB;
        header[9] = 6;
        let row = [4, 255, 2, 3, 240, 1, 255, 4, 30];
        let image = decode(&picture(header, &[], &row)).unwrap();
        assert_eq!(image.pixels, [255, 2, 3, 240, 0, 1, 7, 14]);
    }

    #[test]
    fn rgba_compaction_checks_all_filters_before_overwriting_any_row() {
        let rows = [
            3, 255, 2, 3, 240, 1, 255, 4, 30,
            4, 1, 10, 20, 30, 5, 6, 7, 8,
            5, 5, 6, 7, 8, 1, 2, 3, 4,
        ];
        let mut raw = rows;
        assert!(!inuit_inaug::png_compact(&mut raw, 2, 3));
        assert_eq!(raw, rows);
        if inuit_inaug::png_compact(&mut raw[..18], 2, 2) {
            assert_eq!(&raw[..16], &[255, 2, 3, 240, 128, 0, 5, 150, 0, 12, 23, 14, 5, 18, 30, 22]);
            assert_eq!(&raw[18..], &rows[18..]);
        } else {
            assert_ne!(option_env!("INUIT_INAUGURATION"), Some("required"));
            assert_eq!(raw, rows);
        }
    }

    #[test]
    fn rgba_up_reads_wrapped_sub_channels_even_before_a_late_filter() {
        let mut header = RGB;
        header[7] = 3;
        header[9] = 6;
        for last in 0..=4 {
            let rows = [
                1, 255, 2, 3, 240, 1, 255, 4, 30,
                2, 1, 10, 20, 30, 5, 6, 7, 8,
                last, 5, 6, 7, 8, 1, 2, 3, 4,
            ];
            let image = decode(&picture(header, &[], &rows)).unwrap();
            assert_eq!(&image.pixels[..8], &[255, 2, 3, 240, 0, 1, 7, 14]);
            assert_eq!(&image.pixels[8..16], &[0, 12, 23, 14, 5, 7, 14, 22]);
            let expected = [
                [5, 6, 7, 8, 1, 2, 3, 4],
                [5, 6, 7, 8, 6, 8, 10, 12],
                [5, 18, 30, 22, 6, 9, 17, 26],
                [5, 12, 18, 15, 6, 11, 19, 22],
                [5, 18, 30, 22, 6, 14, 26, 26],
            ];
            assert_eq!(&image.pixels[16..], &expected[last as usize]);
        }
    }

    #[test]
    fn mixed_rgba_filters_preserve_straight_alpha_and_require_whole_rows() {
        let mut header = RGB;
        header[7] = 5;
        header[9] = 6;
        let mut rows = vec![
            0, 213, 2, 3, 0, 1, 80, 200, 255,
            1, 3, 240, 254, 1, 250, 41, 229, 127,
            2, 210, 33, 0, 253, 1, 219, 32, 127,
            3, 144, 21, 13, 1, 6, 220, 59, 192,
            4, 7, 57, 9, 127, 249, 156, 92, 1,
        ];
        let image = decode(&picture(header, &[], &rows)).unwrap();
        assert_eq!(image.pixels, [
            213, 2, 3, 0, 1, 80, 200, 255,
            3, 240, 254, 1, 253, 25, 227, 128,
            213, 17, 254, 254, 254, 244, 3, 255,
            250, 29, 140, 128, 2, 100, 130, 127,
            1, 86, 149, 255, 250, 0, 232, 0,
        ]);
        // The inflater's spare byte is not another sample.
        rows.push(0);
        for len in [rows.len() - 2, rows.len()] {
            assert!(matches!(decode(&picture(header, &[], &rows[..len])), Err(ImageError::Damaged(_))));
        }
    }

    #[test]
    fn paeth_resumes_prediction_after_copying_from_above() {
        let mut header = RGB;
        header[3] = 6;
        header[7] = 2;
        header[9] = 6;
        let rows = [
            0, 104, 31, 126, 240, 10, 245, 90, 30, 213, 4, 51, 0,
               30, 100, 5, 250, 30, 100, 5, 250, 104, 31, 126, 240,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
               0, 0, 0, 17, 0, 0, 0, 0, 0, 0, 0, 245,
        ];
        // Alpha wraps to 11, stays 11 despite the zero delta, then wraps
        // to zero. The final pixel takes RGB from above and alpha from left.
        let image = decode(&picture(header, &[], &rows)).unwrap();
        assert_eq!(&image.pixels[24..], &[
            104, 31, 126, 240, 10, 245, 90, 30, 213, 4, 51, 0,
            30, 100, 5, 11, 30, 100, 5, 11, 104, 31, 126, 0,
        ]);
    }
}
