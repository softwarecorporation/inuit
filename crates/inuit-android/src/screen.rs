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
//!
//! After each frame the screen also tells what it drew to the screen reader of
//! Android: the buttons, the inputs and the texts, each with its name, and a
//! button or an input can be activated from there.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

#[cfg(target_os = "android")]
use inuit_gpu::{ANativeWindow, Outcome, Presenter};
#[cfg(not(target_os = "android"))]
use crate::tests::{ANativeWindow, Outcome, Presenter};
use inuit::ScreenHandle;
use inuit_core::edit::Move;
use inuit_core::tree::Role;
use inuit_window::{Frames, Input, Key};

/// The caret and the start of the selection of a field, in UTF-16 units from
/// the start of its text, and where the text an input method is composing in it
/// starts and ends.
pub type Selection = ([i32; 2], Option<(usize, usize)>);

/// Omit content already spoken as the name of a control.
fn belongs(all: &[inuit_window::Control], at: usize) -> bool {
    let text = &all[at];
    all.iter().any(|other| matches!(other.role, Role::Button | Role::Input) && holds(other.rect, text.rect))
        || text.role == Role::Text && names_target(all, text)
}

/// Whether this text is the child of a label whose link names a button or an input.
fn names_target(all: &[inuit_window::Control], text: &inuit_window::Control) -> bool {
    let Some(parent) = text.path.rsplit_once('/').map(|(parent, _)| parent) else {
        return false;
    };
    all.iter().any(|label| {
        label.path == parent
            && all.iter().any(|target| {
                target.path == label.semantics.label_for
                    && matches!(target.role, Role::Button | Role::Input)
            })
    })
}

/// Whether the rectangle `outer` holds the rectangle `inner`, with a point to
/// spare for the rounding of either.
fn holds(outer: [f32; 4], inner: [f32; 4]) -> bool {
    let [x, y, w, h] = outer;
    let [ix, iy, iw, ih] = inner;
    ix >= x - 1.0 && iy >= y - 1.0 && ix + iw <= x + w + 1.0 && iy + ih <= y + h + 1.0
}

// Relative edits need the field produced by every preceding input, even when
// multiple keyboard calls arrive before a frame can draw.
enum Batch {
    Inputs(Vec<Input>),
    Offset(isize),
    Remove { before: usize, after: usize, code_points: bool },
}

/// A screen that has no surface: what is kept between two surfaces of one view.
pub struct Kept {
    frames: Box<inuit::ScreenFrames>,
    /// Takes new data for the screen.
    handle: ScreenHandle,
    /// The device pixels of the surface for each point of the screen.
    scale: f32,
    /// What the view forwarded since the last frame.
    input: VecDeque<Batch>,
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
    pub fn new(scale: f32, frames: Box<inuit::ScreenFrames>, handle: ScreenHandle, ended: Rc<Cell<bool>>) -> Result<Self, String> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err("the scale of the screen must be above zero".into());
        }
        Ok(Self { frames, handle, scale, input: VecDeque::new(), dirty: true, failed: false, ended })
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
        if let Some(Batch::Inputs(inputs)) = self.input.back_mut() {
            inputs.push(input);
        } else {
            self.input.push_back(Batch::Inputs(vec![input]));
        }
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
        self.push(Input::FingerScroll { x: x * self.scale, y: y * self.scale, dx, dy });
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
    pub fn selection(&self) -> Option<Selection> {
        let field = self.frames.field()?;
        Some(([field.caret as i32, field.anchor as i32], field.marked))
    }

    /// A range a keyboard named, in UTF-16 units, with both ends kept inside
    /// the text of the field that has the focus.
    fn clipped(&self, start: i32, end: i32) -> std::ops::Range<usize> {
        let length = self.frames.field().map_or(0, |field| field.text.encode_utf16().count());
        (start.min(end).max(0) as usize).min(length)..(start.max(end).max(0) as usize).min(length)
    }

    /// What the last drawing holds for the screen reader, as a string of JSON:
    /// an array with one object for each button, input and text, in reading
    /// order, with `path`, `role` as [`inuit::role_name`] spells it, `name`,
    /// `rect` in points from the top left, `focused`, `disabled`, `pressed` and
    /// `value`: the text of an input, or null.
    ///
    /// A text inside a button or an input is left out: the name of the control
    /// joins the text inside it, and a child of its own would take the touch
    /// from the control, and pressing it would do nothing. Omit any record
    /// with a `label_for` link, regardless of role. Also omit a label's text
    /// child when that link names a button or an input. The control already
    /// carries the label, even when its own name differs.
    pub fn controls(&self) -> String {
        let all = self.frames.accessibility();
        let controls: Vec<serde_json::Value> = all
            .iter()
            .enumerate()
            .filter(|(_, control)| control.semantics.label_for.is_empty())
            .filter(|(at, control)| !matches!(control.role, Role::Text | Role::Image) || !belongs(all, *at))
            .map(|(index, control)| {
                serde_json::json!({
                    "path": control.path,
                    "readerKey": self.frames.reader_key(index),
                    "role": inuit::role_name(control.role),
                    "semanticRole": control.semantics.role,
                    "required": control.semantics.required,
                    "invalid": control.semantics.invalid,
                    "name": control.name,
                    "rect": control.rect,
                    "focused": control.focused,
                    "disabled": control.disabled,
                    "pressed": control.pressed,
                    "value": control.value,
                })
            })
            .collect();
        serde_json::to_string(&controls).unwrap_or_else(|_| "[]".to_owned())
    }

    /// Activates a button or input by its reader key. A positional path is
    /// not a handle for a loop item. The next frame
    /// presses it, as a tap on it does. Returns false when the last drawing has
    /// no control there that can be pressed, because it is gone or disabled: an
    /// element the screen reader keeps from an earlier frame then presses
    /// nothing. The action is always the one of the last drawing, never the one
    /// of an earlier frame.
    pub fn activate(&self, path: &str) -> bool {
        let Some((_, control)) = self
            .frames
            .accessibility()
            .iter()
            .enumerate()
            .find(|(i, control)| !control.disabled && matches!(control.role, Role::Button | Role::Input) && self.frames.reader_key(*i) == path)
        else {
            return false;
        };
        (control.activate)();
        true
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

    /// A correction names its own range in UTF-16 units, independent of the selection. The ends of the range are kept inside the text of the field. The keyboard says where the caret stands afterwards: after the new text when `cursor` is 1, which needs nothing more, at `cursor` places from the start of the range for less, and after the end of the new text from 2 on.
    pub fn replace(&mut self, start: i32, end: i32, cursor: i32, text: &[u8]) {
        let Ok(text) = std::str::from_utf8(text) else { return };
        let range = start.min(end).max(0) as usize..start.max(end).max(0) as usize;
        self.kept.push(Input::Replace { range, text: text.to_owned() });
        self.cursor_after(text, cursor);
    }

    // Each insertion ends at the new caret. Android counts positive positions
    // from there (1 means no movement), and nonpositive ones from the start.
    fn cursor_after(&mut self, text: &str, cursor: i32) {
        let delta = if cursor > 0 { (cursor - 1) as isize } else {
            (cursor as isize).saturating_sub_unsigned(text.encode_utf16().count())
        };
        if delta != 0 {
            self.kept.input.push_back(Batch::Offset(delta));
        }
    }

    pub fn ime(&mut self, text: &[u8], composing: bool, cursor: i32) {
        let Ok(text) = std::str::from_utf8(text) else { return };
        if composing {
            let end = text.encode_utf16().count();
            self.kept.push(Input::Marked { text: text.to_owned(), selected: end..end });
        } else {
            self.kept.push(Input::Text(text.to_owned()));
        }
        self.cursor_after(text, cursor);
    }

    pub fn remove(&mut self, before: i32, after: i32, code_points: bool) {
        self.kept.input.push_back(Batch::Remove { before: before.max(0) as usize, after: after.max(0) as usize, code_points });
        self.kept.failed = false;
    }

    /// Confirms text over a region of composition that the keyboard named before it gave the text. Android keeps the ends of such a region inside the text, and a region that has no length after that is no region: the text then goes in at the caret, as text committed with no region does.
    pub fn confirm_region(&mut self, start: i32, end: i32, cursor: i32, text: &[u8]) {
        let range = self.kept.clipped(start, end);
        if start != end && range.is_empty() {
            self.ime(text, false, cursor);
        } else {
            self.replace(start, end, cursor, text);
        }
    }

    /// Starts a composition over a region of the text of the field, as the keyboard asks before it composes. A region that has no length once its ends are kept inside the text moves the selection nowhere.
    pub fn composing_region(&mut self, start: i32, end: i32) {
        self.unmark();
        let range = self.kept.clipped(start, end);
        if !range.is_empty() {
            self.kept.push(Input::Select { anchor: range.start, caret: range.end });
        }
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
    pub fn selection(&self) -> Option<Selection> {
        self.kept.selection()
    }

    /// What the last drawing holds for the screen reader, as a string of JSON.
    /// See [`Kept::controls`].
    pub fn controls(&self) -> String {
        self.kept.controls()
    }

    /// Activates the button or the input whose reader key is given, as
    /// [`Kept::activate`] does.
    pub fn activate(&self, path: &str) -> bool {
        self.kept.activate(path)
    }

    /// Takes the surface away and keeps the screen, with its data, the text of
    /// its fields and their focus, for another surface of the same view.
    pub fn park(self) -> Kept {
        // surfaceDestroyed retires this window. Replacing a screen on a live
        // window still drops it synchronously so two presenters cannot claim it.
        self.presenter.retire();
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
        let input = match kept.input.pop_front() {
            Some(Batch::Inputs(inputs)) => inputs,
            Some(Batch::Offset(delta)) => {
                kept.frames.offset_caret(delta);
                Vec::new()
            }
            Some(Batch::Remove { before, after, code_points }) => {
                if let Err(error) = kept.frames.delete_surrounding(before, after, code_points) {
                    return self.fail(error);
                }
                Vec::new()
            }
            None => Vec::new(),
        };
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

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;

    fn editing(window: &mut ANativeWindow, text: &str) -> Screen {
        let mut screen = crate::capi::attach(window, 1., b"div\n  input #search bind=query w-full h-10\n", Some(&crate::tests::fonts()), |_| {}).unwrap();
        screen.set_data(serde_json::json!({"query":text}).to_string().as_bytes()).unwrap();
        assert!(screen.frame());
        screen.tap(10., 10.);
        assert!(screen.frame());
        screen
    }

    fn field(screen: &mut Screen) -> inuit_window::Field {
        while screen.pending() { assert!(screen.frame()); }
        screen.kept.frames.field().unwrap()
    }

    #[test]
    fn ime_commit_places_the_next_commit_before_the_inserted_text() {
        let mut window = ANativeWindow::default();
        let mut screen = editing(&mut window, "");
        screen.ime(b"ab", false, 0);
        screen.ime(b"Z", false, 1);
        assert_eq!(field(&mut screen).text, "Zab");
    }

    #[test]
    fn ime_cursor_can_leave_the_mark_without_confirming_it() {
        let mut window = ANativeWindow::default();
        let mut screen = editing(&mut window, "abcd");
        screen.kept.push(Input::Select { caret: 2, anchor: 2 });
        screen.ime(b"X", true, -1);
        assert_eq!(field(&mut screen), inuit_window::Field { text: "abXcd".into(), caret: 1, anchor: 1, marked: Some((2, 3)) });
        screen.ime(b"YZ", true, 2);
        assert_eq!(field(&mut screen), inuit_window::Field { text: "abYZcd".into(), caret: 5, anchor: 5, marked: Some((2, 4)) });
    }

    #[test]
    fn ime_deletes_utf16_units_or_code_points() {
        for (count, points) in [(2, false), (1, true)] {
            let mut window = ANativeWindow::default();
            let mut screen = editing(&mut window, "x😀");
            screen.remove(count, 0, points);
            assert_eq!(field(&mut screen).text, "x");
        }
    }

    #[test]
    fn ime_deletes_around_a_reversed_selection() {
        for points in [true, false] {
            let mut window = ANativeWindow::default();
            let mut screen = editing(&mut window, "abcde");
            screen.kept.push(Input::Select { caret: 1, anchor: 3 });
            screen.remove(1, 1, points);
            assert_eq!(field(&mut screen), inuit_window::Field { text: "bce".into(), caret: 0, anchor: 2, marked: None });
        }
    }

    #[test]
    fn a_finger_scroll_cancels_a_press_even_if_the_row_does_not_move() {
        let mut window = ANativeWindow::default();
        let taps = Rc::new(Cell::new(0));
        let count = Rc::clone(&taps);
        let source = b"div w-full\n  button @click=\"open\" w-full h-10\n    \"Next\"\n";
        let mut screen = crate::capi::attach(&raw mut window, 2.0, source, Some(&crate::tests::fonts()), move |_| {
            count.set(count.get() + 1);
        }).unwrap();
        assert!(screen.frame());
        screen.kept.push(Input::PressDown(32., 32.));
        screen.scroll(16., 16., 0., 5.);
        screen.kept.push(Input::PressUp(32., 32.));
        assert!(screen.frame());
        assert_eq!(taps.get(), 0);

        screen.kept.push(Input::PressDown(32., 32.));
        screen.kept.push(Input::PressUp(32., 32.));
        assert!(screen.frame());
        assert_eq!(taps.get(), 1);
    }

    #[test]
    fn talkback_rejects_a_retired_child_even_at_the_same_path() {
        let mut window = ANativeWindow::default();
        let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemBody":[
            {"kind":"button","label":"Open","onClick":"open"}]}]}"#;
        let lines = Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = lines.clone();
        let mut screen = crate::capi::attach(&raw mut window, 1., ir, Some(&crate::tests::fonts()), move |line| {
            log.borrow_mut().push(serde_json::from_str::<serde_json::Value>(line).unwrap());
        }).unwrap();
        let draw = |screen: &mut Screen, rows: &[u8]| {
            screen.set_data(rows).unwrap();
            assert!(screen.frame());
            serde_json::from_str::<serde_json::Value>(&screen.controls()).unwrap()
        };
        let a = draw(&mut screen, br#"{"rows":[{"id":1},{"id":2}]}"#);
        let old = a[0]["readerKey"].as_str().unwrap();
        assert!(!screen.activate("screen/rows[0]"));
        let b = draw(&mut screen, br#"{"rows":[{"id":2},{"id":1}]}"#);
        assert_eq!(b[1]["readerKey"], old);
        assert!(screen.activate(old));
        assert!(screen.frame());
        assert_eq!(lines.borrow()[0]["path"], "screen/rows[1]");
        let c = draw(&mut screen, br#"{"rows":[{"id":2},{"id":3}]}"#);
        assert_eq!(c[1]["path"], b[1]["path"]);
        assert!(!screen.activate(old));
        assert!(screen.activate(c[1]["readerKey"].as_str().unwrap()));
        assert!(screen.frame());
        assert_eq!(lines.borrow().len(), 2);
    }

    #[test]
    fn talkback_reads_a_padded_bound_label_once() {
        let mut window = ANativeWindow::default();
        let ir = br#"{"version":7,"root":[
            {"kind":"stack","axis":"column","style":{"htmlFor":"qty"},"children":[
                {"kind":"text","bind":"caption"}]},
            {"kind":"input","bind":"count","style":{"id":"qty"}}
        ]}"#;
        let mut screen = crate::capi::attach(&raw mut window, 1., ir, Some(&crate::tests::fonts()), |event| panic!("{event}")).unwrap();
        screen.set_data(br#"{"caption":" Qty "}"#).unwrap();
        assert!(screen.frame());
        let list: Vec<serde_json::Value> = serde_json::from_str(&screen.controls()).unwrap();
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(list[0]["role"], "input");
        assert_eq!(list[0]["name"], "Qty");
    }

    #[test]
    fn talkback_reads_a_separated_bound_label_and_a_button_label_once() {
        let mut window = ANativeWindow::default();
        let ir = br#"{"version":7,"root":[
            {"kind":"stack","axis":"column","style":{"htmlFor":"qty"},"children":[
                {"kind":"text","bind":"caption"}]},
            {"kind":"image","alt":"Fox","style":{"width":20,"height":20}},
            {"kind":"input","bind":"count","style":{"id":"qty"}},
            {"kind":"stack","axis":"column","style":{"htmlFor":"save"},"children":[
                {"kind":"text","content":"Save"}]},
            {"kind":"button","label":"Keep","onClick":"keep","style":{"id":"save"}}
        ]}"#;
        let mut screen = crate::capi::attach(&raw mut window, 1., ir, Some(&crate::tests::fonts()), |event| panic!("{event}")).unwrap();
        screen.set_data(br#"{"caption":" Qty "}"#).unwrap();
        assert!(screen.frame());
        let list: Vec<serde_json::Value> = serde_json::from_str(&screen.controls()).unwrap();
        assert_eq!(
            list.iter()
                .map(|c| (c["role"].as_str().unwrap(), c["name"].as_str().unwrap()))
                .collect::<Vec<_>>(),
            [("image", "Fox"), ("input", "Qty"), ("button", "Keep")]
        );
    }

    #[test]
    fn talkback_reads_one_linked_name_and_refuses_disabled_descendants() {
        let mut window = ANativeWindow::default();
        let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column","disabled":true,"children":[
            {"kind":"text","content":"Count","style":{"id":"title","htmlFor":"qty"}},
            {"kind":"image","alt":"Fox","style":{"id":"fox","width":20,"height":20}},
            {"kind":"input","bind":"q","role":"spinbutton","invalid":true,"style":{"id":"qty","required":true}},
            {"kind":"button","onClick":"inner","label":"Submit","style":{"id":"go"}}
        ]}]}"#;
        let mut screen = crate::capi::attach(&raw mut window, 1., ir, Some(&crate::tests::fonts()), |event| panic!("{event}")).unwrap();
        assert!(screen.frame());
        let list: Vec<serde_json::Value> = serde_json::from_str(&screen.controls()).unwrap();
        for control in &list {
            assert_eq!(control["disabled"], true);
            assert!(!screen.activate(control["path"].as_str().unwrap()));
        }
        assert_eq!(list.iter().map(|c| c["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Fox", "Count", "Submit"]);
        assert_eq!(list[0]["role"], "image");
        assert_eq!(list[1]["semanticRole"], "spinbutton");
        assert_eq!(list[1]["invalid"], true);
        assert_eq!(list[1]["required"], true);
    }

    /// A screen reader reads the controls of the last drawing, and presses a
    /// button or an input by its path.
    #[test]
    fn the_screen_reader_reads_the_controls_and_presses_a_button_or_an_input() {
        let lines = Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = Rc::clone(&lines);
        let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
        let host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let screen = inuit::ScreenFrames::new(
            host,
            include_str!("../../../examples/phone/shared/PairingScreen.inui"),
            include_bytes!("../../../examples/phone/shared/pairing.json"),
        )
        .unwrap()
        .on_event(move |line| sink.borrow_mut().push(line.to_owned()));
        let handle = screen.handle();
        let mut kept = Kept::new(2.0, Box::new(screen), handle, Rc::new(Cell::new(false))).unwrap();
        // Nothing was drawn yet, so there is nothing to read or to press.
        assert_eq!(kept.controls(), "[]");
        assert!(!kept.activate("screen/#0/#0/#7"));

        kept.frames.frame(390., 760., 2., &[], &mut |_| {}).unwrap();
        let list = serde_json::from_str::<serde_json::Value>(&kept.controls()).unwrap();
        let list = list.as_array().unwrap();
        let read = |path: &str, field: &str| {
            let control = list.iter().find(|control| control["path"] == path).unwrap_or_else(|| panic!("no control at {path}"));
            control[field].clone()
        };
        let paths = |role: &str| {
            list.iter()
                .filter(|control| control["role"] == role)
                .map(|control| control["path"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        // Every button, input and text outside a control is listed. A text inside one is not, and a text that is the label of the input after it is not either.
        assert_eq!(paths("input"), ["screen/#0/#0/#4", "screen/#0/#0/#6"]);
        assert_eq!(paths("button"), ["screen/#0/#0/#7", "screen/#0/#0/#8"]);
        assert_eq!(paths("text"), ["screen/#0/#0/#0", "screen/#0/#0/#1", "screen/#0/#0/#2"]);
        // The name of a button joins the text inside it, and an input is named by its label.
        assert_eq!(read("screen/#0/#0/#7", "name"), "Pair Add to the menu");
        assert_eq!(read("screen/#0/#0/#4", "name"), "Tea");
        assert_eq!(read("screen/#0/#0/#6", "name"), "Dessert");
        assert_eq!(read("screen/#0/#0/#4", "focused"), true);
        assert_eq!(read("screen/#0/#0/#4", "value"), "");
        assert_eq!(read("screen/#0/#0/#4", "rect").as_array().unwrap().len(), 4);
        assert_eq!(read("screen/#0/#0/#6", "disabled"), false);

        // A text, a control that is gone and a control that is disabled are not pressed.
        assert!(!kept.activate("screen/#0/#0/#0"));
        assert!(!kept.activate("screen/#0/#0/missing"));
        assert!(kept.activate("screen/#0/#0/#7"));
        kept.frames.frame(390., 760., 2., &[], &mut |_| {}).unwrap();
        assert_eq!(lines.take(), [r##"{"event":"pair","key":"#7","path":"screen/#0/#0/#7","type":"event"}"##]);

        kept.set_data(br#"{"status":"Draft menu for Saturday","tea":"","dessert":"","pairing":true,"buttonTitle":"Pair"}"#).unwrap();
        kept.frames.frame(390., 760., 2., &[], &mut |_| {}).unwrap();
        let list = serde_json::from_str::<serde_json::Value>(&kept.controls()).unwrap();
        assert_eq!(list[5]["path"], "screen/#0/#0/#7");
        assert_eq!(list[5]["disabled"], true);
        assert!(!kept.activate("screen/#0/#0/#7"));
        assert!(lines.borrow().is_empty());
    }
}
