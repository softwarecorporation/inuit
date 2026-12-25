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

// The encoder chooses the size and replaces its output pointer after every call.
#[cfg(inauguration_snapshot)]
#[unsafe(no_mangle)]
unsafe extern "C" fn inuit_png_resize(vector: *mut Vec<u8>, size: usize) -> *mut u8 {
    // SAFETY: encode_png lends this vector exclusively until the encoder returns.
    let out = unsafe { &mut *vector };
    if out.try_reserve_exact(size - out.len()).is_err() {
        return core::ptr::null_mut();
    }
    out.resize(size, 0);
    out.as_mut_ptr()
}

/// Lend the hosted encoder an input image and a growable output buffer.
#[cfg(inauguration_snapshot)]
pub fn encode_png(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    unsafe extern "C" {
        #[link_name = "inuit-png-vector"]
        fn encode(
            width: usize,
            height: usize,
            pixels: *const u8,
            out: *mut core::ffi::c_void,
        ) -> usize;
    }
    if crate::asked() == 1 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    if pixels.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let mut out = Vec::new();
    // SAFETY: exactly w*h pixels, disjoint writable output and no retained pointers.
    let written = unsafe { encode(w, h, pixels.as_ptr(), core::ptr::addr_of_mut!(out).cast()) };
    if written == 0 { return None; }
    out.truncate(written);
    out.shrink_to_fit();
    Some(out)
}

#[cfg(all(feature = "miniz_oxide_c_api", not(inauguration_snapshot)))]
pub fn encode_png(_: u32, _: u32, _: &[u8]) -> Option<Vec<u8>> {
    None
}
