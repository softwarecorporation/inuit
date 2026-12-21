//! The look Inuit gives a screen where the template leaves it open.
//!
//! A template names sizes and colours with classes, and Crepuscularity writes
//! them into View IR. A plain `button`, a plain `list` or a text with no size
//! says nothing, and these values are used then. They are in points; the
//! reader multiplies them by the scale of the screen.

use crate::color::{rgba, Color};

/// The size of text that names no size.
pub const FONT_SIZE: f32 = 17.0;

/// The colour of text that names no colour.
pub const TEXT: Color = rgba(0x18, 0x18, 0x1b, 0xff);

/// The colour behind everything on the screen.
pub const SCREEN_BACKGROUND: Color = rgba(0xff, 0xff, 0xff, 0xff);

/// What a button is filled with when it names no background.
pub const BUTTON_BACKGROUND: Color = rgba(0xf4, 0xf4, 0xf5, 0xff);

/// The corner radius of a button that names none.
pub const BUTTON_RADIUS: f32 = 12.0;

/// The space between a button's edge and its content when it names none.
pub const BUTTON_PADDING: f32 = 16.0;

/// The corner radius of an input that names none.
pub const INPUT_RADIUS: f32 = 10.0;

/// The gap between the sections of a list that names none.
pub const LIST_SPACING: f32 = 24.0;

/// The colour of a divider that names no colour.
pub const DIVIDER: Color = rgba(0xe4, 0xe4, 0xe7, 0xff);
