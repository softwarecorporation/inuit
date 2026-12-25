//! The binding of `inaug/layout/shrink.in`, the distribution of stack space.
//! That file divides spare room or a shortage in numbers of 64 bits, which a processor
//! computes with where it has them, and keeps the sizes as numbers of 32 bits.

/// Freezes at their minima the children that cannot give up their share and
/// divides the shortage among the others again, as `shrink_children` does in
/// the Rust. The children are `count` triples of words at `children`: the size
/// of a child along the main axis, its minimum and its factor, each as the 32
/// bits of a number. The size and the factor are changed in place. Returns 1
/// with the shortage that is left as the bits of a number in `out[0]`.
///
/// # Safety
///
/// Lend `3 * count` writable words at `children` and one writable word at
/// `out`.
pub type Shrinking = unsafe extern "C" fn(children: *mut usize, count: usize, deficit: u32, out: *mut usize) -> usize;

/// The functions of `inaug/layout/shrink.in`, each with the C calling convention.
pub struct Shrink {
    /// Freezes children at their minima and divides what is left over again.
    pub shrink: Shrinking,
}

impl Shrink {
    /// Replace each floor by the weighted share between it and the ceiling.
    /// The third word is the factor. All three words hold f32 bits.
    pub fn share(&self, children: &mut [[usize; 3]], room: f32) -> bool {
        #[cfg(inauguration_shrink)]
        // SAFETY: the slice lends three writable words per child.
        return unsafe { sharing(children.as_mut_ptr().cast(), children.len(), room.to_bits()) == 1 };
        #[cfg(not(inauguration_shrink))]
        {
            let _ = (children, room);
            false
        }
    }

    /// Freezes children at their minima and divides the shortage among the
    /// others again. Each child holds size, minimum and factor as f32 bits.
    /// The size and factor change in place.
    pub fn shrink_of(&self, children: &mut [[usize; 3]], deficit: f32) -> Option<f32> {
        distribute(self.shrink, children, deficit)
    }

    /// Each child lends its size, maximum and grow factor. Return unused room.
    pub fn grow_of(&self, children: &mut [[usize; 3]], spare: f32) -> Option<f32> {
        #[cfg(inauguration_shrink)]
        return distribute(growing, children, spare);
        #[cfg(not(inauguration_shrink))]
        {
            let _ = (children, spare);
            None
        }
    }
}

fn distribute(call: Shrinking, children: &mut [[usize; 3]], room: f32) -> Option<f32> {
    let mut out = [0usize; 1];
    // SAFETY: each array contains exactly three initialized, contiguous words.
    let code = unsafe { call(children.as_mut_ptr().cast(), children.len(), room.to_bits(), out.as_mut_ptr()) };
    (code == 1).then(|| f32::from_bits(out[0] as u32))
}

// The functions of `inaug/layout/shrink.in`, which only a build that has linked their
// library declares.
#[cfg(inauguration_shrink)]
unsafe extern "C" {
    #[link_name = "inuit-layout-share"]
    fn sharing(children: *mut usize, count: usize, room: u32) -> usize;
    #[link_name = "inuit-layout-shrink"]
    fn shrinking(children: *mut usize, count: usize, deficit: u32, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-grow"]
    fn growing(children: *mut usize, count: usize, spare: u32, out: *mut usize) -> usize;
}

/// The functions of `inaug/layout/shrink.in`.
#[cfg(inauguration_shrink)]
static SHRINK: Shrink = Shrink { shrink: shrinking };

/// The functions of `inaug/layout/shrink.in`, or `None` without the library.
#[cfg(inauguration_shrink)]
pub fn shrink() -> Option<&'static Shrink> {
    crate::given(&SHRINK)
}

#[cfg(not(inauguration_shrink))]
pub fn shrink() -> Option<&'static Shrink> {
    None
}
