#[cfg(feature = "miniz_oxide_c_api")]
extern crate alloc;
#[cfg(feature = "miniz_oxide_c_api")]
use alloc::vec::Vec;

#[cfg(inauguration_snapshot)]
extern crate miniz_oxide_c_api as _;

/// Checksum offset, -1 for truncation, -2 for invalid data, or None for Rust.
pub fn png_chunk_end(bytes: &[u8]) -> Option<isize> {
    #[cfg(inauguration_snapshot)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-png-chunk-end"]
            fn end(data: *const u8, available: usize) -> isize;
        }
        let check = crate::given(&end)?;
        // SAFETY: the reader checks every extent against the borrowed slice.
        Some(unsafe { check(bytes.as_ptr(), bytes.len()) })
    }
    #[cfg(not(inauguration_snapshot))]
    {
        let _ = bytes;
        None
    }
}

/// Lend the hosted encoder an input image and a caller-owned output buffer.
#[cfg(inauguration_snapshot)]
pub fn encode_png(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    unsafe extern "C" {
        #[link_name = "inuit-png-bound"]
        safe fn bound(width: usize, height: usize) -> usize;
        #[link_name = "inuit-png"]
        fn encode(
            width: usize,
            height: usize,
            pixels: *const u8,
            out: *mut u8,
            capacity: usize,
        ) -> usize;
    }
    if crate::asked() == 1 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    let capacity = bound(w, h);
    if capacity == 0 || pixels.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let mut out = alloc::vec![0; capacity];
    // SAFETY: exactly w*h pixels, disjoint writable output and no retained pointers.
    let written = unsafe { encode(w, h, pixels.as_ptr(), out.as_mut_ptr(), capacity) };
    assert!((1..=capacity).contains(&written), "PNG encoding failed");
    out.truncate(written);
    out.shrink_to_fit();
    Some(out)
}

#[cfg(all(feature = "miniz_oxide_c_api", not(inauguration_snapshot)))]
pub fn encode_png(_: u32, _: u32, _: &[u8]) -> Option<Vec<u8>> {
    None
}
