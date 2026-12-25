//! An Inuit panel in an AppKit host window. A standalone main keeps AppKit on
//! the main thread and lets the test drive each draw without running the timer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use inuit_gpu::Source;
use inuit_scene::DrawRecord;
use inuit_window::{Chord, Control, Frames, Input, Key, Semantics, attach};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::{DefinedClass, define_class, msg_send};
use objc2_app_kit::{NSAccessibility, NSAccessibilityElement, NSTextInputClient};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSCursor, NSEvent, NSEventModifierFlags, NSEventType, NSPanel, NSView,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSNumber, NSPoint, NSRange, NSRect, NSSize, NSString};

mod motion;

type Asked = (f32, f32, f32, Vec<Input>);

struct Panel(Rc<RefCell<Vec<Asked>>>, Vec<Control>, Rc<RefCell<Vec<usize>>>);

impl Frames for Panel {
    fn frame_with_repeats(&mut self, width: f32, height: f32, scale: f32, input: &[Input], repeats: &[usize], draw: &mut dyn FnMut(Source<'_>)) -> Result<(), String> {
        *self.2.borrow_mut() = repeats.to_vec();
        self.frame(width, height, scale, input, draw)
    }

    fn accessibility(&self) -> &[Control] {
        &self.1
    }

    fn pointing_hand(&self) -> bool {
        let frames = self.0.borrow();
        matches!(frames.last().and_then(|frame| frame.3.last()), Some(Input::Hover(Some(_))))
    }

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

fn form_controls() -> Vec<Control> {
    use inuit_core::tree::Role;

    let control = |path: &str, role, name: &str, y, semantics| Control {
        path: path.into(), role, name: name.into(), rect: [0.0, y, 100.0, 20.0],
        focused: false, disabled: false, pressed: false, value: None, semantics, activate: Rc::new(|| {}),
    };
    vec![
        control("logo", Role::Image, "Arctic fox", 0.0, Semantics::default()),
        control("label", Role::Text, "Volume", 20.0, Semantics { label_for: "volume".into(), ..Default::default() }),
        control("volume", Role::Group, "Volume", 40.0, Semantics {
            role: "slider".into(), labelled_by: "label".into(), required: true, invalid: true,
            min: "-1".into(), max: "5".into(), value: "2.25".into(), step: "0.5".into(), ..Default::default()
        }),
        Control {
            value: Some("•••".into()),
            ..control("pin", Role::Input, "PIN", 60.0, Semantics {
                input_type: "password".into(), value: "123".into(), ..Default::default()
            })
        },
        control("docs", Role::Button, "Help", 80.0, Semantics { role: "link".into(), ..Default::default() }),
    ]
}

fn check_form(view: &NSView) {
    let children = view.accessibilityChildren().unwrap();
    assert_eq!(children.count(), 5);
    let child = |i| children.objectAtIndex(i).downcast::<NSAccessibilityElement>().unwrap();
    let [image, label, slider, pin, link] = [0, 1, 2, 3, 4].map(child);
    assert_eq!(image.accessibilityRole().unwrap().to_string(), "AXImage");
    assert_eq!(image.accessibilityLabel().unwrap().to_string(), "Arctic fox");
    assert!(!image.accessibilityPerformPress());
    assert_eq!(slider.accessibilityRole().unwrap().to_string(), "AXSlider");
    assert_eq!(slider.accessibilityLabel().unwrap().to_string(), "Volume");
    assert!(slider.isAccessibilityRequired());
    let help = slider.accessibilityHelp().unwrap().to_string();
    assert!(help.contains("Invalid") && help.contains("Step 0.5"), "{help}");
    assert_eq!(slider.accessibilityMinValue().unwrap().downcast::<NSNumber>().unwrap().as_f64(), -1.0);
    assert_eq!(slider.accessibilityMaxValue().unwrap().downcast::<NSNumber>().unwrap().as_f64(), 5.0);
    assert_eq!(slider.accessibilityValue().unwrap().downcast::<NSNumber>().unwrap().as_f64(), 2.25);
    let title = slider.accessibilityTitleUIElement().unwrap().downcast::<NSAccessibilityElement>().unwrap();
    assert!(std::ptr::eq(&*title, &*label));
    let targets = label.accessibilityServesAsTitleForUIElements().unwrap();
    assert_eq!(targets.count(), 1);
    let target = targets.objectAtIndex(0).downcast::<NSAccessibilityElement>().unwrap();
    assert!(std::ptr::eq(&*target, &*slider));
    assert_eq!(pin.accessibilityRole().unwrap().to_string(), "AXTextField");
    assert_eq!(pin.accessibilitySubrole().unwrap().to_string(), "AXSecureTextField");
    assert_eq!(pin.accessibilityValue().unwrap().downcast::<NSString>().unwrap().to_string(), "•••");
    assert_eq!(link.accessibilityRole().unwrap().to_string(), "AXLink");
}

/// A screen of one rectangle, which can be told to refuse to make a frame.
struct Refusing {
    asked: Rc<RefCell<Vec<Asked>>>,
    refuse: Rc<Cell<bool>>,
}

impl Frames for Refusing {
    fn frame(&mut self, width: f32, height: f32, scale: f32, input: &[Input], draw: &mut dyn FnMut(Source<'_>)) -> Result<(), String> {
        self.asked.borrow_mut().push((width, height, scale, input.to_vec()));
        if self.refuse.replace(false) {
            return Err("the screen refused to make a frame".into());
        }
        let rect = [0.0, 0.0, width * scale, height * scale];
        draw(Source { records: &[DrawRecord::fill(rect, rect, 0x3366ccff)], masks: &[], pictures: &[], marks: &[] });
        Ok(())
    }
}

fn mouse(window: &NSWindow, kind: NSEventType, x: f64, y: f64) -> Retained<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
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
    key_down(window, code, characters, false)
}

fn key_down(window: &NSWindow, code: u16, characters: &str, repeat: bool) -> Retained<NSEvent> {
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
        repeat,
        code,
    )
    .expect("AppKit makes a key event")
}

/// A key event with the modifiers named.
fn pressed(kind: NSEventType, flags: NSEventModifierFlags, window: &NSWindow, code: u16, characters: &str) -> Retained<NSEvent> {
    let characters = NSString::from_str(characters);
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint { x: 0.0, y: 0.0 },
        flags,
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

// A view of the program that holds the panel. It counts the key releases it
// is given.
define_class!(
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<RefCell<usize>>]
    struct HostView;

    impl HostView {
        #[unsafe(method(keyUp:))]
        fn key_up(&self, _event: &NSEvent) {
            *self.ivars().borrow_mut() += 1;
        }
    }
);

pub(super) fn run() {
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
    let repeats = Rc::new(RefCell::new(Vec::new()));
    let attached = attach(&parent, frame, Box::new(Panel(Rc::clone(&asked), form_controls(), repeats.clone()))).unwrap();
    assert_eq!(parent.subviews().count(), 1);
    let view = parent.subviews().objectAtIndex(0);
    assert!(std::ptr::eq(&*window.firstResponder().unwrap(), &**view));
    assert_eq!(view.frame(), frame);
    assert!(asked.borrow().is_empty());
    assert!(attached.draw(), "the first tick draws the panel");
    check_form(&view);
    assert!(!attached.draw(), "an idle tick draws nothing");
    assert_eq!(&*asked.borrow(), &[(200.0, 100.0, scale, vec![])]);

    let resized = NSRect::new(NSPoint::new(50.0, 40.0), NSSize::new(240.0, 120.0));
    attached.set_frame(resized);
    assert_eq!(view.frame(), resized);
    assert!(attached.draw(), "resizing redraws the panel");
    check_form(&view);
    assert!(!attached.draw());

    // The panel's top left is now (50, 160) in window points. Interleave a
    // direct click and a relayed drag with keys to check event order.
    assert!(window.makeFirstResponder(None));
    view.mouseDown(&mouse(&window, NSEventType::LeftMouseDown, 65.0, 135.0));
    let responder = window.firstResponder().expect("a click gives focus");
    assert!(std::ptr::eq(&*responder, &**view));
    view.mouseUp(&mouse(&window, NSEventType::LeftMouseUp, 65.0, 135.0));
    responder.keyDown(&key_down(&window, 0, "a", true));
    responder.keyDown(&key(&window, 36, "\r"));
    attached.handle(&mouse(&window, NSEventType::LeftMouseDown, 90.0, 70.0));
    attached.handle(&mouse(&window, NSEventType::LeftMouseDragged, 80., 130.));
    attached.handle(&mouse(&window, NSEventType::LeftMouseUp, 80., 130.));
    responder.keyDown(&key(&window, 53, "\x1b"));
    responder.keyDown(&key_down(&window, 48, "\t", true));
    assert_eq!(view.trackingAreas().count(), 1);
    view.mouseMoved(&mouse(&window, NSEventType::MouseMoved, 70., 140.));
    view.mouseExited(&mouse(&window, NSEventType::MouseMoved, 40., 40.));
    assert!(attached.draw(), "input draws one frame");
    assert_eq!(*repeats.borrow(), [2, 8]);
    assert!(!attached.draw(), "consumed input does not draw again");
    let input = vec![
        Input::PressDown(15.0 * scale, 25.0 * scale),
        Input::PressUp(15.0 * scale, 25.0 * scale),
        Input::Text("a".into()),
        Input::Key(Key::Enter),
        Input::PressDown(40.0 * scale, 90.0 * scale),
        Input::Drag(30. * scale, 30. * scale),
        Input::PressUp(30. * scale, 30. * scale),
        Input::Key(Key::Escape),
        Input::Key(Key::Tab),
        Input::Hover(Some((20. * scale, 20. * scale))),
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

    // A key that gives no text is read from its place on the keyboard. The
    // characters of an arrow key can come back from the system's text input
    // as a control character, as they do in a panel of another program: the
    // key is still a key event and never text.
    responder.keyDown(&key(&window, 125, "\u{1f}"));
    // Command with another key is reported to the program as a key event.
    assert!(attached.key_equivalent(&pressed(NSEventType::KeyDown, NSEventModifierFlags::Command, &window, 40, "k")), "Inuit takes a key held with Command");
    assert!(!attached.key_equivalent(&key(&window, 40, "k")), "and no other key");
    // What the system's text input hands over as a control character is not
    // text.
    let text_input = view.downcast_ref::<inuit_window::InputView>().expect("the view is Inuit's");
    unsafe { text_input.insertText_replacementRange(&NSString::from_str("\u{1e}"), NSRange::new(0, 0)) };
    assert!(attached.draw());
    assert!(!attached.draw(), "a control character drew nothing");
    assert!(repeats.borrow().is_empty());
    let last = asked.borrow().last().cloned().expect("a frame was asked for");
    assert_eq!(last.3, vec![Input::Key(Key::Down), Input::Key(Key::Command(Chord::named("cmd+k")))]);

    view.mouseMoved(&mouse(&window, NSEventType::MouseMoved, 70., 70.));
    assert!(attached.draw());
    assert_eq!(NSCursor::currentCursor(), NSCursor::pointingHandCursor());
    view.mouseExited(&mouse(&window, NSEventType::MouseMoved, 40., 40.));
    assert_eq!(NSCursor::currentCursor(), NSCursor::arrowCursor());
    assert!(attached.draw());
    assert_eq!(NSCursor::currentCursor(), NSCursor::arrowCursor());

    attached.detach();
    assert_eq!(parent.subviews().count(), 0);
    assert!(view.window().is_none());

    // The release of a key is taken by Inuit's view and reaches no view above
    // it, so the program that holds the panel does not act on it.
    let releases = Rc::new(RefCell::new(0usize));
    let host: Retained<HostView> = unsafe {
        // SAFETY: the class is made for the main thread, and the frame is finite.
        msg_send![super(HostView::alloc(main).set_ivars(Rc::clone(&releases))), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 100.0))]
    };
    parent.addSubview(&host);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let second = attach(&host, host.frame(), Box::new(Panel(Rc::clone(&asked), vec![], repeats))).unwrap();
    let view = host.subviews().objectAtIndex(0);
    view.keyUp(&pressed(NSEventType::KeyUp, NSEventModifierFlags(0), &window, 0, "a"));
    assert_eq!(*releases.borrow(), 0, "the release reaches no view above Inuit's");
    second.detach();

    // A frame that fails is not drawn, in an attached panel as elsewhere. A
    // frame the screen refuses is not asked for again. A frame that was made
    // and not presented is tried again on the next tick, and the input it
    // carried is not given to the screen a second time.
    let asked = Rc::new(RefCell::new(Vec::new()));
    let refuse = Rc::new(Cell::new(false));
    let third = attach(&parent, frame, Box::new(Refusing { asked: Rc::clone(&asked), refuse: Rc::clone(&refuse) })).unwrap();
    assert!(third.draw(), "the first frame is drawn");
    assert!(!third.draw(), "nothing changed");
    let frames = asked.borrow().len();

    refuse.set(true);
    third.handle(&key(&window, 0, "a"));
    assert!(!third.draw(), "a frame the screen refused is not drawn");
    let refused = asked.borrow().clone();
    assert_eq!(refused.len(), frames + 1, "the screen was asked for the frame once");
    assert_eq!(refused.last().unwrap().3, vec![Input::Text("a".into())]);
    assert!(!third.draw(), "a frame the screen refused is not asked for again");
    assert_eq!(asked.borrow().len(), frames + 1);

    third.fail_next_presentation("Metal made no command buffer");
    third.handle(&key(&window, 0, "b"));
    assert!(!third.draw(), "a frame that was not presented is not drawn");
    let unpresented = asked.borrow().last().unwrap().clone();
    assert_eq!(unpresented.3, vec![Input::Text("b".into())]);
    assert!(third.draw(), "the frame is presented on the next tick");
    let again = asked.borrow().last().unwrap().clone();
    assert!(again.3.is_empty(), "the key is not given to the screen again: {again:?}");
    assert!(!third.draw(), "nothing is left to draw");
    third.detach();
    motion::run(&window, &parent, frame);
}
