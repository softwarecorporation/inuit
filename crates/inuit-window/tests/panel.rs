//! An Inuit panel in an AppKit host window. A standalone main keeps AppKit on
//! the main thread and lets the test drive each draw without running the timer.

use std::cell::RefCell;
use std::rc::Rc;

use inuit_gpu::Source;
use inuit_scene::DrawRecord;
use inuit_window::{Frames, Input, Key, attach};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSEvent, NSEventModifierFlags, NSEventType, NSPanel,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

type Asked = (f32, f32, f32, Vec<Input>);

struct Panel(Rc<RefCell<Vec<Asked>>>);

impl Frames for Panel {
    fn frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(Source<'_>),
    ) -> Result<(), String> {
        self.0
            .borrow_mut()
            .push((width, height, scale, input.to_vec()));
        let rect = [0.0, 0.0, width * scale, height * scale];
        draw(Source {
            records: &[DrawRecord::fill(rect, rect, 0x3366ccff)],
            masks: &[],
            pictures: &[],
            marks: &[],
        });
        Ok(())
    }
}

fn click(window: &NSWindow, x: f64, y: f64) -> Retained<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::LeftMouseDown,
        NSPoint { x, y },
        NSEventModifierFlags(0),
        0.0,
        window.windowNumber(),
        None,
        0,
        1,
        0.0,
    )
    .expect("AppKit makes a mouse event")
}

fn key(window: &NSWindow, code: u16, characters: &str) -> Retained<NSEvent> {
    let characters = NSString::from_str(characters);
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint { x: 0.0, y: 0.0 },
        NSEventModifierFlags(0),
        0.0,
        window.windowNumber(),
        None,
        &characters,
        &characters,
        false,
        code,
    )
    .expect("AppKit makes a key event")
}

fn main() {
    let main = MainThreadMarker::new().expect("AppKit runs on the main thread");
    let _app = NSApplication::sharedApplication(main);
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 300.0)),
        NSWindowStyleMask::Titled,
        NSBackingStoreType::Buffered,
        false,
    );
    let parent = window.contentView().expect("the host has a content view");
    let scale = window.backingScaleFactor() as f32;
    assert!(scale > 0.0);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let frame = NSRect::new(NSPoint::new(30.0, 20.0), NSSize::new(200.0, 100.0));
    let attached = attach(&parent, frame, Box::new(Panel(Rc::clone(&asked)))).unwrap();
    assert_eq!(parent.subviews().count(), 1);
    let view = parent.subviews().objectAtIndex(0);
    assert!(std::ptr::eq(&*window.firstResponder().unwrap(), &**view));
    assert_eq!(view.frame(), frame);
    assert!(asked.borrow().is_empty());
    assert!(attached.draw(), "the first tick draws the panel");
    assert!(!attached.draw(), "an idle tick draws nothing");
    assert_eq!(&*asked.borrow(), &[(200.0, 100.0, scale, vec![])]);

    let resized = NSRect::new(NSPoint::new(50.0, 40.0), NSSize::new(240.0, 120.0));
    attached.set_frame(resized);
    assert_eq!(view.frame(), resized);
    assert!(attached.draw(), "resizing redraws the panel");
    assert!(!attached.draw());

    // The panel's top left is now (50, 160) in window points. Interleave two
    // clicks with keys before drawing so a lost or reordered tap is visible.
    assert!(window.makeFirstResponder(None));
    view.mouseDown(&click(&window, 65.0, 135.0));
    let responder = window.firstResponder().expect("a click gives focus");
    assert!(std::ptr::eq(&*responder, &**view));
    responder.keyDown(&key(&window, 0, "a"));
    responder.keyDown(&key(&window, 36, "\r"));
    view.mouseDown(&click(&window, 90.0, 70.0));
    responder.keyDown(&key(&window, 53, "\x1b"));
    responder.keyDown(&key(&window, 48, "\t"));
    assert_eq!(view.trackingAreas().count(), 1);
    view.mouseMoved(&click(&window, 70., 140.));
    view.mouseDragged(&click(&window, 80., 130.));
    view.mouseExited(&click(&window, 40., 40.));
    assert!(attached.draw(), "input draws one frame");
    assert!(!attached.draw(), "consumed input does not draw again");
    let input = vec![
        Input::Tap(15.0 * scale, 25.0 * scale),
        Input::Text("a".into()),
        Input::Key(Key::Enter),
        Input::Tap(40.0 * scale, 90.0 * scale),
        Input::Key(Key::Escape),
        Input::Key(Key::Tab),
        Input::Hover(Some((20. * scale, 20. * scale))),
        Input::Drag(30. * scale, 30. * scale),
        Input::Hover(None),
    ];
    assert_eq!(
        &*asked.borrow(),
        &[
            (200.0, 100.0, scale, vec![]),
            (240.0, 120.0, scale, vec![]),
            (240.0, 120.0, scale, input),
        ]
    );

    attached.detach();
    assert_eq!(parent.subviews().count(), 0);
    assert!(view.window().is_none());
}
