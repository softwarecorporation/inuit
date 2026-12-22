//! The binding of `inaug/shrink.in`, the shrinking of the children of a stack.
//! That file divides a shortage in numbers of 64 bits, which a processor
//! computes with where it has them, and keeps the sizes as numbers of 32 bits.

use core::mem::MaybeUninit;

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

/// The functions of `inaug/shrink.in`, each with the C calling convention.
pub struct Shrink {
    /// Freezes children at their minima and divides what is left over again.
    pub shrink: Shrinking,
}

impl Shrink {
    /// Freezes children at their minima and divides the shortage among the
    /// others again, as `shrink_children` does in the Rust. `lent` holds, for
    /// each of the `count` children, three words that were written before the
    /// call: its size along the main axis, its minimum and its factor, each as
    /// the bits of a number of 32 bits. The first and the last of the three are
    /// changed in place. Gives the shortage that is left, or `None` when `lent`
    /// is too short.
    pub fn shrink_of(&self, lent: &mut [MaybeUninit<usize>], count: usize, deficit: f32) -> Option<f32> {
        let words = lent.get_mut(..count.checked_mul(3)?)?;
        let mut out = [0usize; 1];
        // SAFETY: the function is lent `3 * count` words that were written before the call, and one word to write.
        let code = unsafe { (self.shrink)(words.as_mut_ptr().cast(), count, deficit.to_bits(), out.as_mut_ptr()) };
        (code == 1).then(|| f32::from_bits(out[0] as u32))
    }

    /// The size, the minimum and the factor of the child at `at` after a call
    /// of [`Self::shrink_of`], as the bits of numbers of 32 bits.
    pub fn child(&self, lent: &[MaybeUninit<usize>], at: usize) -> (u32, u32, u32) {
        let words = &lent[3 * at..3 * at + 3];
        // SAFETY: the three words were written before the call, which changed only the first and the last of them.
        let read = |word: &MaybeUninit<usize>| unsafe { word.assume_init() } as u32;
        (read(&words[0]), read(&words[1]), read(&words[2]))
    }
}

// The functions of `inaug/shrink.in`, which only a build that has linked their
// library declares.
#[cfg(inauguration_shrink)]
unsafe extern "C" {
    #[link_name = "inuit-layout-shrink"]
    fn shrinking(children: *mut usize, count: usize, deficit: u32, out: *mut usize) -> usize;
}

/// The functions of `inaug/shrink.in`.
#[cfg(inauguration_shrink)]
static SHRINK: Shrink = Shrink { shrink: shrinking };

/// The functions of `inaug/shrink.in`, or `None` without the library.
#[cfg(inauguration_shrink)]
pub fn shrink() -> Option<&'static Shrink> {
    crate::given(&SHRINK)
}

#[cfg(not(inauguration_shrink))]
pub fn shrink() -> Option<&'static Shrink> {
    None
}
