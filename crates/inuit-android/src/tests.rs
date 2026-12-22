use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::capi::{attach, end_of, frame_of, inuit_android_set_frame, inuit_android_tap};
use crate::interface::{Font, Fonts};

#[repr(C)]
#[derive(Default)]
pub(crate) struct ANativeWindow {
    claimed: Cell<bool>,
    frames: Cell<usize>,
    presented_size: Cell<(u32, u32)>,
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
        Ok((100, 300))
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

    pub(crate) fn present(
        &mut self,
        _: &impl Sized,
        width: u32,
        height: u32,
    ) -> Result<Outcome, String> {
        if self.busy() {
            return Ok(Outcome::Busy);
        }
        // SAFETY: the window outlives the screen.
        let window = unsafe { &*self.0 };
        window.frames.set(window.frames.get() + 1);
        window.presented_size.set((width, height));
        Ok(Outcome::Submitted)
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        // SAFETY: the window outlives the screen.
        unsafe { &*self.0 }.claimed.set(false);
    }
}

pub(super) fn fonts() -> Fonts {
    let sans = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let absent = || Font {
        file: std::ptr::null(),
        length: 0,
        face: 0,
    };
    Fonts {
        sans: Font {
            file: sans.as_ptr(),
            length: sans.len(),
            face: 0,
        },
        bold: absent(),
        mono: absent(),
    }
}

#[test]
fn a_correction_replaces_utf16_units_even_with_another_selection() {
    let mut window = ANativeWindow::default();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut screen = attach(&raw mut window, 1.0, b"div\n  input #search bind=query w-full h-10\n", Some(&fonts()), move |line| {
        let event: serde_json::Value = serde_json::from_str(line).unwrap();
        if let Some(change) = event["change"].as_str() {
            log.borrow_mut().push(change.to_owned());
        }
    }).unwrap();
    screen.set_data(r#"{"query":"a😀bc"}"#.as_bytes()).unwrap();
    assert!(screen.frame());
    screen.tap(10.0, 10.0);
    screen.key(crate::interface::KEY_SELECT_ALL);
    assert!(screen.frame());
    assert_eq!(screen.selection(), Some(([5, 0], None)));

    screen.replace(4, 3, 1, "你".as_bytes());
    assert!(screen.frame());
    assert_eq!(*changes.borrow(), ["a😀你c"]);
    assert_eq!(screen.selection(), Some(([4, 4], None)));
    assert!(screen.caret().is_some());

    screen.composing_region(1, 3);
    screen.composing(b"xy", 2);
    assert!(screen.frame());
    assert_eq!(screen.selection(), Some(([3, 3], Some((1, 3)))));
    screen.text(b"X");
    assert!(screen.frame());
    assert_eq!(changes.borrow().last().unwrap(), "aX你c");
    assert_eq!(screen.selection(), Some(([2, 2], None)));
}

#[test]
fn landscape_layout_and_taps_use_the_view_size_until_parked() {
    let mut window = ANativeWindow::default();
    let surface = &raw mut window;
    let source = br#"div w-full
  button #next @click="open" w-full h-10
    "Next"
"#;
    let taps = Rc::new(Cell::new(0));
    let count = taps.clone();
    let mut screen = attach(surface, 2.0, source, Some(&fonts()), move |line| {
        let event: serde_json::Value = serde_json::from_str(line).unwrap();
        if event["event"] == "open" {
            count.set(count.get() + 1);
        }
    })
    .unwrap();
    assert!(screen.frame());
    assert_eq!(window.presented_size.get(), (100, 300));

    // SAFETY: the screen is live and not drawing. At scale two, x is pixel 240.
    unsafe { inuit_android_set_frame(&mut screen, 300, 100) };
    assert!(screen.frame());
    assert_eq!(window.presented_size.get(), (300, 100));
    unsafe { inuit_android_tap(&mut screen, 120.0, 16.0) };
    assert!(screen.frame());
    assert_eq!(taps.get(), 1);

    let kept = screen.park();
    // The worker has not run yet. Destroying the surface must not wait for it.
    assert!(window.claimed.get());
    let mut window = ANativeWindow::default();
    let mut screen = kept.attach(&raw mut window).unwrap();
    assert!(screen.frame());
    assert_eq!(window.presented_size.get(), (100, 300));
    screen.tap(120.0, 16.0);
    assert!(screen.frame());
    assert_eq!(taps.get(), 1);
}

#[test]
fn replacing_a_screen_on_the_same_window_draws_and_handles_taps() {
    let fonts = fonts();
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

#[test]
fn a_region_of_composition_outside_the_field_commits_at_the_caret() {
    let mut window = ANativeWindow::default();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut screen = attach(&raw mut window, 1.0, b"div\n  input #search bind=query w-full h-10\n", Some(&fonts()), move |line| {
        let event: serde_json::Value = serde_json::from_str(line).unwrap();
        if let Some(change) = event["change"].as_str() {
            log.borrow_mut().push(change.to_owned());
        }
    })
    .unwrap();
    screen.set_data(br#"{"query":"abcd"}"#.as_slice()).unwrap();
    assert!(screen.frame());
    screen.tap(10.0, 10.0);
    // The caret stands at the end of the text the data gave, so it moves back two places.
    screen.key(crate::interface::KEY_LEFT);
    screen.key(crate::interface::KEY_LEFT);
    assert!(screen.frame());
    assert_eq!(screen.selection(), Some(([2, 2], None)));

    // A region that ends before the text begins, and one that begins after it ends, name nothing: the text goes in at the caret.
    screen.confirm_region(-1, 0, 1, b"X");
    assert!(screen.frame());
    screen.confirm_region(9, 12, 1, b"Y");
    assert!(screen.frame());
    assert_eq!(*changes.borrow(), ["abXcd", "abXYcd"]);
    assert_eq!(screen.selection(), Some(([4, 4], None)));

    // A composition that starts in such a region moves the selection nowhere.
    screen.composing_region(-1, 0);
    assert!(screen.frame());
    assert_eq!(screen.selection(), Some(([4, 4], None)));

    // The keyboard puts the caret where it asks: at the start of the new text, and after its end. The frame that replaces puts the caret after the new text, so the place it asked for is given to the frame after it.
    screen.replace(1, 4, 0, b"WQ");
    assert!(screen.frame());
    assert_eq!(changes.borrow().last().unwrap(), "aWQcd");
    assert!(screen.pending());
    assert!(screen.frame());
    assert_eq!(screen.selection(), Some(([1, 1], None)));

    // A range the keyboard gives the other way round is read from its lower end.
    screen.replace(3, 1, 0, b"X");
    assert!(screen.frame());
    assert!(screen.pending());
    assert!(screen.frame());
    assert_eq!(changes.borrow().last().unwrap(), "aXcd");
    assert_eq!(screen.selection(), Some(([1, 1], None)));

    screen.replace(0, 0, 3, b"V");
    assert!(screen.frame());
    assert!(screen.frame());
    assert_eq!(changes.borrow().last().unwrap(), "VaXcd");
    assert_eq!(screen.selection(), Some(([3, 3], None)));

    // Text committed in the same frame as a replacement waits for the caret the keyboard asked for, and goes in there.
    screen.replace(1, 3, 0, b"Q");
    screen.text(b"Z");
    assert!(screen.frame());
    assert!(screen.pending());
    assert!(screen.frame());
    assert!(screen.pending());
    assert!(screen.frame());
    assert_eq!(changes.borrow().last().unwrap(), "VZQcd");
    assert_eq!(screen.selection(), Some(([2, 2], None)));

    // A range that lies past the end of the text puts its text at the end, and the caret after it when nothing else is asked.
    screen.replace(9, 12, 1, b"!");
    assert!(screen.frame());
    assert_eq!(changes.borrow().last().unwrap(), "VZQcd!");
    assert_eq!(screen.selection(), Some(([6, 6], None)));
    assert!(!screen.pending());
}

#[test]
fn commits_keep_their_order_while_the_caret_of_a_replacement_waits() {
    let mut window = ANativeWindow::default();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut screen = attach(&raw mut window, 1.0, b"div\n  input #search bind=query w-full h-10\n", Some(&fonts()), move |line| {
        let event: serde_json::Value = serde_json::from_str(line).unwrap();
        if let Some(change) = event["change"].as_str() {
            log.borrow_mut().push(change.to_owned());
        }
    })
    .unwrap();
    screen.set_data(br#"{"query":"abcd"}"#.as_slice()).unwrap();
    assert!(screen.frame());
    screen.tap(10.0, 10.0);
    assert!(screen.frame());

    // The first text waits for the caret of the replacement, and the second waits for the first.
    screen.replace(1, 3, 0, b"X");
    screen.text(b"Y");
    assert!(screen.frame());
    screen.text(b"Z");
    assert!(screen.frame());
    assert!(screen.frame());
    assert_eq!(changes.borrow().last().unwrap(), "aYZXd");
    assert_eq!(screen.selection(), Some(([3, 3], None)));
    assert!(!screen.pending());
}
