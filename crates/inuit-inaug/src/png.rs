//! The binding of `inaug/image/png.in`.

/// Inflated bytes for the decoder's pass table, or zero if over budget.
pub fn png_size(width: usize, height: usize, bits: usize, passes: &[[u8; 4]]) -> Option<usize> {
    #[cfg(inauguration_png)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-size"]
            fn size(width: usize, height: usize, bits: usize, passes: *const [u8; 4], count: usize) -> usize;
        }
        let plan = crate::given(&size)?;
        // SAFETY: each pass is four consecutive bytes, borrowed for the call.
        Some(unsafe { plan(width, height, bits, passes.as_ptr(), passes.len()) })
    }
    #[cfg(not(inauguration_png))]
    {
        let _ = (width, height, bits, passes);
        None
    }
}

/// Restore non-interlaced RGBA8 in place. An unknown filter leaves every row intact.
pub fn png_compact(raw: &mut [u8], width: usize, height: usize) -> bool {
    #[cfg(inauguration_png)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-compact"]
            fn compact(raw: *mut u8, width: usize, height: usize) -> usize;
        }
        let Some(restore) = crate::given(&compact) else { return false };
        assert!(width <= 65535 && height <= 65535 && raw.len() == (width * 4 + 1) * height);
        // SAFETY: all rows include their filter byte. Output only moves left
        // within this exclusive slice and never exceeds the input length.
        unsafe { restore(raw.as_mut_ptr(), width, height) != 0 }
    }
    #[cfg(not(inauguration_png))]
    {
        let _ = (raw, width, height);
        false
    }
}

/// Add the row above (Up), or the previous eight-byte pixel (Sub).
pub fn png_add(line: &mut [u8], above: Option<&[u8]>) -> bool {
    #[cfg(inauguration_png)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-add"]
            fn add(line: *mut u8, above: *const u8, count: usize) -> usize;
        }
        let Some(restore) = crate::given(&add) else { return false };
        assert!(above.is_none_or(|row| row.len() == line.len()));
        // SAFETY: the source spans the entire row or is null, in which case
        // the decoder reads only bytes already restored within line.
        unsafe { restore(line.as_mut_ptr(), above.map_or(core::ptr::null(), <[u8]>::as_ptr), line.len()) };
        true
    }
    #[cfg(not(inauguration_png))]
    {
        let _ = (line, above);
        false
    }
}

/// Restore a complete RGBA16 Average row after the first row of a pass.
pub fn png_average16(line: &mut [u8], above: &[u8]) -> bool {
    #[cfg(inauguration_png)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-average"]
            fn average(line: *mut u8, above: *const u8, count: usize);
        }
        let Some(restore) = crate::given(&average) else { return false };
        if above.is_empty() || !line.len().is_multiple_of(8) { return false; }
        assert_eq!(line.len(), above.len());
        // SAFETY: both rows contain the same number of whole eight-byte
        // pixels. The current row is read and written one pixel at a time.
        unsafe { restore(line.as_mut_ptr(), above.as_ptr(), line.len()) };
        true
    }
    #[cfg(not(inauguration_png))]
    {
        let _ = (line, above);
        false
    }
}

/// Expand grey or RGB samples with a full-precision transparency key.
pub fn png_keyed(line: &[u8], key: &[u8], out: &mut [[u8; 4]], step: usize) -> bool {
    #[cfg(all(inauguration_png, target_pointer_width = "64"))]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-keyed"]
            fn keyed(line: *const u8, bytes: usize, key: *const u8, count: usize, out: *mut [u8; 4], step: usize) -> usize;
        }
        let Some(expand) = crate::given(&keyed) else { return false };
        assert!(matches!(key.len(), 1 | 2 | 3 | 6) && matches!(step, 1 | 2 | 4 | 8));
        let count = out.len().div_ceil(step);
        assert_eq!(line.len(), count * key.len());
        // SAFETY: the row supplies count complete pixels of the key's size.
        // The last strided store stays inside out.
        unsafe { expand(line.as_ptr(), key.len(), key.as_ptr(), count, out.as_mut_ptr(), step * 4) };
        true
    }
    #[cfg(not(all(inauguration_png, target_pointer_width = "64")))]
    {
        let _ = (line, key, out, step);
        false
    }
}

/// Expand an opaque grey or RGB16, grey-alpha or RGBA pass row to straight RGBA8.
pub fn png_alpha(line: &[u8], depth: u8, colour: u8, out: &mut [[u8; 4]], step: usize) -> bool {
    #[cfg(inauguration_png)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-alpha"]
            fn alpha(line: *const u8, depth: usize, colour: usize, count: usize, out: *mut [u8; 4], step: usize) -> usize;
            #[link_name = "inuit-png-grey"]
            fn grey(line: *const u8, depth: usize, count: usize, out: *mut [u8; 4], step: usize) -> usize;
            #[link_name = "inuit-png-rgb16"]
            fn rgb16(line: *const u8, count: usize, out: *mut [u8; 4], step: usize) -> usize;
        }
        let Some(expand) = crate::given(&alpha) else { return false };
        assert!(matches!((colour, depth), (0 | 4 | 6, 8 | 16) | (2, 16)) && matches!(step, 1 | 2 | 4 | 8));
        let count = out.len().div_ceil(step);
        let bytes = usize::from(depth / 8) * match colour { 0 => 1, 2 => 3, 4 => 2, _ => 4 };
        assert_eq!(line.len(), count * bytes);
        // SAFETY: each input pixel supplies all channels, and every strided
        // four-byte store is within the exclusively borrowed output.
        unsafe {
            if colour == 0 {
                grey(line.as_ptr(), depth.into(), count, out.as_mut_ptr(), step * 4);
            } else if colour == 2 {
                rgb16(line.as_ptr(), count, out.as_mut_ptr(), step * 4);
            } else {
                expand(line.as_ptr(), depth.into(), colour.into(), count, out.as_mut_ptr(), step * 4);
            }
        }
        true
    }
    #[cfg(not(inauguration_png))]
    {
        let _ = (line, depth, colour, out, step);
        false
    }
}

/// Expand a packed pass row into every `step`th pixel. Returns false for
/// an out-of-range palette index, or None when using the Rust decoder.
pub fn png_row(
    line: &[u8],
    depth: u8,
    colors: &[[u8; 4]],
    out: &mut [[u8; 4]],
    step: usize,
) -> Option<bool> {
    #[cfg(inauguration_png)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-row"]
            fn row(
                line: *const u8,
                depth: usize,
                count: usize,
                colors: *const [u8; 4],
                entries: usize,
                out: *mut [u8; 4],
                step: usize,
            ) -> usize;
        }
        let unpack = crate::given(&row)?;
        assert!(matches!(depth, 1 | 2 | 4) && matches!(step, 1 | 2 | 4 | 8));
        let count = out.len().div_ceil(step);
        assert_eq!(line.len(), count.div_ceil(8 / depth as usize));
        // SAFETY: count fits the packed input and strided output. The row
        // checks each index against colors.len() before reading four bytes.
        Some(unsafe {
            unpack(
                line.as_ptr(),
                depth.into(),
                count,
                colors.as_ptr(),
                colors.len(),
                out.as_mut_ptr(),
                step * 4,
            ) != 0
        })
    }
    #[cfg(not(inauguration_png))]
    {
        let _ = (line, depth, colors, out, step);
        None
    }
}
