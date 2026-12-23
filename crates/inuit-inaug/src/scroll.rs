//! Whole-pixel motion and content-space band boundaries from `inaug/scene/scroll.in`.

pub struct Scroll {
    clip: unsafe extern "C" fn(*const f32, *const f32, *const f32, isize, isize) -> usize,
    pub delta: extern "C" fn(usize, usize, isize) -> isize,
    pub axis: extern "C" fn(usize, usize, usize, isize, usize) -> usize,
    pub band: extern "C" fn(isize, isize, isize, usize) -> isize,
}

impl Scroll {
    pub fn moving_clip(
        &self,
        old: &[f32; 4],
        next: &[f32; 4],
        radii: &[f32; 4],
        dx: i32,
        dy: i32,
    ) -> bool {
        // SAFETY: each array lends four consecutive floats for this call.
        unsafe {
            (self.clip)(
                old.as_ptr(),
                next.as_ptr(),
                radii.as_ptr(),
                dx as isize,
                dy as isize,
            ) == 1
        }
    }
}

#[cfg(inauguration_scroll)]
pub fn scroll() -> Option<&'static Scroll> {
    unsafe extern "C" {
        #[link_name = "inuit-scroll-clip"]
        fn clip(
            old: *const f32,
            next: *const f32,
            radii: *const f32,
            dx: isize,
            dy: isize,
        ) -> usize;
        #[link_name = "inuit-scroll-delta"]
        safe fn delta(old: usize, next: usize, extent: isize) -> isize;
        #[link_name = "inuit-scroll-axis"]
        safe fn axis(old: usize, next: usize, size: usize, shift: isize, mask: usize) -> usize;
        #[link_name = "inuit-scroll-band"]
        safe fn band(cursor: isize, limit: isize, offset: isize, reverse: usize) -> isize;
    }
    static SCROLL: Scroll = Scroll {
        clip,
        delta,
        axis,
        band,
    };
    crate::given(&SCROLL)
}

#[cfg(not(inauguration_scroll))]
pub fn scroll() -> Option<&'static Scroll> {
    None
}
