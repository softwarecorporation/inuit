//! The viewport tests of `inaug/scene/viewport.in`. A null effects pointer requests
//! an exact intersection instead of expanding the box for focus and shadow.

pub struct Viewport {
    scroll_interior: unsafe extern "C" fn(*const usize, *const usize, usize, *mut isize) -> usize,
    clip_row: unsafe extern "C" fn(*const usize, *const usize, usize, *mut usize) -> usize,
    rounded: unsafe extern "C" fn(*const usize, *const usize, usize, usize) -> usize,
    offscreen: unsafe extern "C" fn(*const usize, *const usize, *const usize) -> usize,
    visible: unsafe extern "C" fn(*const usize, *const usize, *const usize, *mut usize) -> usize,
    outside: extern "C" fn(usize, usize, usize, usize, usize) -> usize,
}

#[cfg(inauguration_viewport)]
pub fn viewport() -> Option<&'static Viewport> {
    unsafe extern "C" {
        #[link_name = "inuit-scene-scroll-interior"]
        fn scroll_interior(
            rect: *const usize,
            radii: *const usize,
            motion: usize,
            edges: *mut isize,
        ) -> usize;
        #[link_name = "inuit-scene-clip-row"]
        fn clip_row(rect: *const usize, radii: *const usize, py: usize, span: *mut usize) -> usize;
        #[link_name = "inuit-scene-rounded"]
        fn rounded(rect: *const usize, radii: *const usize, px: usize, py: usize) -> usize;
        #[link_name = "inuit-scene-offscreen"]
        fn offscreen(rect: *const usize, view: *const usize, effects: *const usize) -> usize;
        #[link_name = "inuit-scene-visible"]
        fn visible(
            rect: *const usize,
            view: *const usize,
            effects: *const usize,
            out: *mut usize,
        ) -> usize;
        #[link_name = "inuit-scene-outside"]
        safe fn outside(
            start: usize,
            size: usize,
            pad: usize,
            origin: usize,
            extent: usize,
        ) -> usize;
    }
    static VIEWPORT: Viewport = Viewport {
        scroll_interior,
        clip_row,
        rounded,
        offscreen,
        visible,
        outside,
    };
    crate::given(&VIEWPORT)
}

#[cfg(not(inauguration_viewport))]
pub fn viewport() -> Option<&'static Viewport> {
    None
}

fn bits(value: f32) -> usize {
    value.to_bits() as usize
}

impl Viewport {
    /// Intersect left, top, right and bottom with one fixed scroll clip.
    pub fn scroll_interior(
        &self,
        rect: [f32; 4],
        radii: [f32; 4],
        [dx, dy]: [i32; 2],
        bounds: [i32; 4],
    ) -> Option<[i32; 4]> {
        let motion = usize::from(dx != 0) | (usize::from(dy != 0) << 1);
        let mut edges = bounds.map(|n| n as isize);
        // SAFETY: each input lends four words and edges lends four writable words.
        let hit = unsafe {
            (self.scroll_interior)(
                rect.map(bits).as_ptr(),
                radii.map(bits).as_ptr(),
                motion,
                edges.as_mut_ptr(),
            )
        };
        (hit == 1).then(|| edges.map(|n| n as i32))
    }

    /// Narrow a half-open range of device columns. None requests point sampling.
    pub fn clip_row(
        &self,
        rect: [f32; 4],
        radii: [f32; 4],
        y: f32,
        span: &mut [usize; 2],
    ) -> Option<bool> {
        if span[0] >= span[1] {
            return Some(false);
        }
        if span[1] > 1 << 23 {
            return None;
        }
        // SAFETY: the inputs lend four words each and span lends two writable words.
        let status = unsafe {
            (self.clip_row)(
                rect.map(bits).as_ptr(),
                radii.map(bits).as_ptr(),
                bits(y),
                span.as_mut_ptr(),
            )
        };
        match status {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    pub fn rounded(&self, rect: [f32; 4], radii: [f32; 4], px: f32, py: f32) -> bool {
        // SAFETY: both arrays lend four readable words until the call returns.
        unsafe {
            (self.rounded)(
                rect.map(bits).as_ptr(),
                radii.map(bits).as_ptr(),
                bits(px),
                bits(py),
            ) == 1
        }
    }

    pub fn offscreen(&self, rect: [f32; 4], view: [f32; 4], effects: [f32; 4]) -> bool {
        // SAFETY: each argument lends four readable words for this call.
        unsafe {
            (self.offscreen)(
                rect.map(bits).as_ptr(),
                view.map(bits).as_ptr(),
                effects.map(bits).as_ptr(),
            ) == 1
        }
    }

    pub fn visible(
        &self,
        rect: [f32; 4],
        view: [f32; 4],
        effects: Option<[f32; 4]>,
    ) -> Option<[f32; 4]> {
        let effects = effects.map(|e| e.map(bits));
        let mut out = [0; 4];
        // SAFETY: the inputs and output each lend four words, except for absent effects.
        let hit = unsafe {
            (self.visible)(
                rect.map(bits).as_ptr(),
                view.map(bits).as_ptr(),
                effects.as_ref().map_or(core::ptr::null(), |e| e.as_ptr()),
                out.as_mut_ptr(),
            )
        };
        (hit == 1).then(|| out.map(|word| f32::from_bits(word as u32)))
    }

    pub fn outside(&self, start: f32, size: f32, pad: f32, origin: f32, extent: f32) -> bool {
        (self.outside)(
            bits(start),
            bits(size),
            bits(pad),
            bits(origin),
            bits(extent),
        ) == 1
    }
}
