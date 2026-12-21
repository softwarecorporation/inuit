//! What `include/inuit_ios.h` declares: the structures a program passes and the
//! codes the functions return. They are built for every target, and the test
//! `tests/interface.rs` checks them against the header, so the two cannot drift
//! apart.

use core::ffi::c_void;

/// The value of `INUIT_DRAWN` in the header: new data, drawn again.
pub const DRAWN: i32 = 0;
/// The value of `INUIT_UNCHANGED` in the header.
pub const UNCHANGED: i32 = 1;
/// The value of `INUIT_BAD_DATA` in the header: not a JSON object.
pub const BAD_DATA: i32 = -1;

/// A rectangle in the coordinates of the parent view, in points. It has the
/// layout of the C structure `inuit_rect`.
#[repr(C)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A font file and the face of it that draws. It has the layout of the C
/// structure `inuit_font`.
#[repr(C)]
pub struct Font {
    pub file: *const u8,
    pub length: usize,
    pub face: u32,
}

/// The fonts a screen is drawn with. It has the layout of the C structure
/// `inuit_fonts`.
#[repr(C)]
pub struct Fonts {
    pub sans: Font,
    pub bold: Font,
    pub mono: Font,
}

/// The callback a program gives for the events of a screen.
pub type Event = Option<unsafe extern "C" fn(user: *mut c_void, line: *const u8, length: usize)>;
