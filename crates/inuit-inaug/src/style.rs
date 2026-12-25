//! The binding of `inaug/layout/style.in`, the class names that name a leading, a
//! border, a radius and a gap. That file imports `inaug/layout/decimal.in` and
//! `inaug/layout/soft.in`, so the library also holds the functions of the reader of
//! decimals and of the arithmetic in software.

/// Highest matching width tier, before device scaling.
pub fn viewport_tier(width: f32) -> usize {
    let points = width as u32;
    #[cfg(inauguration_style)]
    if style().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-style-viewport"]
            fn tier(width: usize) -> usize;
        }
        // SAFETY: the function takes only a nonnegative integer by value.
        return unsafe { tier(points as usize) };
    }
    [640, 768, 1024, 1280, 1536].partition_point(|&min| points >= min)
}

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
/// `out` and `room` writable words of eight bytes at `work`. The class is read
/// one byte at a time, so nothing beyond its `len` bytes is read, wherever it
/// ends.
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

/// The functions of `inaug/layout/style.in`, each with the C calling convention.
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
}

// The functions of `inaug/layout/style.in`, which only a build that has linked their library declares.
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

}

/// The functions of `inaug/layout/style.in`.
#[cfg(inauguration_style)]
static STYLE: Style = Style {
    leading,
    border_width,
    border,
    rounding,
    gap_points,
    stack_gaps,
};

/// The functions of `inaug/layout/style.in`, or `None` without the library.
#[cfg(inauguration_style)]
pub fn style() -> Option<&'static Style> {
    crate::given(&STYLE)
}

#[cfg(not(inauguration_style))]
pub fn style() -> Option<&'static Style> {
    None
}

/// How many words of work a reader of a class is lent. A number in a class
/// has few digits, and nine of them fit in one limb of the reader.
const WORK: usize = 8;

/// The fractional pivot of a transformed group.
pub fn group_origin(class: &str) -> Option<[f32; 2]> {
    #[cfg(all(inauguration_style, target_endian = "little"))]
    if style().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-style-origin"]
            fn origin(text: *const u8, len: usize, out: *mut usize) -> isize;
        }
        let mut out = [0; 2];
        // SAFETY: the reader borrows the class and writes two words on success.
        let read = unsafe { origin(class.as_ptr(), class.len(), out.as_mut_ptr()) };
        return (read == 1).then(|| out.map(|bits| f32::from_bits(bits as u32)));
    }
    Some(match class.strip_prefix("origin-")? {
        "top-left" => [0., 0.],
        "top" => [0.5, 0.],
        "top-right" => [1., 0.],
        "left" => [0., 0.5],
        "center" => [0.5, 0.5],
        "right" => [1., 0.5],
        "bottom-left" => [0., 1.],
        "bottom" => [0.5, 1.],
        "bottom-right" => [1., 1.],
        _ => return None,
    })
}

/// Native 0.7 preserves blur utilities in classes without a resolved field.
pub fn group_blur(class: &str) -> Option<f32> {
    if let Some(value) = class.strip_prefix("blur-[") {
        return value.strip_suffix("px]")?.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.);
    }
    #[cfg(all(inauguration_style, target_endian = "little"))]
    if style().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-style-blur"]
            fn blur(text: *const u8, len: usize) -> isize;
        }
        // SAFETY: the reader borrows only the class bytes.
        return u8::try_from(unsafe { blur(class.as_ptr(), class.len()) }).ok().map(f32::from);
    }
    Some(match class {
        "blur-none" => 0., "blur-sm" => 4., "blur" => 8., "blur-md" => 12.,
        "blur-lg" => 16., "blur-xl" => 24., "blur-2xl" => 40., "blur-3xl" => 64.,
        _ => return None,
    })
}

/// A positive line clamp, zero for `truncate`, or no line limit utility.
pub fn line_limit_of(class: &str) -> Option<u32> {
    #[cfg(all(inauguration_style, target_endian = "little"))]
    if style().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-style-line-limit"]
            fn limit(text: *const u8, len: usize) -> isize;
        }
        // SAFETY: the reader only inspects bytes within the borrowed class.
        return u32::try_from(unsafe { limit(class.as_ptr(), class.len()) }).ok();
    }
    if class == "truncate" { return Some(0); }
    class.strip_prefix("line-clamp-")?.parse::<i32>().ok().filter(|n| *n > 0).map(|n| n as u32)
}

impl Style {
    /// Reads `class` as the reader `read` does, and gives the two words it
    /// wrote. Gives `None` when the class names nothing of that kind or when
    /// the reader needs more room than it is lent. In the second case the Rust
    /// gives the same answer.
    fn read(&self, read: ReadClass, class: &str) -> Option<[usize; 2]> {
        let (mut out, mut work) = ([0usize; 2], [0usize; WORK]);
        // SAFETY: the reader is lent the class, two words and the words of `work`, and it reads no byte beyond the class.
        let code = unsafe { read(class.as_ptr(), class.len(), out.as_mut_ptr(), work.as_mut_ptr(), work.len()) };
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
    /// does in the Rust. Gives `None` when there are more than 48 classes, or
    /// when the reader needs more room than it is lent.
    pub fn stack_gaps_of(&self, classes: &[&str], spacing: f32, scale: f32) -> Option<(f32, f32)> {
        // Every class is lent as a pair of words: where its bytes lie and how
        // many they are.
        match classes.len() {
            0 => Some((spacing, spacing)),
            1..=4 => self.read_gaps::<4>(classes, spacing, scale),
            5..=48 => self.read_gaps::<48>(classes, spacing, scale),
            _ => None,
        }
    }

    #[inline(never)]
    fn read_gaps<const MOST: usize>(&self, classes: &[&str], spacing: f32, scale: f32) -> Option<(f32, f32)> {
        let mut lent = [[0usize; 2]; MOST];
        for (class, place) in classes.iter().zip(&mut lent) {
            *place = [class.as_ptr() as usize, class.len()];
        }
        // The reader writes the gap of one class to a third word before it
        // keeps it, so three words are lent, and not two.
        let (mut out, mut work) = ([0usize; 3], [0usize; WORK]);
        // SAFETY: the function is lent as many pairs of words as there are classes, each naming the bytes of a class, three words and the words of `work`.
        let code = unsafe {
            (self.stack_gaps)(
                lent.as_ptr().cast(),
                classes.len().min(MOST),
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
