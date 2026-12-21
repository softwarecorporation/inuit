//! Keyboard input and accessibility in a view attached to a host panel. Tab and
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
    NSAccessibility, NSAccessibilityElement, NSApplication, NSBackingStoreType, NSEvent,
    NSEventModifierFlags, NSEventType, NSObjectNSAccessibility, NSPanel, NSView, NSWindow, NSWindowStyleMask,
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
    placed(name, name)
}

/// The line of a key whose character in the layout that is active differs
/// from the name of its place on the keyboard.
fn placed(key: &str, physical: &str) -> String {
    format!(r#"{{"key":"{key}","physical":"{physical}","type":"key"}}"#)
}

/// The line of a modifier pressed on its own, or released on its own.
fn modifier_line(modifier: &str, pressed: bool) -> String {
    format!(r#"{{"modifier":"{modifier}","pressed":{pressed},"type":"modifier"}}"#)
}

/// The event the system sends when a modifier key is pressed or released. Its
/// flags are those after the change.
fn flags_changed(window: &NSWindow, code: u16, flags: NSEventModifierFlags) -> Retained<NSEvent> {
    key_event(window, NSEventType::FlagsChanged, code, "", "", flags)
}

fn controls(
    parent: &NSView,
    expected: &[(&str, &str, bool)],
    focused: Option<usize>,
) -> Vec<Retained<NSAccessibilityElement>> {
    let view = parent.subviews().lastObject().expect("attached view");
    let children = view.accessibilityChildren().expect("accessible controls");
    // Text is listed with the controls, so that a screen reader can read it.
    // The controls are the elements that are not text, in their order.
    let elements: Vec<Retained<NSAccessibilityElement>> =
        (0..children.count()).map(|i| children.objectAtIndex(i).downcast::<NSAccessibilityElement>().expect("AppKit element")).collect();
    let is_text = |element: &NSAccessibilityElement| element.accessibilityRole().is_some_and(|role| role.to_string() == "AXStaticText");
    assert!(elements.iter().any(|element| is_text(element)), "text is listed for a screen reader");
    let elements: Vec<Retained<NSAccessibilityElement>> = elements.into_iter().filter(|element| !is_text(element)).collect();
    assert_eq!(elements.len(), expected.len(), "the buttons and the inputs, beside the text");
    if let Some(index) = focused {
        let current = view.accessibilityFocusedUIElement().expect("focused control");
        assert!(std::ptr::eq(Retained::as_ptr(&current).cast::<NSAccessibilityElement>(), Retained::as_ptr(&elements[index])));
    }
    let bounds = view.window().unwrap().convertRectToScreen(view.convertRect_toView(view.bounds(), None));
    let mut controls = Vec::new();
    let mut previous: Option<NSRect> = None;
    for (i, &(role, name, enabled)) in expected.iter().enumerate() {
        let child = &elements[i];
        assert_eq!(child.accessibilityRole().unwrap().to_string(), role, "{name}");
        let label = child.accessibilityLabel().unwrap().to_string();
        assert!(label.contains(name), "child {i}: expected {name} in {label}");
        assert_eq!(child.isAccessibilityEnabled(), enabled, "{name}");
        assert_eq!(child.isAccessibilityFocused(), focused == Some(i), "{name}");

        // AppKit measures from the bottom of the screen. The last bar rows
        // extend below the viewport and the three position choices share a row.
        let frame = child.accessibilityFrame();
        assert!(frame.size.width > 0.0 && frame.size.height > 0.0, "{name}: {frame:?}");
        assert!(frame.origin.x >= bounds.origin.x && frame.origin.x + frame.size.width <= bounds.origin.x + bounds.size.width,
            "{name}: {frame:?} outside {bounds:?}");
        assert!(frame.origin.y + frame.size.height <= bounds.origin.y + bounds.size.height, "{name}: {frame:?}");
        if let Some(last) = previous {
            assert!(frame.origin.y < last.origin.y || (frame.origin.y == last.origin.y && frame.origin.x > last.origin.x),
                "{name}: {frame:?} should follow {last:?}");
        }
        previous = Some(frame);
        controls.push(child.clone());
    }
    controls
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

    // Option-Space reaches the program as the key event `alt+space`, and AppKit
    // then inserts the character that Option and Space give, a no-break space.
    // The event is made to order, with the key code of Space and the flag of
    // Option: it is never sent to the screen, where another program may hold
    // that key.
    for handed in [false, true] {
        let option_space = key_event(&window, NSEventType::KeyDown, 49, "\u{a0}", " ", NSEventModifierFlags::Option);
        if handed {
            attached.handle(&option_space);
        } else {
            window.sendEvent(&option_space);
        }
        assert!(attached.draw());
        let got = lines.take();
        assert_eq!(got.len(), 2, "handed={handed}: {got:?}");
        assert_eq!(got[0], key_line("alt+space"), "handed={handed}");
        // The caret stands after what Option-K typed, and the no-break space goes in there.
        let spaces = "\u{a0}".repeat(usize::from(handed) + 1);
        assert!(got[1].contains(format!(r#""change":"x˚{spaces}acb""#).as_str()), "{}", got[1]);
    }

    // A modifier pressed on its own and released on its own is its own event,
    // whether the system gives the change of flags to the view or the program
    // hands it over. It is never text: no line but the line of the modifier.
    let modifiers = [
        (59, NSEventModifierFlags::Control, "ctrl"), (62, NSEventModifierFlags::Control, "ctrl"),
        (58, NSEventModifierFlags::Option, "alt"), (61, NSEventModifierFlags::Option, "alt"),
        (56, NSEventModifierFlags::Shift, "shift"), (60, NSEventModifierFlags::Shift, "shift"),
        (55, NSEventModifierFlags::Command, "cmd"), (54, NSEventModifierFlags::Command, "cmd"),
        (57, NSEventModifierFlags::CapsLock, "caps-lock"), (63, NSEventModifierFlags::Function, "fn"),
    ];
    for handed in [false, true] {
        for (code, flag, name) in modifiers {
            for flags in [flag, plain] {
                let event = flags_changed(&window, code, flags);
                if handed {
                    attached.handle(&event);
                } else {
                    window.sendEvent(&event);
                }
                assert!(attached.draw(), "a modifier draws a frame");
                assert_eq!(lines.take(), [modifier_line(name, flags == flag)], "handed={handed}, {name}, {flags:?}");
            }
        }
    }
    attached.detach();

    let (attached, lines, _) = attach("div bg-[#1b1b1f] h-10\n", b"{}", NSSize::new(376.0, 192.0));
    attached.handle(&key(&window, 40, "k", NSEventModifierFlags::Command));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("cmd+k")], "a chord needs no text field");
    // A key that the layout of the United States has no name for is named by
    // its character alone. Zero of the numeric pad has the key code 82.
    assert!(attached.key_equivalent(&key(&window, 82, "0", NSEventModifierFlags::Command)));
    assert!(attached.draw());
    assert_eq!(lines.take(), [r#"{"key":"cmd+0","type":"key"}"#]);
    // With no field to type in, Option-Space is the key event alone.
    attached.handle(&key_event(&window, NSEventType::KeyDown, 49, "\u{a0}", " ", NSEventModifierFlags::Option));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("alt+space")], "Option-Space is a key event with no field");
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

    // A key is named by its place on the keyboard as well as by its character,
    // so a program keeps a shortcut through a change of keyboard layout. On a
    // Russian layout the key that the layout of the United States names k gives
    // к, and on a German layout Shift and the key 7 give a slash.
    handle.capture_next_key();
    attached.handle(&key_event(&window, NSEventType::KeyDown, 40, "К", "К", NSEventModifierFlags::Shift));
    assert!(attached.draw());
    assert_eq!(lines.take(), [placed("shift+к", "shift+k")], "the key is named by its place with the same modifiers");
    handle.capture_next_key();
    attached.handle(&key_event(&window, NSEventType::KeyDown, 26, "/", "/", NSEventModifierFlags::Shift));
    assert!(attached.draw());
    assert_eq!(lines.take(), [placed("shift+/", "shift+7")], "the name of a place does not change with Shift");

    attached.handle(&key(&window, 16, "y", plain));
    assert!(attached.draw());
    let resumed = lines.take();
    assert_eq!(resumed.len(), 1, "{resumed:?}");
    assert!(resumed[0].contains(r#""change":"y""#), "typing resumes after one key: {resumed:?}");

    handle.capture_next_key();
    attached.handle(&key_event(&window, NSEventType::FlagsChanged, 58, "", "", NSEventModifierFlags::Option));
    attached.handle(&option_k);
    assert!(attached.draw());
    assert_eq!(lines.take(), [modifier_line("alt", true), key_line("alt+k")], "Option alone does not consume capture, and Option-K inserts no text");

    // A modifier alone does not end a capture of a key: it is reported, and
    // the key that follows is still taken.
    handle.capture_next_key();
    attached.handle(&flags_changed(&window, 56, NSEventModifierFlags::Shift));
    attached.handle(&key_event(&window, NSEventType::KeyDown, 7, "X", "x", NSEventModifierFlags::Shift));
    assert!(attached.draw());
    assert_eq!(lines.take(), [modifier_line("shift", true), key_line("shift+x")], "a modifier alone does not end a capture of a key");
    attached.handle(&flags_changed(&window, 56, plain));
    assert!(attached.draw());
    assert_eq!(lines.take(), [modifier_line("shift", false)]);
    // A host that keeps the events of the panel may hand over a key down for
    // a modifier key itself.
    attached.handle(&key(&window, 60, "", NSEventModifierFlags::Shift));
    assert!(attached.draw());
    assert_eq!(lines.take(), [modifier_line("shift", true)], "a key down for a modifier reports it pressed");

    // While a key is captured, Option-Space is taken as that key and inserts
    // nothing into the field.
    handle.capture_next_key();
    attached.handle(&key_event(&window, NSEventType::KeyDown, 49, "\u{a0}", " ", NSEventModifierFlags::Option));
    assert!(attached.draw());
    assert_eq!(lines.take(), [key_line("alt+space")], "Option-Space is taken while a key is captured");
    attached.handle(&key(&window, 6, "z", plain));
    assert!(attached.draw());
    let after_space = lines.take();
    assert_eq!(after_space.len(), 1, "{after_space:?}");
    assert!(after_space[0].contains(r#""change":"yz""#), "Option-Space inserted nothing into the field: {after_space:?}");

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

    let general = include_str!("../../../../examples/settings/general.inui")
        .replace("#compact-mode", "#compact-mode disabled");
    let (attached, lines, _) = attach(
        &general,
        include_bytes!("../../../../examples/settings/default.json"),
        NSSize::new(460.0, 420.0),
    );
    let settings = [
        ("AXButton", "Launch at Login Automatically start Rover when you log in", true),
        ("AXButton", "Show Recent Apps", true),
        ("AXButton", "Top", true),
        ("AXButton", "Center", true),
        ("AXButton", "Bottom", true),
        ("AXButton", "Compact Mode", false),
    ];
    controls(&parent, &settings, None);
    attached.handle(&key(&window, 48, "\t", plain));
    assert!(attached.draw());
    assert_eq!(lines.take(), [r##"{"focus":"#launch-at-login","type":"focus"}"##]);
    let switches = controls(&parent, &settings, Some(0));
    assert!(!switches[5].accessibilityPerformPress(), "disabled switch");
    assert!(switches[0].accessibilityPerformPress());
    assert!(lines.borrow().is_empty(), "press waits for draw");
    assert!(attached.draw());
    assert_eq!(lines.take(), [r#"{"event":"toggle:launch_at_login","key":"launch-at-login","path":"screen/#0/launch-at-login","type":"event"}"#]);
    attached.detach();
    assert!(!switches[0].accessibilityPerformPress(), "detached switch");

    let (attached, lines, handle) = attach(
        include_str!("../../../../examples/bar/bar.inui"),
        include_bytes!("../../../../examples/bar/results.json"),
        NSSize::new(620.0, 520.0),
    );
    let results = [
        ("AXTextField", "Search for apps and commands…", true),
        ("AXButton", "Left Half", true),
        ("AXButton", "Right Half", true),
        ("AXButton", "Maximize", true),
        ("AXButton", "Center", true),
        ("AXButton", "Switch Room", true),
        ("AXButton", "Clipboard History", true),
        ("AXButton", "File Search", true),
        ("AXButton", "Open Terminal", true),
        ("AXButton", "Safari", true),
        ("AXButton", "Terminal", true),
        ("AXButton", "Zed", true),
    ];
    let initial = controls(&parent, &results, Some(0));
    let value = initial[0].accessibilityValue().unwrap().downcast::<NSString>().unwrap();
    assert_eq!(value.to_string(), "");
    attached.handle(&key(&window, 48, "\t", plain));
    assert!(attached.draw());
    assert_eq!(lines.take(), [r#"{"focus":"screen/#0/body/rows[1]/#0","type":"focus"}"#]);
    let rows = controls(&parent, &results, Some(1));
    assert!(handle.set_data(include_bytes!("../../../../examples/bar/empty.json")).unwrap());
    assert!(attached.draw());
    assert!(!rows[1].accessibilityPerformPress(), "removed result");
    attached.draw();
    assert!(lines.take().is_empty(), "no event from a stale result");
    attached.detach();
}
