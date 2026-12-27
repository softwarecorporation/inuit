//! Names what a person does to a window and what a program does when its
//! screen needs a frame, in words that do not depend on the system, so that a
//! screen behaves the same on a desktop and on a phone. Linux presents
//! Vulkan or software frames over Wayland or X11.
//!
//! AppKit hosts a Metal layer on macOS. Win32 hosts a Vulkan swapchain on
//! Windows, with a fallback to a bitmap when presentation is unavailable.
//!
//! The window knows nothing about how a screen is made. When something
//! changed, such as a resize, a click or a key, it asks the program that opened
//! it for the drawing records of the next frame and presents them. What
//! a person did reaches the program as a list of [`Input`], in words that do not
//! depend on the system, so a program can replay them in a test or headlessly.

#![forbid(unsafe_op_in_unsafe_fn)]

use inuit_core::edit::Move;

/// A key that gives no text of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Escape,
    Tab,
    BackTab,
    Up,
    Down,
    /// Remove the selection, or when nothing is selected the character
    /// before the caret.
    Backspace,
    /// Remove the selection, or when nothing is selected the character at
    /// the caret.
    Delete,
    /// Move the caret to where `to` says. With `extend` the anchor of the
    /// selection stays where it was, as it does when Shift is held, so the
    /// selection grows or shrinks; without it nothing stays selected.
    Move { to: Move, extend: bool },
    /// Select all the text.
    SelectAll,
    /// A named shortcut, such as `shift+cmd+k`. This event changes no text.
    /// The view sends any resulting edit separately.
    Command(Chord),
    /// A modifier key pressed on its own, or released on its own. `modifier`
    /// is one of `ctrl`, `alt`, `shift`, `cmd`, `caps-lock` and `fn`. A
    /// modifier on its own is never text, changes no field and does not end
    /// a capture of a key. For `caps-lock`, `pressed` says whether Caps Lock
    /// is on.
    Modifier { modifier: &'static str, pressed: bool },
}

impl Key {
    /// The spelling shared by native events and headless scripts.
    pub fn chord(name: &str, ctrl: bool, alt: bool, shift: bool, cmd: bool) -> String {
        let mut chord = String::new();
        for (held, prefix) in [(ctrl, "ctrl+"), (alt, "alt+"), (shift, "shift+"), (cmd, "cmd+")] {
            if held {
                chord.push_str(prefix);
            }
        }
        chord.push_str(&name.to_lowercase());
        chord
    }
}

/// A shortcut by two names, so that it survives a change of keyboard layout.
///
/// `name` is what the key gives in the keyboard layout that is active, so it
/// changes with the layout: on a Russian layout it is `shift+к` where the
/// layout of the United States gives `shift+k`. `physical` is the same key by
/// its place on the keyboard, with the same modifiers, and it is the name a
/// program keeps, as a hotkey does. It is `None` for a key whose place the
/// layout of the United States has no name for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub name: String,
    pub physical: Option<String>,
}

impl Chord {
    /// A shortcut that a script names. A script writes a name that needs no
    /// keyboard layout, so the key has that name by its place as well.
    pub fn named(name: impl Into<String>) -> Self {
        let name = name.into();
        Self { physical: Some(name.clone()), name }
    }
}

/// What a person did to a window since the last frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// A click at a point of the screen, in device pixels from its top left.
    Tap(f32, f32),
    /// The left mouse button was pressed, in device pixels from the top left.
    PressDown(f32, f32),
    /// The left mouse button was released, in device pixels from the top left.
    PressUp(f32, f32),
    /// The left mouse button is down and the pointer moved, in device pixels.
    Drag(f32, f32),
    /// Pointer position in device pixels, or None on exit.
    Hover(Option<(f32, f32)>),
    /// Device-pixel location and movement of the viewport in points.
    Scroll { x: f32, y: f32, dx: f32, dy: f32 },
    /// A finger dragged the content under it, as a list scrolls under a finger:
    /// the place is in device pixels and the movement in points, as for
    /// [`Self::Scroll`]. A finger is no pointer. No row is marked as hovered
    /// where it is, a row that was hovered no longer is, and a press the
    /// finger began ends without a tap.
    FingerScroll { x: f32, y: f32, dx: f32, dy: f32 },
    /// Text to put in place of the selection, or at the caret: typed on the
    /// keyboard, or confirmed by an input method.
    Text(String),
    /// Text an input method is composing, which stands in the place of the
    /// selection until it is confirmed or dropped. `selected` is the part of
    /// it that is selected, in UTF-16 units of `text`, as the system counts.
    Marked { text: String, selected: std::ops::Range<usize> },
    /// An input method's composition ended without new text, and what it was
    /// composing stays in the field as it is.
    Unmarked,
    /// Text to put in place of a range of the text of the field that has the
    /// focus, as the keyboard of a phone gives it. `range` is in UTF-16 units
    /// of that text, counted from its start, as the keyboard counts them. What
    /// the field has selected does not matter. The caret stands after the new
    /// text.
    Replace { range: std::ops::Range<usize>, text: String },
    /// Put the selection of the field that has the focus from `anchor` to
    /// `caret`, in UTF-16 units of its text, as the keyboard of a phone asks.
    /// The text does not change.
    Select { caret: usize, anchor: usize },
    /// A key that gives no text of its own.
    Key(Key),
    /// Text to put in place of the selection, read from the clipboard.
    Pasted(String),
}

/// Metadata retained after the frame arena is released. Relationships use
/// paths rather than the node indices of a particular frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Semantics {
    pub role: String,
    pub form_name: String,
    pub input_type: String,
    pub value: String,
    pub min: String,
    pub max: String,
    pub step: String,
    pub required: bool,
    pub invalid: bool,
    pub html_for: String,
    pub label_for: String,
    pub labelled_by: String,
}

/// A control from the last drawing, in points from the top left of the view.
pub struct Control {
    pub path: String,
    pub role: inuit_core::tree::Role,
    pub semantics: Semantics,
    pub name: String,
    pub rect: [f32; 4],
    pub focused: bool,
    pub disabled: bool,
    pub pressed: bool,
    pub value: Option<String>,
    pub activate: std::rc::Rc<dyn Fn()>,
}

/// What a program does when its window needs a frame.
pub trait Frames {
    /// Called once when the Linux host selects Wayland, before keyboard input.
    /// Repeats on this backend come from a client timer, not server key presses.
    #[cfg(target_os = "linux")]
    fn wayland_keyboard(&mut self) {}

    /// Called immediately before `frame` on macOS, after acquiring a drawable.
    /// Retarget at `now`, sample at `target`, and keep requesting frames via
    /// `needs_frame` while the sample is moving.
    #[cfg(target_os = "macos")]
    fn frame_time(&mut self, _time: FrameTime) {}

    /// On the main thread, before the next input batch. Only `Some` confirms
    /// display. Promote that frame's hit geometry, not the latest submission.
    /// `None` retires a failed, skipped or superseded candidate.
    #[cfg(target_os = "macos")]
    fn presentation(&mut self, _time: FrameTime, _displayed: Option<f64>) {}

    /// Wrappers should forward this along with `frame`. A new frame replaces
    /// the controls and their actions, even if their paths are unchanged.
    fn accessibility(&self) -> &[Control] {
        &[]
    }

    /// Identity of a control in the current accessibility slice. Wrappers
    /// should forward this with `accessibility` when paths name list slots.
    fn reader_key(&self, index: usize) -> std::borrow::Cow<'_, str> {
        self.accessibility()[index].path.as_str().into()
    }

    /// Connect a native keyboard before it starts delivering input. A wrapper
    /// around another screen should forward this call along with `frame`.
    /// The keyboard consumes the flag once, before interpreting a key down.
    fn key_capture(&mut self) -> Option<std::rc::Rc<std::cell::Cell<bool>>> {
        None
    }

    /// Private adapter hook. Route plain Escape through the regular keyboard
    /// path instead of quitting a standalone AppKit window.
    #[cfg(all(target_os = "macos", feature = "macos-escape"))]
    #[doc(hidden)]
    fn handles_escape(&self) -> bool {
        false
    }

    /// Request AppKit line counts for this window, independently of other
    /// windows linked with the same adapter features.
    #[cfg(all(target_os = "macos", feature = "macos-wheel-origin"))]
    #[doc(hidden)]
    fn macos_wheel_metadata(&self) -> bool {
        false
    }

    /// Sorted (input index, vertical lines) for the next frame only. Signs
    /// match `Input::Scroll`; precise events already carry points.
    #[cfg(all(target_os = "macos", feature = "macos-wheel-origin"))]
    #[doc(hidden)]
    fn macos_wheel_lines(&mut self, _lines: Vec<(usize, f32)>) {}

    /// True when the host queued a change without a resize or input event.
    fn needs_frame(&self) -> bool {
        false
    }

    /// Whether the pointer is over a button or link in the last frame.
    /// Wrappers should forward this along with `frame`.
    fn pointing_hand(&self) -> bool {
        false
    }

    /// Gives the drawing records of the screen at a size to `draw`.
    ///
    /// `width` and `height` are in points, and `scale` is device pixels per
    /// point. `input` is what a person did since the last frame, in the order
    /// it happened: a click, typed text, a key. A click is in device pixels of
    /// this frame. The records are valid only until `draw` returns.
    ///
    /// A window keeps its renderer across frames. A wrapper that switches
    /// between independent runtimes should forward every frame as
    /// `|mut source| { source.marks = &[]; draw(source) }` so the renderer
    /// compares mask bytes instead of reusing another runtime's page marks.
    fn frame(&mut self, width: f32, height: f32, scale: f32, input: &[Input], draw: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String>;

    /// Like `frame`, with the sorted, zero-based indices of inputs generated
    /// by known keyboard repeats. Hosts without repeat information call
    /// `frame` directly or supply an empty slice.
    fn frame_with_repeats(&mut self, width: f32, height: f32, scale: f32, input: &[Input], _repeats: &[usize], draw: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String> {
        self.frame(width, height, scale, input, draw)
    }

    /// Where the caret of the field that has the focus is, as a rectangle in
    /// device pixels from the top left of the screen at the size of the last
    /// frame. An input method shows its candidates beside it. `None` when the
    /// screen has no caret to show.
    fn caret_rect(&self) -> Option<(f32, f32, f32, f32)> {
        None
    }

    /// The text of the field that has the focus, where its selection starts
    /// and ends, and what an input method is composing in it, all in UTF-16
    /// units, as a keyboard counts them. `None` when no field has the focus.
    fn field(&self) -> Option<Field> {
        None
    }
}

/// The state of the field that has the focus, for the keyboard of a phone,
/// which asks a view that is a text input of the system for it. Every position
/// is in UTF-16 units of `text`, as the keyboard counts them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub text: String,
    /// The caret, and the start of the selection when text is selected.
    pub caret: usize,
    pub anchor: usize,
    /// Where the text an input method is composing starts and ends, when it
    /// composes any.
    pub marked: Option<(usize, usize)>,
}

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{Options, show};

#[cfg(target_os = "macos")]
mod window;

#[cfg(target_os = "macos")]
pub use window::{Attached, FrameTime, InputView, Options, Window, attach, show};

#[cfg(any(target_os = "linux", test))]
mod linux;

#[cfg(target_os = "linux")]
pub use linux::{Options, show};
#[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
#[doc(hidden)]
pub use linux::{LinuxFrames, show_with_origin};
