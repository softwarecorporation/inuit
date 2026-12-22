//! The binding of `inaug/style.in`, the class names that name a leading, a
//! border, a radius and a gap. That file imports `inaug/decimal.in` and
//! `inaug/soft.in`, so the library also holds the functions of the reader of
//! decimals and of the arithmetic in software. The binding of `inaug/paint.in`
//! names every function of the library, and this binding keeps it through that
//! one, so a program that uses only this binding links the whole library.

/// What a class gives: nothing, or two words. The first word says whether the
/// class is read and what it names, as each function says.
///
/// Returns 1 when the class is one of the function's kind and 0 when it is
/// not. Returns -2 less than the room needed when fewer words than the reader
/// of decimals needs are lent at `work`; 40 words are always enough.
///
/// # Safety
///
/// Lend the class as `len` readable bytes at `text`, two writable words at
/// `out` and `room` writable words of eight bytes at `work`. A byte is read
/// from the word of eight bytes that holds it, so the class lies in a block
/// that begins at a multiple of eight bytes and is not shorter than its last
/// word.
pub type ReadClass = unsafe extern "C" fn(
    text: *const u8,
    len: usize,
    out: *mut usize,
    work: *mut usize,
    room: usize,
) -> isize;

/// Reads the classes of a node that name a gap, as `gap_points` and
/// `stack_gaps` do in the Rust. The classes are `count` pairs of words at
/// `classes`: the address of a class and its length. The spacing of the node
/// and the scale of the screen come as the 32 bits of numbers.
///
/// Returns 1, or -2 less than the room needed when fewer words than the reader
/// of decimals needs are lent at `work`.
///
/// # Safety
///
/// Lend `count` readable pairs of words at `classes`, each naming readable
/// bytes; three writable words at `out` and `room` writable words of eight
/// bytes at `work`.
pub type StackGaps = unsafe extern "C" fn(
    classes: *const usize,
    count: usize,
    spacing: usize,
    scale: usize,
    out: *mut usize,
    work: *mut usize,
    room: usize,
) -> isize;

/// The functions of `inaug/style.in`, each with the C calling convention.
pub struct Style {
    /// Writes 1 to `out[0]` for a number of points and 2 for a multiple of the
    /// size of the font, and the 32 bits of the number to `out[1]`.
    pub leading: ReadClass,
    /// Writes the 32 bits of a width in points to `out[0]`.
    pub border_width: ReadClass,
    /// Writes the sides a border names, as a bit each, to `out[0]` and the 32
    /// bits of its width in points to `out[1]`.
    pub border: ReadClass,
    /// Writes the corners a radius names, as a bit each, to `out[0]` and the 32
    /// bits of the radius in points to `out[1]`.
    pub rounding: ReadClass,
    /// Writes the 32 bits of the gap in points that the token of a class names
    /// to `out[0]`.
    pub gap_points: ReadClass,
    /// Writes the gap across the main axis to `out[0]` and the gap along it to
    /// `out[1]`.
    pub stack_gaps: StackGaps,
    // A call from one function of the library to another is a branch to a fixed
    // distance, and the linker removes a function that nothing names. The
    // binding of `inaug/paint.in` names every function of the library, and
    // this keeps it through that binding.
    keeps: &'static crate::paint::Paint,
}

// The functions of `inaug/style.in`, which only a build that has linked their library declares.
#[cfg(inauguration_style)]
unsafe extern "C" {
    #[link_name = "inuit-style-leading"]
    pub(crate) fn leading(
        text: *const u8,
        len: usize,
        out: *mut usize,
        work: *mut usize,
        room: usize,
    ) -> isize;
    #[link_name = "inuit-style-border-width"]
    pub(crate) fn border_width(
        text: *const u8,
        len: usize,
        out: *mut usize,
        work: *mut usize,
        room: usize,
    ) -> isize;
    #[link_name = "inuit-style-border"]
    pub(crate) fn border(
        text: *const u8,
        len: usize,
        out: *mut usize,
        work: *mut usize,
        room: usize,
    ) -> isize;
    #[link_name = "inuit-style-rounding"]
    pub(crate) fn rounding(
        text: *const u8,
        len: usize,
        out: *mut usize,
        work: *mut usize,
        room: usize,
    ) -> isize;
    #[link_name = "inuit-style-gap-points"]
    pub(crate) fn gap_points(
        text: *const u8,
        len: usize,
        out: *mut usize,
        work: *mut usize,
        room: usize,
    ) -> isize;
    #[link_name = "inuit-style-stack-gaps"]
    pub(crate) fn stack_gaps(
        classes: *const usize,
        count: usize,
        spacing: usize,
        scale: usize,
        out: *mut usize,
        work: *mut usize,
        room: usize,
    ) -> isize;
    #[link_name = "style-matches"]
    pub(crate) fn matches();
    #[link_name = "style-is"]
    pub(crate) fn is();
    #[link_name = "style-ends"]
    pub(crate) fn ends();
    #[link_name = "style-lives"]
    pub(crate) fn lives();
    #[link_name = "style-not-negative"]
    pub(crate) fn not_negative();
    #[link_name = "style-above-two"]
    pub(crate) fn above_two();
    #[link_name = "style-times-power"]
    pub(crate) fn times_power();
    #[link_name = "style-four-times"]
    pub(crate) fn four_times();

}

/// The functions of `inaug/style.in`.
#[cfg(inauguration_style)]
pub(crate) static STYLE: Style = Style {
    leading,
    border_width,
    border,
    rounding,
    gap_points,
    stack_gaps,
    keeps: &crate::paint::PAINT,
};

/// The functions of `inaug/style.in`, or `None` without the library.
#[cfg(inauguration_style)]
pub fn style() -> Option<&'static Style> {
    crate::given(&STYLE)
}

#[cfg(not(inauguration_style))]
pub fn style() -> Option<&'static Style> {
    None
}

impl Style {
    /// The binding that names every function of the library this one belongs to.
    pub fn library(&self) -> &'static crate::paint::Paint {
        self.keeps
    }
}

/// How many words of work a reader of a class is lent. A number in a class
/// has few digits, and nine of them fit in one limb of the reader.
const WORK: usize = 8;

impl Style {
    /// Reads `class` as the reader `read` does, and gives the two words it
    /// wrote. Gives `None` when the class names nothing of that kind, when it
    /// is too long to be lent, or when the reader needs more room than it is
    /// lent. In the last two cases the Rust gives the same answer.
    fn read(&self, read: ReadClass, class: &str) -> Option<[usize; 2]> {
        // A reader reads a byte through the word of eight bytes that holds it,
        // so the class is lent in words of its own.
        let mut room = [0usize; 8];
        let (text, len) = crate::lend(class, &mut room)?;
        let (mut out, mut work) = ([0usize; 2], [0usize; WORK]);
        // SAFETY: the reader is lent the class in `room`, two words and the words of `work`.
        let code = unsafe { read(text, len, out.as_mut_ptr(), work.as_mut_ptr(), work.len()) };
        (code == 1).then_some(out)
    }

    /// The leading a class names, as `leading` does in the Rust: 1 and a
    /// number of points, or 2 and a multiple of the size of the font. `None`
    /// when the class names none.
    pub fn leading_of(&self, class: &str) -> Option<(u8, f32)> {
        let [kind, bits] = self.read(self.leading, class)?;
        Some((kind as u8, f32::from_bits(bits as u32)))
    }

    /// The width of a border that a class names, in points, as `border_width`
    /// does in the Rust.
    pub fn border_width_of(&self, class: &str) -> Option<f32> {
        let [bits, _] = self.read(self.border_width, class)?;
        Some(f32::from_bits(bits as u32))
    }

    /// The sides a border names, as a bit each, and its width in points, as
    /// `border` does in the Rust.
    pub fn border_of(&self, class: &str) -> Option<(u8, f32)> {
        let [sides, bits] = self.read(self.border, class)?;
        Some((sides as u8, f32::from_bits(bits as u32)))
    }

    /// The corners a radius names, as a bit each, and the radius in points, as
    /// `rounding` does in the Rust.
    pub fn rounding_of(&self, class: &str) -> Option<(u8, f32)> {
        let [corners, bits] = self.read(self.rounding, class)?;
        Some((corners as u8, f32::from_bits(bits as u32)))
    }

    /// The gap in points that the token of a class names, as `gap_points` does
    /// in the Rust.
    pub fn gap_points_of(&self, token: &str) -> Option<f32> {
        let [bits, _] = self.read(self.gap_points, token)?;
        Some(f32::from_bits(bits as u32))
    }

    /// The gaps across and along the main axis of a stack, as `stack_gaps`
    /// does in the Rust. Gives `None` when the classes are too many or too
    /// long to be lent, or when the reader needs more room than it is lent.
    pub fn stack_gaps_of(&self, classes: &[&str], spacing: f32, scale: f32) -> Option<(f32, f32)> {
        // Every class is lent in words of its own, the first where the last
        // word of the one before ends.
        const ROOM: usize = 48;
        let words = |class: &str| class.len().div_ceil(core::mem::size_of::<usize>());
        if classes.len() > ROOM || classes.iter().map(|class| words(class)).sum::<usize>() > ROOM {
            return None;
        }
        let mut room = [0usize; ROOM];
        let mut lent = [(0usize, 0usize); ROOM];
        let mut next = 0;
        for (class, place) in classes.iter().zip(&mut lent) {
            let Some((text, len)) = crate::lend(class, &mut room[next..]) else {
                return None;
            };
            *place = (text as usize, len);
            next += words(class);
        }
        let (mut out, mut work) = ([0usize; 2], [0usize; WORK]);
        // SAFETY: the function is lent as many pairs of words as there are classes, each naming a class lent in `room`, two words and the words of `work`.
        let code = unsafe {
            (self.stack_gaps)(
                lent.as_ptr().cast(),
                classes.len(),
                spacing.to_bits() as usize,
                scale.to_bits() as usize,
                out.as_mut_ptr(),
                work.as_mut_ptr(),
                work.len(),
            )
        };
        (code == 1).then(|| (f32::from_bits(out[0] as u32), f32::from_bits(out[1] as u32)))
    }
}
