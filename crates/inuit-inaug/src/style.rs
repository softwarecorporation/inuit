//! The binding of `inaug/style.in`, the class names that name a leading, a
//! border, a radius and a gap. That file imports `inaug/decimal.in` and
//! `inaug/soft.in`, so the library also holds the functions of the reader of
//! decimals and of the arithmetic in software. This binding names the functions
//! of its own file and of the reader, as [`Style::called`] says. The binding of
//! the arithmetic names the others, so a program that uses only this binding
//! must call [`crate::soft`] too, or the linker removes them.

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
pub type ReadClass = unsafe extern "C" fn(text: *const u8, len: usize, out: *mut usize, work: *mut usize, room: usize) -> isize;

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
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly, and every function of the reader of
    // decimals too, since the functions of this file call them.
    called: [unsafe extern "C" fn(); 19],
    // The reader of decimals, named for the same reason.
    decimal_read: crate::ReadDecimal,
}

impl Style {
    /// How many functions of `inaug/style.in` and of `inaug/decimal.in` this
    /// binding names, which keeps them all for the linker.
    pub fn kept(&self) -> usize {
        7 + self.called.len()
    }

    /// The reader of decimals that the library holds, as [`crate::decimal`]
    /// gives it.
    pub fn decimal(&self) -> crate::ReadDecimal {
        self.decimal_read
    }
}

/// The functions of `inaug/style.in`, or `None` without the library.
#[cfg(inauguration_style)]
pub fn style() -> Option<&'static Style> {
    unsafe extern "C" {
        #[link_name = "inuit-style-leading"]
        fn leading(text: *const u8, len: usize, out: *mut usize, work: *mut usize, room: usize) -> isize;
        #[link_name = "inuit-style-border-width"]
        fn border_width(text: *const u8, len: usize, out: *mut usize, work: *mut usize, room: usize) -> isize;
        #[link_name = "inuit-style-border"]
        fn border(text: *const u8, len: usize, out: *mut usize, work: *mut usize, room: usize) -> isize;
        #[link_name = "inuit-style-rounding"]
        fn rounding(text: *const u8, len: usize, out: *mut usize, work: *mut usize, room: usize) -> isize;
        #[link_name = "inuit-style-gap-points"]
        fn gap_points(text: *const u8, len: usize, out: *mut usize, work: *mut usize, room: usize) -> isize;
        #[link_name = "inuit-style-stack-gaps"]
        fn stack_gaps(
            classes: *const usize,
            count: usize,
            spacing: usize,
            scale: usize,
            out: *mut usize,
            work: *mut usize,
            room: usize,
        ) -> isize;
        #[link_name = "style-matches"]
        fn with_matches();
        #[link_name = "style-is"]
        fn with_is();
        #[link_name = "style-ends"]
        fn with_ends();
        #[link_name = "style-lives"]
        fn with_lives();
        #[link_name = "style-not-negative"]
        fn with_not_negative();
        #[link_name = "style-above-two"]
        fn with_above_two();
        #[link_name = "style-times-power"]
        fn with_times_power();
        #[link_name = "style-four-times"]
        fn with_four_times();
        #[link_name = "inuit-decimal-read"]
        fn decimal_read(text: *const u8, len: usize, work: *mut usize, room: usize) -> isize;
        #[link_name = "decimal-byte"]
        fn with_byte();
        #[link_name = "decimal-digit"]
        fn with_digit();
        #[link_name = "decimal-ten"]
        fn with_ten();
        #[link_name = "decimal-zero"]
        fn with_zero();
        #[link_name = "decimal-step"]
        fn with_step();
        #[link_name = "decimal-raise"]
        fn with_raise();
        #[link_name = "decimal-divide"]
        fn with_divide();
        #[link_name = "decimal-bits"]
        fn with_bits();
        #[link_name = "decimal-drop"]
        fn with_drop();
        #[link_name = "decimal-special"]
        fn with_special();
        #[link_name = "decimal-round"]
        fn with_round();
    }
    static STYLE: Style = Style {
        leading,
        border_width,
        border,
        rounding,
        gap_points,
        stack_gaps,
        called: [
            with_matches,
            with_is,
            with_ends,
            with_lives,
            with_not_negative,
            with_above_two,
            with_times_power,
            with_four_times,
            with_byte,
            with_digit,
            with_ten,
            with_zero,
            with_step,
            with_raise,
            with_divide,
            with_bits,
            with_drop,
            with_special,
            with_round,
        ],
        decimal_read,
    };
    Some(&STYLE)
}

#[cfg(not(inauguration_style))]
pub fn style() -> Option<&'static Style> {
    None
}
