//! A window hands a click to the screen as a tap, draws again when its size
//! changes, and draws nothing when nothing changed.
//!
//! This test has a main of its own, so that it runs on the main thread, where
//! AppKit makes windows.

use std::cell::RefCell;
use std::rc::Rc;

use inuit_gpu::Source;
use objc2::rc::Retained;
use inuit_scene::DrawRecord;
use inuit_window::{Frames, Options, Window};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_foundation::NSPoint;

/// The size and the tap each frame was asked with: width, height and scale
/// in the units the window passes, and the tap in device pixels.
type Asked = (f32, f32, f32, Option<(f32, f32)>);

/// A screen that is one rectangle over all of it. It notes every frame it is
/// asked for.
struct OneRect(Rc<RefCell<Vec<Asked>>>);

impl Frames for OneRect {
    fn frame(&mut self, width: f32, height: f32, scale: f32, tap: Option<(f32, f32)>, draw: &mut dyn FnMut(Source<'_>)) -> Result<(), String> {
        self.0.borrow_mut().push((width, height, scale, tap));
        let rect = [0.0, 0.0, width * scale, height * scale];
        draw(Source { records: &[DrawRecord::fill(rect, rect, 0x3366ccff)], masks: &[], pictures: &[], marks: &[] });
        Ok(())
    }
}

/// Ends the test when the screen was not asked for the frames expected.
fn check(what: &str, asked: &[Asked], shown: &[Asked]) {
    if asked == shown {
        println!("ok: {what}");
    } else {
        eprintln!("failed: {what}\n  asked for: {asked:?}\n  expected: {shown:?}");
        std::process::exit(1);
    }
}

/// A mouse click at a point of the window.
fn click(x: f64, y: f64) -> Retained<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::LeftMouseDown,
        NSPoint { x, y },
        NSEventModifierFlags(0),
        0.0,
        0,
        None,
        0,
        1,
        0.0,
    )
    .expect("AppKit makes a mouse event")
}

fn main() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let window = Window::open(Options { size: (200.0, 100.0), title: "Inuit window test".into() }, Box::new(OneRect(Rc::clone(&asked))));
    let window = match window {
        Ok(window) => window,
        Err(message) => {
            eprintln!("inuit: {message}");
            std::process::exit(1);
        }
    };
    let scale = window.scale();
    let mut shown = Vec::new();

    // The first draw lays the screen out at the size of the window.
    shown.push((200.0, 100.0, scale, None));
    assert!(window.draw(), "the first draw draws");
    check("the first draw is asked for at the size of the window", &asked.borrow(), &shown);

    // Nothing changed, so nothing is drawn.
    assert!(!window.draw(), "nothing changed, so nothing is drawn");
    check("nothing changed, so the screen is not asked for again", &asked.borrow(), &shown);

    // A click at (20, 40) in the window is 40 points below the top of the
    // content, and reaches the screen in device pixels.
    window.handle(&click(20.0, 40.0));
    shown.push((200.0, 100.0, scale, Some((20.0 * scale, 60.0 * scale))));
    assert!(window.draw(), "a click draws");
    check("a click reaches the screen as a tap at the same place", &asked.borrow(), &shown);

    // A resize lays the screen out again at the new size.
    window.resize((300.0, 50.0));
    shown.push((300.0, 50.0, scale, None));
    assert!(window.draw(), "a resize draws");
    check("a resize asks for the screen at the new size", &asked.borrow(), &shown);
}
