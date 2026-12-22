//! The binding of `inaug/image/png.in`.

/// Restore an Up row in place. False leaves the row for the Rust decoder.
pub fn png_up(line: &mut [u8], above: &[u8]) -> bool {
    #[cfg(inauguration_png)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-up"]
            fn up(line: *mut u8, above: *const u8, count: usize) -> usize;
        }
        let Some(restore) = crate::given(&up) else { return false };
        assert_eq!(line.len(), above.len());
        // SAFETY: Both rows span count bytes. Only line is written, in
        // complete eight-byte groups followed by individual tail bytes.
        unsafe { restore(line.as_mut_ptr(), above.as_ptr(), line.len()) };
        true
    }
    #[cfg(not(inauguration_png))]
    {
        let _ = (line, above);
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
