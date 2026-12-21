//! A screen and the surface of an Android window it is drawn on.
//!
//! The screen is `inuit::ScreenFrames`, which keeps the data and the fields of
//! the screen and reports its events. What a person did reaches it as a list of
//! [`Input`], in the words of `inuit-window`, which a Kotlin view forwards
//! through the C interface of `include/inuit_android.h`.
//!
//! The surface of a view goes away whenever its window is hidden, and is made
//! anew when the window returns. A screen that loses its surface is kept, with
//! its data and the text of its fields, and is given the new surface: it is not
//! built again from the source, and the program does not give the data again.

use std::cell::Cell;
use std::rc::Rc;

#[cfg(target_os = "android")]
use inuit_gpu::{ANativeWindow, Outcome, Presenter};
#[cfg(not(target_os = "android"))]
use crate::tests::{ANativeWindow, Outcome, Presenter};
use inuit::ScreenHandle;
use inuit_core::edit::Move;
use inuit_window::{Frames, Input, Key};

/// A screen that has no surface: what is kept between two surfaces of one view.
pub struct Kept {
    frames: Box<dyn Frames>,
    /// Takes new data for the screen.
    handle: ScreenHandle,
    /// The device pixels of the surface for each point of the screen.
    scale: f32,
    /// What the view forwarded since the last frame.
    input: Vec<Input>,
    /// Whether the screen has to be drawn again.
    dirty: bool,
    /// Set when a frame failed. Nothing is tried again until something changes.
    failed: bool,
    /// Set when the program ended the screen. The event callback is not called
    /// after that, even in the frame that was being drawn when it happened.
    ended: Rc<Cell<bool>>,
}

/// A screen drawn with Vulkan onto a surface, and presented there.
pub struct Screen {
    presenter: Presenter,
    /// The view in device pixels, which can be rotated relative to the swapchain.
    view_size: Option<(u32, u32)>,
    kept: Kept,
}

impl Kept {
    /// A screen for a surface that has `scale` device pixels for each point of
    /// the screen. It has no surface until [`attach`](Self::attach). `ended` is
    /// set when the screen is ended, and the event callback reads it before
    /// each event.
    pub fn new(scale: f32, frames: Box<dyn Frames>, handle: ScreenHandle, ended: Rc<Cell<bool>>) -> Result<Self, String> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err("the scale of the screen must be above zero".into());
        }
        Ok(Self { frames, handle, scale, input: Vec::new(), dirty: true, failed: false, ended })
    }

    /// Gives the screen the surface of `window`, which is kept alive until the
    /// screen is parked again or dropped.
    pub fn attach(mut self, window: *mut ANativeWindow) -> Result<Screen, String> {
        self.changed();
        Ok(Screen { presenter: Presenter::new(window)?, view_size: None, kept: self })
    }

    /// Notes that something changed since the screen was last drawn.
    fn changed(&mut self) {
        self.dirty = true;
        self.failed = false;
    }

    /// Gives the screen new data. Returns false when the bytes are the same as
    /// before and nothing is laid out again.
    pub fn set_data(&mut self, data: &[u8]) -> Result<bool, String> {
        let changed = self.handle.set_data(data)?;
        if changed {
            self.changed();
        }
        Ok(changed)
    }

    /// Puts one thing the view forwarded on the list the next frame is given.
    fn push(&mut self, input: Input) {
        self.input.push(input);
        self.failed = false;
    }

    /// A touch at a point of the screen, in points from its top left corner.
    pub fn tap(&mut self, x: f32, y: f32) {
        self.push(Input::Tap(x * self.scale, y * self.scale));
    }

    /// A finger at a point of the screen, in points from its top left corner,
    /// which dragged the content by `dx` and `dy` points since the last call.
    /// The box under the point that can scroll moves with it, as it does when a
    /// wheel turns on a Mac: a drag up the screen shows what lies below.
    pub fn scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        self.push(Input::Scroll { x: x * self.scale, y: y * self.scale, dx, dy });
    }

    /// The finger left the screen after it dragged it: nothing is hovered. A
    /// box scrolled by a drag takes the hover of a mouse otherwise, and keeps
    /// the row under the finger marked.
    pub fn leave(&mut self) {
        self.push(Input::Hover(None));
    }

    /// Text that the keyboard or an input method confirmed.
    pub fn text(&mut self, text: &[u8]) {
        let Ok(text) = std::str::from_utf8(text) else { return };
        self.push(Input::Text(text.to_owned()));
    }

    /// Text that an input method is composing, with the caret inside it in
    /// UTF-16 units.
    pub fn composing(&mut self, text: &[u8], cursor: i32) {
        let Ok(text) = std::str::from_utf8(text) else { return };
        // Composing text takes the place of what was being composed. Composing
        // no text removes it; the method of a keyboard that ends a composition
        // without new text keeps it, and that is `unmark`.
        let cursor = cursor.max(0) as usize;
        self.push(Input::Marked { text: text.to_owned(), selected: cursor.min(text.encode_utf16().count())..cursor.min(text.encode_utf16().count()) });
    }

    /// An input method stopped composing without confirming new text.
    pub fn unmark(&mut self) {
        self.push(Input::Unmarked);
    }

    /// A key that gives no text of its own, one of the values of the header.
    pub fn key(&mut self, key: i32) {
        let extend = key & crate::interface::KEY_EXTEND != 0;
        let input = match key & !crate::interface::KEY_EXTEND {
            crate::interface::KEY_BACKSPACE => Input::Key(Key::Backspace),
            crate::interface::KEY_DELETE => Input::Key(Key::Delete),
            crate::interface::KEY_LEFT => Input::Key(Key::Move { to: Move::Backward, extend }),
            crate::interface::KEY_RIGHT => Input::Key(Key::Move { to: Move::Forward, extend }),
            crate::interface::KEY_START => Input::Key(Key::Move { to: Move::Start, extend }),
            crate::interface::KEY_END => Input::Key(Key::Move { to: Move::End, extend }),
            crate::interface::KEY_SELECT_ALL => Input::Key(Key::SelectAll),
            crate::interface::KEY_ENTER => Input::Key(Key::Enter),
            crate::interface::KEY_ESCAPE => Input::Key(Key::Escape),
            crate::interface::KEY_TAB => Input::Key(Key::Tab),
            crate::interface::KEY_UP => Input::Key(Key::Up),
            crate::interface::KEY_DOWN => Input::Key(Key::Down),
            _ => return,
        };
        self.push(input);
    }

    /// True when something changed since the screen was last drawn.
    fn dirty(&self) -> bool {
        self.dirty || self.frames.needs_frame() || !self.input.is_empty()
    }

    /// Where the caret of the field that has the focus is, in points from the
    /// top left corner of the screen: the left, the top, the width and the
    /// height.
    pub fn caret(&self) -> Option<[f32; 4]> {
        self.frames.caret_rect().map(|(x, y, w, h)| [x / self.scale, y / self.scale, w / self.scale, h / self.scale])
    }

    /// The caret and the start of the selection of the field that has the
    /// focus, in UTF-16 units from the start of its text, and the text an input
    /// method is composing in it. `None` when no field has the focus.
    pub fn selection(&self) -> Option<([i32; 2], Option<(usize, usize)>)> {
        let field = self.frames.field()?;
        Some(([field.caret as i32, field.anchor as i32], field.marked))
    }
}

impl Screen {
    /// True once the program ended the screen. No event is reported after that.
    pub fn ended(&self) -> bool {
        self.kept.ended.get()
    }

    /// Notes that the program ended the screen: no event is reported after it.
    pub fn end(&mut self) {
        self.kept.ended.set(true);
    }

    /// Lays out the next frame in the same coordinates as the view's touches.
    pub fn set_frame(&mut self, width: u32, height: u32) {
        self.view_size = Some((width, height));
        self.kept.changed();
    }

    /// Gives the screen new data. Returns false when the bytes are the same as
    /// before and nothing is laid out again.
    pub fn set_data(&mut self, data: &[u8]) -> Result<bool, String> {
        self.kept.set_data(data)
    }

    /// A touch at a point of the screen, in points from its top left corner.
    pub fn tap(&mut self, x: f32, y: f32) {
        self.kept.tap(x, y);
    }

    /// A finger at a point of the screen, in points, which dragged the content
    /// by `dx` and `dy` points since the last call.
    pub fn scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        self.kept.scroll(x, y, dx, dy);
    }

    /// The finger left the screen after it dragged it: nothing is hovered.
    pub fn leave(&mut self) {
        self.kept.leave();
    }

    /// Text that the keyboard or an input method confirmed.
    pub fn text(&mut self, text: &[u8]) {
        self.kept.text(text);
    }

    /// Text that an input method is composing, with the caret inside it in
    /// UTF-16 units.
    pub fn composing(&mut self, text: &[u8], cursor: i32) {
        self.kept.composing(text, cursor);
    }

    /// An input method stopped composing without confirming new text.
    pub fn unmark(&mut self) {
        self.kept.unmark();
    }

    /// A key that gives no text of its own, one of the values of the header.
    pub fn key(&mut self, key: i32) {
        self.kept.key(key);
    }

    /// Where the caret of the field that has the focus is, in points from the
    /// top left corner of the screen: the left, the top, the width and the
    /// height.
    pub fn caret(&self) -> Option<[f32; 4]> {
        self.kept.caret()
    }

    /// The caret and the start of the selection of the field that has the
    /// focus, in UTF-16 units from the start of its text, and the text an input
    /// method is composing in it. `None` when no field has the focus.
    pub fn selection(&self) -> Option<([i32; 2], Option<(usize, usize)>)> {
        self.kept.selection()
    }

    /// Takes the surface away and keeps the screen, with its data, the text of
    /// its fields and their focus, for another surface of the same view.
    pub fn park(self) -> Kept {
        // VK_KHR_android_surface allows only one surface per window. As on
        // detach, drop the presenter here: its destructor waits for the device
        // and destroys the swapchain and surface before the view can reuse it.
        self.kept
    }

    /// Hands the surface the picture of a frame that was drawn, and draws the
    /// screen when something changed since it was last drawn. Returns whether
    /// the screen was drawn. The event callback of the screen is called from
    /// here.
    ///
    /// Nothing waits for the graphics processor. While it still has a frame, the
    /// screen is not drawn again and the call returns false; a later call hands
    /// the picture to the surface. [pending](Self::pending) says when to call
    /// again.
    pub fn frame(&mut self) -> bool {
        let free = match self.presenter.settle() {
            Ok(free) => free,
            Err(error) => return self.fail(error),
        };
        // The surface has another size: the screen is drawn again there.
        if self.presenter.stale() {
            self.kept.changed();
        }
        if !free || self.kept.failed || !self.kept.dirty() {
            return false;
        }
        self.kept.dirty = false;
        let (width, height) = match self.view_size {
            Some(size) => size,
            None => match self.presenter.size() {
                Ok(size) => size,
                Err(error) => return self.fail(error),
            },
        };
        if width == 0 || height == 0 {
            // The surface has no size now. It is drawn when it has one.
            self.kept.dirty = true;
            return false;
        }
        let kept = &mut self.kept;
        let input = std::mem::take(&mut kept.input);
        let scale = kept.scale;
        let mut busy = false;
        let mut failure = None;
        let drawn = kept.frames.frame(width as f32 / scale, height as f32 / scale, scale, &input, &mut |source| {
            match self.presenter.present(&source, width, height) {
                Ok(Outcome::Submitted) => {}
                Ok(Outcome::Busy) => busy = true,
                Err(error) => failure = Some(error),
            }
        });
        // A program may have queued new data from inside the event callback.
        kept.dirty |= kept.frames.needs_frame();
        if let Some(error) = failure.or(drawn.err()) {
            return self.fail(error);
        }
        // The surface gave no image now. The screen is drawn again on the next call.
        if busy {
            kept.dirty = true;
            return false;
        }
        true
    }

    /// True while a picture of the screen has still to reach the surface, or the
    /// screen changed since one was given to the graphics processor. The program
    /// calls [frame](Self::frame) on each frame of the display while it is true.
    pub fn pending(&self) -> bool {
        !self.kept.ended.get() && !self.kept.failed && (self.kept.dirty() || self.presenter.busy())
    }

    pub fn failed(&self) -> bool {
        self.kept.failed
    }

    /// Reports a frame that failed. Nothing is tried again until something
    /// changes, and then the screen is drawn again.
    fn fail(&mut self, error: String) -> bool {
        crate::log(&format!("inuit: the screen could not be shown: {error}"));
        self.kept.dirty = true;
        self.kept.failed = true;
        false
    }
}
