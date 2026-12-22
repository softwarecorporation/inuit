//! Whole-pixel motion and content-space band boundaries from `inaug/scene/scroll.in`.

pub struct Scroll {
    pub delta: extern "C" fn(usize, usize, isize) -> isize,
    pub axis: extern "C" fn(usize, usize, usize, isize, usize) -> usize,
    pub band: extern "C" fn(isize, isize, isize, usize) -> isize,
}

#[cfg(inauguration_scroll)]
pub fn scroll() -> Option<&'static Scroll> {
    unsafe extern "C" {
        #[link_name = "inuit-scroll-delta"]
        safe fn delta(old: usize, next: usize, extent: isize) -> isize;
        #[link_name = "inuit-scroll-axis"]
        safe fn axis(old: usize, next: usize, size: usize, shift: isize, mask: usize) -> usize;
        #[link_name = "inuit-scroll-band"]
        safe fn band(cursor: isize, limit: isize, offset: isize, reverse: usize) -> isize;
    }
    static SCROLL: Scroll = Scroll { delta, axis, band };
    crate::given(&SCROLL)
}

#[cfg(not(inauguration_scroll))]
pub fn scroll() -> Option<&'static Scroll> {
    None
}
