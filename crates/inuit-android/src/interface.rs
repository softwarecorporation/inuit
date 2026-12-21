//! What `include/inuit_android.h` declares: the structures a program passes and
//! the codes the functions return. They are built for every target, and the test
//! `tests/interface.rs` checks them against the header, so the two cannot drift
//! apart.

use core::ffi::c_void;

/// The value of `INUIT_DRAWN` in the header.
pub const DRAWN: i32 = 0;
/// The value of `INUIT_UNCHANGED` in the header.
pub const UNCHANGED: i32 = 1;
/// The value of `INUIT_BAD_DATA` in the header.
pub const BAD_DATA: i32 = -1;

/// The values of the `INUIT_KEY_` constants in the header.
pub const KEY_BACKSPACE: i32 = 1;
pub const KEY_DELETE: i32 = 2;
pub const KEY_LEFT: i32 = 3;
pub const KEY_RIGHT: i32 = 4;
pub const KEY_START: i32 = 5;
pub const KEY_END: i32 = 6;
pub const KEY_SELECT_ALL: i32 = 7;
pub const KEY_ENTER: i32 = 8;
pub const KEY_ESCAPE: i32 = 9;
pub const KEY_TAB: i32 = 10;
pub const KEY_UP: i32 = 11;
pub const KEY_DOWN: i32 = 12;
/// Added to a key that moves the caret to keep the start of the selection.
pub const KEY_EXTEND: i32 = 0x100;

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

