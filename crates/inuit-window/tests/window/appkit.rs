//! A window hands mouse presses and releases to the screen, a key to the view that is the
//! first responder and what a person types to the program as input, draws again
//! when its size changes, and draws nothing when nothing changed.
//!
//! This test has a main of its own, so that it runs on the main thread, where
//! AppKit makes windows.

use std::cell::RefCell;
use std::rc::Rc;

use inuit_gpu::Source;
use inuit_core::edit::Move;
use inuit_window::{Chord, Field, Input, Key};
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSTextInputClient};
use objc2_foundation::{NSPoint, NSRange, NSRect, NSSize, NSString};
use inuit_scene::DrawRecord;
use inuit_window::{Frames, Options, Window};

/// The size and the input each frame was asked with: width, height and scale in
/// the units the window passes, and the input in the order it came.
type Asked = (f32, f32, f32, Vec<Input>);

/// A screen that is one rectangle over all of it. It notes every frame it is
/// asked for, and where it says its caret is.
struct OneRect(Rc<RefCell<Vec<Asked>>>, Option<(f32, f32, f32, f32)>);

impl Frames for OneRect {
    fn frame(&mut self, width: f32, height: f32, scale: f32, input: &[Input], draw: &mut dyn FnMut(Source<'_>)) -> Result<(), String> {
        self.0.borrow_mut().push((width, height, scale, input.to_vec()));
        let rect = [0.0, 0.0, width * scale, height * scale];
        draw(Source { records: &[DrawRecord::fill(rect, rect, 0x3366ccff)], masks: &[], pictures: &[], marks: &[] });
        Ok(())
    }

    fn caret_rect(&self) -> Option<(f32, f32, f32, f32)> {
        self.1
    }
}

/// A screen that reports the state of its field to the view, as a screen with
/// an input does, and notes the input of every frame it is asked for.
struct WithField(Rc<RefCell<Vec<Asked>>>, Rc<RefCell<Field>>);

impl Frames for WithField {
    fn frame(&mut self, width: f32, height: f32, scale: f32, input: &[Input], draw: &mut dyn FnMut(Source<'_>)) -> Result<(), String> {
        self.0.borrow_mut().push((width, height, scale, input.to_vec()));
        let rect = [0.0, 0.0, width * scale, height * scale];
        draw(Source { records: &[DrawRecord::fill(rect, rect, 0x3366ccff)], masks: &[], pictures: &[], marks: &[] });
        Ok(())
    }

    fn field(&self) -> Option<Field> {
        Some(self.1.borrow().clone())
    }
}

/// Ends the test when the screen was not asked for the frames expected.
fn check(what: &str, asked: &[Asked], shown: &[(f32, f32, f32, Vec<Input>)]) {
    let same = asked.len() == shown.len() && asked.iter().zip(shown).all(|(asked, shown)| asked.0 == shown.0 && asked.1 == shown.1 && asked.2 == shown.2 && asked.3 == shown.3);
    if same {
        println!("ok: {what}");
    } else {
        eprintln!("failed: {what}\n  asked for: {asked:?}\n  expected: {shown:?}");
        std::process::exit(1);
    }
}

/// A mouse event at a point of the window.
fn mouse(kind: NSEventType, x: f64, y: f64) -> Retained<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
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

/// A key event as AppKit makes it for a key of the keyboard: the key code, the
/// characters it gives, and the modifier flags held with it.
fn key(code: u16, characters: &str, flags: NSEventModifierFlags) -> Retained<NSEvent> {
    key_down(code, characters, flags, false)
}

fn key_down(code: u16, characters: &str, flags: NSEventModifierFlags, repeat: bool) -> Retained<NSEvent> {
    let characters = NSString::from_str(characters);
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint { x: 0.0, y: 0.0 },
        flags,
        0.0,
        0,
        None,
        &characters,
        &characters,
        repeat,
        code,
    )
    .expect("AppKit makes a key event")
}

/// The characters of a function key, as AppKit gives them in an event.
fn function(key: u32) -> String {
    char::from_u32(key).unwrap().to_string()
}

#[cfg(feature = "macos-escape")]
fn check_escape() {
    // AppKit exits successfully even if the first Escape quits too early.
    // Check that the child reached the last event as well as its exit status.
    let arg = std::env::args().nth(1);
    let Some(case @ ("--fresh-escape" | "--release-control")) = arg.as_deref() else {
        for case in ["--fresh-escape", "--release-control"] {
            let result = std::process::Command::new(std::env::current_exe().unwrap()).arg(case).output().unwrap();
            let log = String::from_utf8_lossy(&result.stderr);
            assert!(result.status.success() && log.contains("ready to quit"), "{case}: {log}");
        }
        println!("ok: a held Escape stays routed until a new press");
        return;
    };
    struct ListenOnce(bool);
    impl Frames for ListenOnce {
        fn handles_escape(&self) -> bool { self.0 }

        fn frame(&mut self, _: f32, _: f32, _: f32, input: &[Input], draw: &mut dyn FnMut(Source<'_>)) -> Result<(), String> {
            assert_eq!(input, &[Input::Key(Key::Escape)]);
            self.0 = false;
            draw(Source { records: &[], masks: &[], pictures: &[], marks: &[] });
            Ok(())
        }
    }
    let options = Options { size: (200., 100.), title: "Inuit Escape test".into() };
    let window = Window::open(options, Box::new(ListenOnce(true))).unwrap();
    let plain = NSEventModifierFlags(0);
    for repeat in [false, true] {
        window.handle(&key_down(53, "\x1b", plain, repeat));
        assert!(window.draw());
    }
    let chord = case == "--release-control";
    if chord {
        window.handle(&key(53, "\x1b", NSEventModifierFlags::Control));
    }
    eprintln!("ready to quit");
    window.handle(&key_down(53, "\x1b", plain, chord));
    panic!("Escape without a listener did not quit");
}

pub(super) fn run() {
    #[cfg(feature = "macos-escape")]
    check_escape();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let window = Window::open(Options { size: (200.0, 100.0), title: "Inuit window test".into() }, Box::new(OneRect(Rc::clone(&asked), None)));
    let window = match window {
        Ok(window) => window,
        Err(message) => {
            eprintln!("inuit: {message}");
            std::process::exit(1);
        }
    };
    let scale = window.scale();
    let mut shown: Vec<(f32, f32, f32, Vec<Input>)> = Vec::new();

    // The first draw lays the screen out at the size of the window.
    shown.push((200.0, 100.0, scale, vec![]));
    assert!(window.draw(), "the first draw draws");
    check("the first draw is asked for at the size of the window", &asked.borrow(), &shown);

    // Nothing changed, so nothing is drawn.
    assert!(!window.draw(), "nothing changed, so nothing is drawn");
    check("nothing changed, so the screen is not asked for again", &asked.borrow(), &shown);

    // A click at (20, 40) in the window is 60 points below the top of the
    // content, and reaches the screen in device pixels.
    window.handle(&mouse(NSEventType::LeftMouseDown, 20.0, 40.0));
    window.handle(&mouse(NSEventType::LeftMouseUp, 20.0, 40.0));
    shown.push((200.0, 100.0, scale, vec![
        Input::PressDown(20.0 * scale, 60.0 * scale),
        Input::PressUp(20.0 * scale, 60.0 * scale),
    ]));
    assert!(window.draw(), "a click draws");
    check("a click reaches the screen as a press and release at the same place", &asked.borrow(), &shown);

    // A resize lays the screen out again at the new size.
    window.resize((300.0, 50.0));
    shown.push((300.0, 50.0, scale, vec![]));
    assert!(window.draw(), "a resize draws");
    check("a resize asks for the screen at the new size", &asked.borrow(), &shown);

    // Keys reach the view as the first responder gets them: a letter is text,
    // Backspace and the arrows are commands of the system's key bindings, and
    // Command-A is read here because the window has no Edit menu.
    window.handle(&key(0, "a", NSEventModifierFlags(0)));
    window.handle(&key(51, "\u{8}", NSEventModifierFlags(0)));
    window.handle(&key(117, &function(0xf728), NSEventModifierFlags(0)));
    window.handle(&key(123, &function(0xf702), NSEventModifierFlags(0)));
    window.handle(&key(123, &function(0xf702), NSEventModifierFlags::Shift));
    window.handle(&key(123, &function(0xf702), NSEventModifierFlags::Command));
    window.handle(&key(124, &function(0xf703), NSEventModifierFlags::Shift.union(NSEventModifierFlags::Command)));
    window.handle(&key(0, "a", NSEventModifierFlags::Command));
    shown.push((
        300.0,
        50.0,
        scale,
        vec![
            Input::Text("a".into()),
            Input::Key(Key::Backspace),
            Input::Key(Key::Delete),
            Input::Key(Key::Move { to: Move::Backward, extend: false }),
            Input::Key(Key::Move { to: Move::Backward, extend: true }),
            Input::Key(Key::Command(Chord::named("cmd+left"))),
            Input::Key(Key::Move { to: Move::Start, extend: false }),
            Input::Key(Key::Command(Chord::named("shift+cmd+right"))),
            Input::Key(Key::Move { to: Move::End, extend: true }),
            Input::Key(Key::Command(Chord::named("cmd+a"))),
            Input::Key(Key::SelectAll),
        ],
    ));
    assert!(window.draw(), "keys draw");
    check("keys reach the program as text and as moves of the caret", &asked.borrow(), &shown);
    assert!(!window.draw(), "a key that gives nothing draws nothing");
    window.handle(&key(123, &function(0xf702), NSEventModifierFlags::Command.union(NSEventModifierFlags::Shift)));
    shown.push((300.0, 50.0, scale, vec![
        Input::Key(Key::Command(Chord::named("shift+cmd+left"))),
        Input::Key(Key::Move { to: Move::Start, extend: true }),
    ]));
    assert!(window.draw(), "Command-Shift-Left draws");
    check("Command with an arrow moves the caret to an end of the text, and Shift extends the selection", &asked.borrow(), &shown);

    // Up and down are key events in a window of Inuit's own, as in a panel of
    // another program, and move no caret.
    window.handle(&key(126, &function(0xf700), NSEventModifierFlags(0)));
    window.handle(&key(125, &function(0xf701), NSEventModifierFlags(0)));
    shown.push((300.0, 50.0, scale, vec![Input::Key(Key::Up), Input::Key(Key::Down)]));
    assert!(window.draw(), "the arrow keys draw");
    check("up and down are key events in a window of Inuit's own", &asked.borrow(), &shown);

    // An input method composes text through the methods the system calls: the
    // text being composed is marked, and the confirmed text replaces it.
    let client = window.text_input();
    // NSNotFound is how the system says that it names no range.
    let none = NSRange::new(isize::MAX as usize, 0);
    let _ = unsafe {
        client.setMarkedText_selectedRange_replacementRange(&NSString::from_str("ni"), NSRange::new(2, 0), none);
        client.setMarkedText_selectedRange_replacementRange(&NSString::from_str("你好"), NSRange::new(2, 0), none);
        client.insertText_replacementRange(&NSString::from_str("你好"), none);
        client.unmarkText();
    };
    shown.push((
        300.0,
        50.0,
        scale,
        vec![
            Input::Marked { text: "ni".into(), selected: 2..2 },
            Input::Marked { text: "你好".into(), selected: 2..2 },
            Input::Text("你好".into()),
            Input::Unmarked,
        ],
    ));
    assert!(window.draw(), "marked text draws");
    check("an input method's marked text and confirmed text reach the program", &asked.borrow(), &shown);

    // A screen that says where its caret is has it told back to the view, so
    // that an input method can place its candidates. The rect comes back in the
    // coordinates of the screen: from its bottom left corner, with y going up.
    let asked = Rc::new(RefCell::new(Vec::new()));
    let window = Window::open(Options { size: (200.0, 100.0), title: "Inuit caret test".into() }, Box::new(OneRect(Rc::clone(&asked), Some((20.0, 30.0, 2.0, 40.0))))).unwrap();
    assert!(window.draw(), "the first draw draws");
    let scale = window.scale() as f64;
    let client = window.text_input();
    let rect = unsafe { client.firstRectForCharacterRange_actualRange(none, std::ptr::null_mut()) };
    let ns_window = client.window().expect("the view is in a window");
    let content = ns_window.contentRectForFrameRect(ns_window.frame());
    // The caret is 10 points in from the left of the content and 15 points
    // below its top, 1 point wide and 20 points tall.
    let expected = NSRect { origin: NSPoint { x: content.origin.x + 20.0 / scale, y: content.origin.y + 100.0 - (30.0 + 40.0) / scale }, size: NSSize { width: 2.0 / scale, height: 40.0 / scale } };
    assert!((rect.origin.x - expected.origin.x).abs() < 0.01 && (rect.origin.y - expected.origin.y).abs() < 0.01 && (rect.size.width - expected.size.width).abs() < 0.01 && (rect.size.height - expected.size.height).abs() < 0.01, "caret {rect:?}, expected {expected:?}");
    println!("ok: the caret's rect reaches the input method in screen coordinates");

    let origin = ns_window.frame().origin;
    ns_window.setFrameOrigin(NSPoint { x: origin.x + 23., y: origin.y - 11. });
    let moved = ns_window.frame().origin;
    assert_ne!(moved, origin);
    let after = unsafe { client.firstRectForCharacterRange_actualRange(none, std::ptr::null_mut()) };
    assert_eq!(after.size, rect.size);
    assert!((after.origin.x - rect.origin.x - (moved.x - origin.x)).abs() < 0.01);
    assert!((after.origin.y - rect.origin.y - (moved.y - origin.y)).abs() < 0.01);
    assert_eq!(asked.borrow().len(), 1, "moving the window needs no new frame");
    println!("ok: the candidate rectangle follows a window move without redrawing");

    // An input method is told what the program reported of its field at the
    // last frame: its selection and its text, counted in UTF-16 units.
    let asked = Rc::new(RefCell::new(Vec::new()));
    let reported = Rc::new(RefCell::new(Field { text: "😀abcde".into(), caret: 5, anchor: 2, marked: None }));
    let window = Window::open(Options { size: (200.0, 100.0), title: "Inuit field test".into() }, Box::new(WithField(Rc::clone(&asked), Rc::clone(&reported)))).unwrap();
    assert!(window.draw(), "the first draw draws");
    let client = window.text_input();
    let text = |range: NSRange| unsafe { client.attributedSubstringForProposedRange_actualRange(range, std::ptr::null_mut()) }.map(|text| text.string().to_string());
    let mut actual = NSRange::new(usize::MAX, 0);
    let part = unsafe { client.attributedSubstringForProposedRange_actualRange(NSRange::new(4, 10), &mut actual) }.map(|text| text.string().to_string());
    assert_eq!((part, actual), (Some("cde".into()), NSRange::new(4, 3)), "a range past the end of the text stops there");
    assert_eq!(client.selectedRange(), NSRange::new(2, 3), "the selection is in UTF-16 units");
    assert_eq!(text(NSRange::new(0, 3)), Some("😀a".into()), "positions count UTF-16 units");
    for proposed in [NSRange::new(0, 1), NSRange::new(1, 1)] {
        let part = unsafe { client.attributedSubstringForProposedRange_actualRange(proposed, &mut actual) };
        assert_eq!(part.unwrap().string().to_string(), "😀");
        assert_eq!(actual, NSRange::new(0, 2));
    }
    assert_eq!(text(NSRange::new(1, 0)), None, "an empty query stays empty");
    assert_eq!(text(none), None, "no range is proposed");
    assert!(!client.hasMarkedText() && client.markedRange() == none, "nothing is composed");
    unsafe { client.setMarkedText_selectedRange_replacementRange(&NSString::from_str(""), NSRange::new(0, 0), none) };
    assert_eq!(client.selectedRange(), NSRange::new(2, 3), "a redundant clear preserves the selection");

    // A composition is reflected at once, before any frame: over the
    // selection, then over what was composed, and over a range the system
    // names in place of the selection.
    unsafe {
        client.setMarkedText_selectedRange_replacementRange(&NSString::from_str("你"), NSRange::new(0, 1), none);
        assert!(client.hasMarkedText() && client.markedRange() == NSRange::new(2, 1) && client.selectedRange() == NSRange::new(2, 1), "the composition is reported before the frame");
        assert_eq!(text(NSRange::new(2, 1)), Some("你".into()), "the composition is in the text at once");
        client.setMarkedText_selectedRange_replacementRange(&NSString::from_str("你好"), NSRange::new(2, 0), none);
        assert!(client.markedRange() == NSRange::new(2, 2) && client.selectedRange() == NSRange::new(4, 0), "a new composition replaces the one before it");
        assert_eq!(text(NSRange::new(0, 6)), Some("😀你好de".into()));
        client.insertText_replacementRange(&NSString::from_str("日本"), none);
        assert!(!client.hasMarkedText() && client.selectedRange() == NSRange::new(4, 0), "confirmed text ends the composition");
        assert_eq!(text(NSRange::new(0, 6)), Some("😀日本de".into()));
        client.insertText_replacementRange(&NSString::from_str("X"), NSRange::new(0, 2));
        assert_eq!(text(NSRange::new(0, 5)), Some("X日本de".into()), "text goes where the system says");
        assert_eq!(client.selectedRange(), NSRange::new(1, 0));
        client.setMarkedText_selectedRange_replacementRange(&NSString::from_str("か"), NSRange::new(1, 0), NSRange::new(3, 2));
        assert!(client.markedRange() == NSRange::new(3, 1) && client.selectedRange() == NSRange::new(4, 0), "a composition goes where the system says");
        assert_eq!(text(NSRange::new(0, 5)), Some("X日本か".into()));
        client.unmarkText();
        assert!(!client.hasMarkedText());
    }
    assert!(window.draw(), "the composition draws");
    let composed = asked.borrow().last().expect("a frame was asked for").3.clone();
    assert_eq!(composed.len(), 7, "{composed:?}");
    assert_eq!(composed[0], Input::Marked { text: "你".into(), selected: 0..1 });
    assert_eq!(composed[1], Input::Marked { text: "你好".into(), selected: 2..2 });
    assert_eq!(composed[2], Input::Text("日本".into()));
    assert_eq!(composed[3], Input::Replace { range: 0..2, text: "X".into() }, "a range the system names goes to the program");
    assert_eq!(composed[4], Input::Select { caret: 5, anchor: 3 }, "the selection moves to the range a composition names");
    assert_eq!(composed[5], Input::Marked { text: "か".into(), selected: 1..1 });
    assert_eq!(composed[6], Input::Unmarked);

    // After a frame, what the program reports is what the system is told.
    *reported.borrow_mut() = Field { text: "ab".into(), caret: 1, anchor: 0, marked: None };
    window.resize((300.0, 100.0));
    assert!(window.draw(), "a resize draws");
    assert_eq!((client.selectedRange(), text(NSRange::new(0, 2))), (NSRange::new(0, 1), Some("ab".into())), "the view tells what the program reported");

    // A key typed through the system's text input comes with NSNotFound as its
    // replacement range and goes in where the selection is, not at the end.
    *reported.borrow_mut() = Field { text: "ab".into(), caret: 2, anchor: 0, marked: None };
    window.resize((310.0, 100.0));
    assert!(window.draw(), "a resize draws");
    window.handle(&key(0, "c", NSEventModifierFlags(0)));
    assert_eq!((client.selectedRange(), text(NSRange::new(0, 3))), (NSRange::new(1, 0), Some("c".into())), "typed text replaces the selection");

    *reported.borrow_mut() = Field { text: "😀a".into(), caret: 2, anchor: 2, marked: None };
    window.resize((320.0, 100.0));
    assert!(window.draw());
    unsafe { client.insertText_replacementRange(&NSString::from_str("X"), NSRange::new(1, 1)) };
    assert_eq!(text(NSRange::new(0, 3)), Some("Xa".into()), "the pre-frame echo agrees with the field");
    assert_eq!(client.selectedRange(), NSRange::new(1, 0));

    let (font, index) = inuit::system_font().unwrap();
    let host = inuit::Host::new(font, index).unwrap();
    let screen = inuit::ScreenFrames::new(host, "input #q bind=q w-60 h-12\n", "{\"q\":\"😀a\"}".as_bytes()).unwrap();
    let window = Window::open(Options { size: (240., 48.), title: "Inuit composition test".into() }, Box::new(screen)).unwrap();
    assert!(window.draw());
    let client = window.text_input();
    unsafe { client.setMarkedText_selectedRange_replacementRange(&NSString::from_str("你"), NSRange::new(1, 0), none) };
    assert!(window.draw());
    assert_eq!(client.markedRange(), NSRange::new(3, 1));
    unsafe { client.setMarkedText_selectedRange_replacementRange(&NSString::from_str(""), NSRange::new(0, 0), none) };
    for after_draw in [false, true] {
        if after_draw { assert!(window.draw()); }
        assert!(!client.hasMarkedText());
        assert_eq!(client.markedRange(), none);
        assert_eq!(client.selectedRange(), NSRange::new(3, 0));
        let text = unsafe { client.attributedSubstringForProposedRange_actualRange(NSRange::new(0, 4), &mut actual) };
        assert_eq!(text.unwrap().string().to_string(), "😀a");
    }
    unsafe { client.firstRectForCharacterRange_actualRange(NSRange::new(0, 3), &mut actual) };
    assert_eq!(actual, NSRange::new(3, 0), "the returned rectangle represents the caret");
}
