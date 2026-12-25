extern crate alloc;
use alloc::vec::Vec;

#[cfg(inauguration_snapshot)]
extern crate miniz_oxide_c_api as _;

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

#[cfg(not(inauguration_snapshot))]
pub fn encode_png(_: u32, _: u32, _: &[u8]) -> Option<Vec<u8>> {
    None
}
