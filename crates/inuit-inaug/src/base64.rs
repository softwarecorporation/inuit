//! The binding of `inaug/image/base64.in`.

/// Decode into caller storage. At most six bits survive per input byte.
pub fn decode_base64(text: &[u8], out: &mut [u8]) -> Option<usize> {
    #[cfg(inauguration_base64)]
    {
        unsafe extern "C" {
            #[link_name = "inuit-base64"]
            fn decode(src: *const u8, len: usize, dst: *mut u8, digits: *mut u8) -> usize;
        }
        let decode = crate::given(&decode)?;
        assert!(out.len() >= text.len() - text.len().div_ceil(4));
        let mut digits = [255u8; 256];
        // SAFETY: every byte indexes the table, and the output fits even
        // when the entire input consists of alphabet bytes.
        Some(unsafe { decode(text.as_ptr(), text.len(), out.as_mut_ptr(), digits.as_mut_ptr()) })
    }
    #[cfg(not(inauguration_base64))]
    {
        let _ = (text, out);
        None
    }
}
