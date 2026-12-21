//! Keyboard input in a view attached to a panel of another program. Tab and
//! Shift+Tab move focus without reporting a key to the program. Each arrow
//! is a key event for the program and never text, whether the system gives the
//! key to the view or the program hands the key over. A standalone main keeps
//! AppKit on the main thread and lets the test drive each draw without running
//! the timer.

use std::cell::RefCell;
use std::rc::Rc;

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSEvent, NSEventModifierFlags, NSEventType, NSPanel,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

/// A key pressed in the window, as the keyboard makes it. An arrow key carries
/// the function flag and one of the function-key characters, U+F700 to U+F703.
fn key(window: &NSWindow, code: u16, characters: &str, flags: NSEventModifierFlags) -> Retained<NSEvent> {
    key_event(window, NSEventType::KeyDown, code, characters, characters, flags)
}

fn key_event(window: &NSWindow, kind: NSEventType, code: u16, characters: &str, ignoring_modifiers: &str, flags: NSEventModifierFlags) -> Retained<NSEvent> {
    let flags = if ARROWS.iter().any(|arrow| arrow.0 == code) {
        flags.union(NSEventModifierFlags::Function)
    } else {
        flags
    };
    let characters = NSString::from_str(characters);
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::new(0.0, 0.0),
        flags,
        0.0,
        window.windowNumber(),
        None,
        &characters,
        &NSString::from_str(ignoring_modifiers),
        false,
        code,
    )
    .expect("AppKit makes a key event")
}

/// The arrows from their key codes, with the character of each.
const ARROWS: [(u16, &str, &str); 4] = [(125, "\u{f701}", "down"), (126, "\u{f700}", "up"), (123, "\u{f702}", "left"), (124, "\u{f703}", "right")];

fn key_line(name: &str) -> String {
    format!(r#"{{"key":"{name}","type":"key"}}"#)
}

pub(super) fn run() {
    let main = MainThreadMarker::new().expect("AppKit runs on the main thread");
    let _app = NSApplication::sharedApplication(main);
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(644.0, 544.0)),
        NSWindowStyleMask::Titled,
        NSBackingStoreType::Buffered,
        false,
    );
    let parent = window.contentView().expect("the host has a content view");
    let attach = |template: &str, data: &[u8], size: NSSize| {
        let (font, index) = inuit::system_font().expect("a system font");
        let screen = inuit::ScreenFrames::new(inuit::Host::new(font, index).expect("a host"), template, data)
            .expect("the screen of the panel");
        let lines = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&lines);
        let handle = screen.handle();
        let screen = screen.on_event(move |line| sink.borrow_mut().push(line.to_owned()));
        let attached = inuit_window::attach(&parent, NSRect::new(NSPoint::new(12.0, 12.0), size), Box::new(screen))
            .expect("Inuit attaches to the panel");
        assert!(attached.draw(), "the panel is drawn once");
        lines.borrow_mut().clear();
        (attached, lines, handle)
    };
    let (attached, lines, _) = attach(
        include_str!("../../../../examples/panel/Panel.inui"),
        include_bytes!("../../../../examples/panel/data.json"),
        NSSize::new(376.0, 192.0),
    );

    let arrows: Vec<String> = ARROWS.iter().map(|(_, _, name)| key_line(name)).collect();
    // The system gives each key to the view, as the first responder of the
    // panel, and then the program hands each one over.
    for handed in [false, true] {
        for (code, characters, _) in ARROWS {
            let event = key(&window, code, characters, NSEventModifierFlags(0));
            if handed {
                attached.handle(&event);
            } else {
                window.sendEvent(&event);
            }
            assert!(attached.draw(), "a key draws a frame");
        }
    }
    let reported = lines.borrow().clone();
    let both = [arrows.clone(), arrows.clone()].concat();
    assert_eq!(reported, both, "each arrow is a key event, given by the system and handed over alike");
    assert!(reported.iter().all(|line| !line.contains(r#""change""#)), "no arrow is text in the field");

    // Left and right also move the caret of the field that has the focus:
    // after "ab", a left arrow and "c" give "acb".
    let plain = NSEventModifierFlags(0);
    for (code, characters) in [(0u16, "a"), (0, "b"), (123, "\u{f702}"), (0, "c")] {
        attached.handle(&key(&window, code, characters, plain));
        assert!(attached.draw());
    }
    // Shift with an arrow is still that arrow.
    attached.handle(&key(&window, 125, "\u{f701}", NSEventModifierFlags::Shift));
    assert!(attached.draw());
    // Command-Left reports the chord and still moves the caret to the start.
    attached.handle(&key(&window, 123, "\u{f702}", NSEventModifierFlags::Command));
    assert!(attached.draw());
    attached.handle(&key(&window, 0, "x", plain));
    assert!(attached.draw());
    let typed = lines.borrow()[arrows.len() * 2..].to_vec();
    let says = |at: usize, part: &str| typed.get(at).is_some_and(|line| line.contains(part));
    assert_eq!(typed.len(), 7, "{typed:?}");
    assert!(says(0, r#""change":"a""#) && says(1, r#""change":"ab""#), "{typed:?}");
    assert_eq!(typed[2], key_line("left"), "the left arrow is a key event and moves the caret");
    assert!(says(3, r#""change":"acb""#), "the caret moved left before c was typed: {typed:?}");
    assert_eq!(typed[4], key_line("down"), "Shift with an arrow is still that arrow");
    assert_eq!(typed[5], key_line("cmd+left"));
    assert!(says(6, r#""change":"xacb""#), "Command-Left moved the caret before x was typed: {typed:?}");
    lines.borrow_mut().clear();

    attached.handle(&key_event(&window, NSEventType::KeyDown, 49, "\0", " ", NSEventModifierFlags::Control));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("ctrl+space")]);

    let shift_command = NSEventModifierFlags::Shift | NSEventModifierFlags::Command;
    assert!(attached.key_equivalent(&key(&window, 40, "K", shift_command)));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("shift+cmd+k")]);

    // Option-K names the unmodified key, but AppKit inserts the typed character.
    let option_k = key_event(&window, NSEventType::KeyDown, 40, "˚", "k", NSEventModifierFlags::Option);
    attached.handle(&option_k);
    assert!(attached.draw());
    let option = lines.take();
    assert_eq!(option.len(), 2, "{option:?}");
    assert_eq!(option[0], key_line("alt+k"));
    assert!(option[1].contains(r#""change":"x˚acb""#), "{option:?}");
    attached.detach();

    let (attached, lines, _) = attach("div bg-[#1b1b1f] h-10\n", b"{}", NSSize::new(376.0, 192.0));
    attached.handle(&key(&window, 40, "k", NSEventModifierFlags::Command));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("cmd+k")], "a chord needs no text field");
    attached.detach();

    let (attached, lines, handle) = attach(
        include_str!("../../../../examples/bar/bar.inui"),
        include_bytes!("../../../../examples/bar/empty.json"),
        NSSize::new(620.0, 520.0),
    );
    handle.capture_next_key();
    attached.handle(&key(&window, 7, "x", plain));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("x")]);
    attached.handle(&key(&window, 16, "y", plain));
    assert!(attached.draw());
    let resumed = lines.take();
    assert_eq!(resumed.len(), 1, "{resumed:?}");
    assert!(resumed[0].contains(r#""change":"y""#), "typing resumes after one key: {resumed:?}");

    handle.capture_next_key();
    attached.handle(&key_event(&window, NSEventType::FlagsChanged, 58, "", "", NSEventModifierFlags::Option));
    attached.handle(&option_k);
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("alt+k")], "Option alone does not consume capture, and Option-K inserts no text");

    handle.capture_next_key();
    attached.handle(&key(&window, 48, "\t", plain));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("tab")], "captured Tab reports no focus change");

    handle.capture_next_key();
    assert!(attached.key_equivalent(&key(&window, 0, "a", NSEventModifierFlags::Command)));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("cmd+a")]);
    attached.handle(&key(&window, 6, "z", plain));
    assert!(attached.draw());
    let after_command = lines.take();
    assert_eq!(after_command.len(), 1, "{after_command:?}");
    assert!(after_command[0].contains(r#""change":"yz""#), "captured Command-A did not select the text: {after_command:?}");
    attached.detach();

    for handed in [false, true] {
        let check_tabs = |template: &str, data: &[u8], size, steps: &[(bool, &str)]| {
            let (attached, lines, _) = attach(template, data, size);
            for &(backward, target) in steps {
                let (characters, flags) = if backward { ("\u{19}", NSEventModifierFlags::Shift) } else { ("\t", plain) };
                let event = key(&window, 48, characters, flags);
                if handed {
                    attached.handle(&event);
                } else {
                    window.sendEvent(&event);
                }
                assert!(attached.draw(), "Tab draws a frame");
                let focus = format!(r##"{{"focus":"{target}","type":"focus"}}"##);
                assert_eq!(lines.take(), [focus], "only focus is reported: handed={handed}, backward={backward}");
            }
            attached.detach();
        };
        check_tabs(
            include_str!("../../../../examples/settings/general.inui"),
            include_bytes!("../../../../examples/settings/default.json"),
            NSSize::new(460.0, 420.0),
            &[(false, "#launch-at-login"), (false, "#show-recent-apps"), (true, "#launch-at-login")],
        );
        // Search already has focus when the bar opens.
        check_tabs(
            include_str!("../../../../examples/bar/bar.inui"),
            include_bytes!("../../../../examples/bar/results.json"),
            NSSize::new(620.0, 520.0),
            &[(false, "screen/#0/body/rows[1]/#0"), (true, "#search")],
        );
    }
}
