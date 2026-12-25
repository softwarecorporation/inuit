//! The binding of `inaug/layout/fit.in`, the way a picture is placed in its box and the
//! count of the rings of a border. Dimensions cross the binding as `f32` bits.

/// Gives how many rings a box draws for its border, from the bits of its four
/// widths: the top, the right, the bottom and the left.
///
/// # Safety
///
/// The function reads and writes nothing but its arguments and its result.
pub type Four = unsafe extern "C" fn(top: usize, right: usize, bottom: usize, left: usize) -> usize;

/// Puts a picture into a box and writes its record to sixteen words at `out`.
/// The box and the clip are four words each, with the bits of a corner and a
/// size. `fit` is 0 to stretch the picture, 1 to cover the box and 2 to fit
/// inside it.
///
/// # Safety
///
/// Lend two readable rectangles of four words at `rect` and `clip`, and sixteen
/// writable words at `out`.
pub type Placing = unsafe extern "C" fn(
    fit: usize,
    rect: *const usize,
    width: usize,
    height: usize,
    clip: *const usize,
    page: usize,
    radius: usize,
    out: *mut usize,
) -> usize;

/// The functions of `inaug/layout/fit.in`, each with the C calling convention.
pub struct Fit {
    dash: unsafe extern "C" fn(*mut usize, usize, usize, *mut u8, usize) -> usize,
    /// 1 when the four widths of a border are the same, and 0.
    pub even: Four,
    /// How many rings a border of four widths draws.
    pub ring_count: Four,
    /// The record that draws a picture in a box, in sixteen words.
    pub place: Placing,
}

// The functions of `inaug/layout/fit.in`, which only a build that has linked their
// library declares.
#[cfg(inauguration_fit)]
unsafe extern "C" {
    #[link_name = "inuit-scene-dash"]
    pub(crate) fn dash(spec: *mut usize, cols: usize, rows: usize, pixels: *mut u8, room: usize) -> usize;
    #[link_name = "inuit-scene-even"]
    pub(crate) fn even(top: usize, right: usize, bottom: usize, left: usize) -> usize;
    #[link_name = "inuit-scene-ring-count"]
    pub(crate) fn ring_count(top: usize, right: usize, bottom: usize, left: usize) -> usize;
    #[link_name = "inuit-scene-place"]
    pub(crate) fn place(
        fit: usize,
        rect: *const usize,
        width: usize,
        height: usize,
        clip: *const usize,
        page: usize,
        radius: usize,
        out: *mut usize,
    ) -> usize;
}

/// The functions of `inaug/layout/fit.in`.
#[cfg(inauguration_fit)]
static FIT: Fit = Fit {
    dash,
    even,
    ring_count,
    place,
};

/// The functions of `inaug/layout/fit.in`, or `None` without the library.
#[cfg(inauguration_fit)]
pub fn fit() -> Option<&'static Fit> {
    crate::given(&FIT)
}

#[cfg(not(inauguration_fit))]
pub fn fit() -> Option<&'static Fit> {
    None
}

impl Fit {
    /// Fill a clipped strip from its local origin, box size, widths and radii.
    pub fn dash_of(&self, spec: [f32; 12], cols: usize, pixels: &mut [u8]) -> bool {
        if cols == 0 || pixels.is_empty() || pixels.len() % cols != 0 { return false; }
        let mut words = [0usize; 24];
        words[..12].copy_from_slice(&spec.map(|v| v.to_bits() as usize));
        // SAFETY: twelve inputs and twelve work words, plus exactly rows × cols writable bytes.
        unsafe { (self.dash)(words.as_mut_ptr(), cols, pixels.len() / cols, pixels.as_mut_ptr(), pixels.len()) == 1 }
    }

    /// True when the four widths of a border are the same, as `even` does in
    /// the Rust.
    pub fn even_of(&self, sides: [f32; 4]) -> bool {
        let [top, right, bottom, left] = sides.map(|number| number.to_bits() as usize);
        // SAFETY: the function reads and writes nothing but its arguments.
        unsafe { (self.even)(top, right, bottom, left) == 1 }
    }

    /// How many rings a border of four widths draws, as `ring_count` does in
    /// the Rust.
    pub fn ring_count_of(&self, sides: [f32; 4]) -> usize {
        let [top, right, bottom, left] = sides.map(|number| number.to_bits() as usize);
        // SAFETY: the function reads and writes nothing but its arguments.
        unsafe { (self.ring_count)(top, right, bottom, left) }
    }

    /// Puts a picture into a box and gives its record in sixteen words, as
    /// `place` does in the Rust. `fit` is 0 to stretch the picture, 1 to cover
    /// the box and 2 to fit inside it.
    pub fn place_of(
        &self,
        fit: usize,
        rect: [f32; 4],
        width: f32,
        height: f32,
        clip: [f32; 4],
        page: u32,
        radius: f32,
    ) -> [usize; 16] {
        let rect = rect.map(|number| number.to_bits() as usize);
        let clip = clip.map(|number| number.to_bits() as usize);
        let mut out = [0usize; 16];
        // SAFETY: the function is lent two rectangles of four words and sixteen words to write.
        unsafe {
            (self.place)(
                fit,
                rect.as_ptr(),
                width.to_bits() as usize,
                height.to_bits() as usize,
                clip.as_ptr(),
                page as usize,
                radius.to_bits() as usize,
                out.as_mut_ptr(),
            );
        }
        out
    }
}
