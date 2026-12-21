use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::capi::{attach, end_of, frame_of, inuit_android_tap};
use crate::interface::{Font, Fonts};

#[repr(C)]
#[derive(Default)]
pub(crate) struct ANativeWindow {
    claimed: Cell<bool>,
    frames: Cell<usize>,
}

pub(crate) enum Outcome {
    Submitted,
    Busy,
}

pub(crate) struct Presenter(*mut ANativeWindow);

impl Presenter {
    pub(crate) fn new(window: *mut ANativeWindow) -> Result<Self, String> {
        // SAFETY: the test keeps the window alive until both screens have ended.
        if unsafe { &*window }.claimed.replace(true) {
            return Err("the window still has a presenter".into());
        }
        Ok(Self(window))
    }

    pub(crate) fn retire(self) {
        // Model the worker not running yet. The window stays claimed for the test.
        std::mem::forget(self);
    }

    pub(crate) fn size(&self) -> Result<(u32, u32), String> {
        Ok((300, 100))
    }

    pub(crate) fn busy(&self) -> bool {
        false
    }

    pub(crate) fn stale(&self) -> bool {
        false
    }

    pub(crate) fn settle(&mut self) -> Result<bool, String> {
        Ok(true)
    }

    pub(crate) fn present(&mut self, _: &impl Sized, _: u32, _: u32) -> Result<Outcome, String> {
        if self.busy() {
            return Ok(Outcome::Busy);
        }
        // SAFETY: the window outlives the screen.
        let window = unsafe { &*self.0 };
        window.frames.set(window.frames.get() + 1);
        Ok(Outcome::Submitted)
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        // SAFETY: the window outlives the screen.
        unsafe { &*self.0 }.claimed.set(false);
    }
}

#[test]
fn replacing_a_screen_on_the_same_window_draws_and_handles_taps() {
    let sans = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let absent = || Font {
        file: std::ptr::null(),
        length: 0,
        face: 0,
    };
    let fonts = Fonts {
        sans: Font {
            file: sans.as_ptr(),
            length: sans.len(),
            face: 0,
        },
        bold: absent(),
        mono: absent(),
    };
    let mut window = ANativeWindow::default();
    let surface = &raw mut window;
    let first = attach(surface, 1.0, b"div\n  \"First\"", Some(&fonts), |_| {}).unwrap();
    let first = Box::into_raw(Box::new(first));
    assert_eq!(frame_of(first), 1);
    assert_eq!(window.frames.get(), 1);
    end_of(first);

    let source = br#"div
  button #next @click="open" w-full h-10
    "Next"
"#;
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let second = attach(surface, 1.0, source, Some(&fonts), move |line| {
        log.borrow_mut()
            .push(serde_json::from_str::<serde_json::Value>(line).unwrap());
    })
    .unwrap();
    let second = Box::into_raw(Box::new(second));
    assert_eq!(frame_of(second), 1);
    // SAFETY: the second screen is live and not drawing.
    unsafe { inuit_android_tap(second, 16.0, 16.0) };
    assert_eq!(frame_of(second), 1);
    end_of(second);
    assert_eq!(window.frames.get(), 3);
    assert_eq!(events.borrow().len(), 1);
    assert_eq!(events.borrow()[0]["event"], "open");

    // Control: handing the presenter to a delayed worker still blocks reuse.
    Presenter::new(surface).unwrap().retire();
    assert!(Presenter::new(surface).is_err());
}
