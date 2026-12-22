//! Borrowed path and two pixel offsets for `inaug/animation/motion.in`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Offset<'a> {
    path: *const u8,
    len: usize,
    dx: usize,
    dy: usize,
    borrow: core::marker::PhantomData<&'a str>,
}

impl<'a> Offset<'a> {
    pub fn new(path: &'a str, [dx, dy]: [f32; 2]) -> Self {
        Self {
            path: path.as_ptr(),
            len: path.len(),
            dx: dx.to_bits() as usize,
            dy: dy.to_bits() as usize,
            borrow: core::marker::PhantomData,
        }
    }
}

pub fn motion_place(path: &str, tracks: &[Offset<'_>], points: &mut [f32; 12]) {
    #[cfg(all(inauguration_motion, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-motion-place"]
            fn place(
                path: *const u8,
                len: usize,
                tracks: *const Offset<'_>,
                count: usize,
                points: *mut usize,
            ) -> usize;
        }
        let mut words = points.map(|n| n.to_bits() as usize);
        // SAFETY: Offset borrows its bytes for this call. Only the twelve words are writable.
        unsafe {
            place(
                path.as_ptr(),
                path.len(),
                tracks.as_ptr(),
                tracks.len(),
                words.as_mut_ptr(),
            )
        };
        *points = words.map(|n| f32::from_bits(n as u32));
        return;
    }
    for track in tracks {
        // SAFETY: only Offset::new constructs the pointer and length, from a live str.
        if unsafe { core::slice::from_raw_parts(track.path, track.len) } == path.as_bytes() {
            points[0] += f32::from_bits(track.dx as u32);
            points[1] += f32::from_bits(track.dy as u32);
        }
    }
    for i in 2..12 {
        points[i] += points[if i < 10 { i % 2 } else { 0 }];
    }
}
