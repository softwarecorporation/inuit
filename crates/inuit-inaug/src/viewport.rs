//! The viewport tests of `inaug/scene/viewport.in`. A null effects pointer requests
//! an exact intersection instead of expanding the box for focus and shadow.

pub struct Viewport {
    offscreen: unsafe extern "C" fn(*const usize, *const usize, *const usize) -> usize,
    visible: unsafe extern "C" fn(*const usize, *const usize, *const usize, *mut usize) -> usize,
    outside: extern "C" fn(usize, usize, usize, usize, usize) -> usize,
}

#[cfg(inauguration_viewport)]
pub fn viewport() -> Option<&'static Viewport> {
    unsafe extern "C" {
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
