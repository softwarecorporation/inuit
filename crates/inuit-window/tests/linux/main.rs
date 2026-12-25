//! Run the scripted test only on a private 390x844 display (see ci.yml).
//! For a normal window: cargo test -p inuit-window --test linux -- --ignored --exact open_companion --nocapture

#![cfg(target_os = "linux")]

use inuit::ScreenFrames;
use inuit_window::{Chord, Frames, Input, Key, Options, show};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const WIDTH: usize = 390;
const HEIGHT: usize = 844;
const TIMEOUT: Duration = Duration::from_secs(15);

fn options() -> Options {
    Options { size: (WIDTH as f32, HEIGHT as f32), title: "Inuit sample".into() }
}

fn companion() -> ScreenFrames {
    let font = include_bytes!("../../../../examples/fonts/Geist-Regular.ttf");
    let host = inuit::Host::new(font.to_vec(), 0).unwrap();
    ScreenFrames::new(
        host,
        include_str!("../../../../examples/companion/CompanionScreen.inui"),
        include_bytes!("../../../../examples/companion/context.json"),
    )
    .unwrap()
}

#[test]
#[ignore = "interactive Linux window"]
fn open_companion() {
    show(options(), Box::new(companion())).unwrap();
}

// Render a separate screen, without going through the window's renderer or buffers.
fn reference(width: usize, height: usize, scale: f32) -> (Vec<u8>, [f32; 2]) {
    let mut screen = companion();
    let mut pixels = vec![0; width * height * 4];
    screen
        .frame(width as f32 / scale, height as f32 / scale, scale, &[], &mut |source| {
            assert!(!source.records.is_empty());
            inuit_soft::paint(
                source.records,
                source.masks,
                source.pictures,
                &mut inuit_soft::Target {
                    pixels: &mut pixels,
                    stride: width * 4,
                    width: width as u32,
                    height: height as u32,
                },
            );
            if std::env::var_os("INUIT_TEST_VULKAN").is_some() {
                let mut gpu = inuit_gpu::Renderer::new().expect("CI needs a Vulkan driver");
                let picture = gpu.render(&source, width as u32, height as u32).unwrap();
                assert_eq!(picture.pixels.len(), pixels.len());
                // Exclude device creation and first use. The public call waits for
                // the queue and reads the result; it cannot time the copy alone.
                let mut samples = [Duration::ZERO; 9];
                for elapsed in &mut samples {
                    let start = Instant::now();
                    let next = gpu.render(&source, width as u32, height as u32).unwrap();
                    *elapsed = start.elapsed();
                    assert_eq!(next.pixels.len(), picture.pixels.len());
                }
                samples.sort_unstable();
                eprintln!(
                    "{width}x{height} Vulkan render through readback: {} bytes, median {:?} over 9 warm frames",
                    picture.pixels.len(),
                    samples[4]
                );
                for (i, (a, b)) in picture.pixels.chunks_exact(4).zip(pixels.chunks_exact(4)).enumerate() {
                    assert!((0..3).all(|c| a[c].abs_diff(b[c]) <= inuit_gpu::TOLERANCE), "pixel {i}: {a:?} vs {b:?}");
                }
                pixels = picture.pixels;
            }
        })
        .unwrap();
    let rgb = pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    let [x, y, w, h] = screen
        .accessibility()
        .iter()
        .filter(|control| control.role == inuit_core::tree::Role::Button)
        .nth(1)
        .expect("second companion action")
        .rect;
    (rgb, [(x + w / 2.).round(), (y + h / 2.).round()])
}

fn run(program: &str, args: &[&str]) -> Vec<u8> {
    let output = Command::new(program).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{program} {args:?}: {} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn screenshot(wayland: bool, width: usize, height: usize, scale: f32) -> Vec<u8> {
    if wayland {
        let ppm = run("grim", &["-o", "HEADLESS-1", "-s", &scale.to_string(), "-t", "ppm", "-"]);
        let header = format!("P6\n{width} {height}\n255\n");
        ppm.strip_prefix(header.as_bytes()).expect("unexpected output geometry").to_vec()
    } else {
        run("import", &["-window", "root", "-crop", &format!("{width}x{height}+0+0"), "-depth", "8", "rgb:-"])
    }
}

struct Probe {
    screen: ScreenFrames,
    events: std::sync::mpsc::Sender<Input>,
}

impl Frames for Probe {
    fn accessibility(&self) -> &[inuit_window::Control] {
        self.screen.accessibility()
    }

    fn key_capture(&mut self) -> Option<std::rc::Rc<std::cell::Cell<bool>>> {
        self.screen.key_capture()
    }

    fn needs_frame(&self) -> bool {
        self.screen.needs_frame()
    }

    fn frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        // Let the driver release keys or move focus before a slow draw outlasts repeat_delay.
        for event in input {
            if !matches!(event, Input::Hover(_)) {
                self.events.send(event.clone()).unwrap();
            }
        }
        self.screen.frame(width, height, scale, input, draw)?;
        // Xvfb has no window manager to send WM_DELETE_WINDOW.
        if input.contains(&Input::Key(Key::Up)) {
            return Err("end of companion script".into());
        }
        Ok(())
    }
}

#[test]
#[ignore = "injects input into a private Xvfb or headless Sway session"]
fn companion_pixels_and_input() {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let (events, received) = std::sync::mpsc::channel();
    let (actions, reported) = std::sync::mpsc::channel();
    let window = thread::spawn(move || {
        show(
            options(),
            Box::new(Probe {
                screen: companion().on_event(move |line| actions.send(line.to_owned()).unwrap()),
                events,
            }),
        )
    });

    // Map, first commit and X11 tiles may all be visible at different times.
    let compare = |width, height, scale| {
        let (expected, center) = reference(width, height, scale);
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if window.is_finished() {
                panic!("window closed before presentation");
            }
            let actual = screenshot(wayland, width, height, scale);
            assert_eq!(actual.len(), expected.len());
            if actual == expected {
                if !wayland {
                    // A matching crop of the root alone cannot rule out a larger stale client.
                    let client = run("import", &["-window", "Inuit sample", "-depth", "8", "rgb:-"]);
                    assert_eq!(client.len(), expected.len(), "wrong X11 client size at {width}x{height}");
                    assert!(client == expected, "X11 client differs from root at {width}x{height}");
                }
                eprintln!("{width}x{height} at {scale}x: all RGB bytes match");
                break center;
            }
            if Instant::now() >= deadline {
                let i = actual.iter().zip(&expected).position(|(a, b)| a != b).unwrap() / 3;
                panic!(
                    "pixel ({}, {}): got {:?}, expected {:?}",
                    i % width,
                    i / width,
                    &actual[i * 3..][..3],
                    &expected[i * 3..][..3]
                );
            }
            thread::sleep(Duration::from_millis(100));
        }
    };
    compare(WIDTH, HEIGHT, 1.);
    // Resize the live window to 360 × 800 points, then click in logical coordinates.
    let ([x, y], scale) = if wayland {
        run("swaymsg", &["output", "HEADLESS-1", "mode", "558x1212", "scale", "1.5"]);
        let [x, y] = compare(558, 1212, 1.5);
        run("swaymsg", &["seat", "seat0", "cursor", "set", &x.to_string(), &y.to_string()]);
        run("xdotool", &["click", "4"]);
        let wheel = received.recv_timeout(TIMEOUT).unwrap();
        assert!(matches!(wheel, Input::Scroll { x: px, y: py, dx: 0., dy }
            if px == x * 1.5 && py == y * 1.5 && dy < 0.), "{wheel:?}");
        run("swaymsg", &["seat", "seat0", "cursor", "set", "10", "10"]);
        run("swaymsg", &["output", "HEADLESS-1", "mode", "450x1000", "scale", "1.25"]);
        (compare(450, 1000, 1.25), 1.25)
    } else {
        // Queue each burst on one connection without waiting for intermediate paints.
        // With Xvfb's 65535-word limit the last PutImage bands have 45 and 163 rows.
        for (width, height) in [(359, 773), (387, 839)] {
            run("xdotool", &[
                "search", "--name", "Inuit sample",
                "windowsize", "381", "821",
                "windowsize", "333", "751",
                "windowsize", &width.to_string(), &height.to_string(),
            ]);
            compare(width, height, 1.);
        }
        run("xdotool", &["search", "--name", "Inuit sample", "windowsize", "360", "800"]);
        (compare(360, 800, 1.), 1.)
    };

    if wayland {
        run("swaymsg", &["seat", "seat0", "cursor", "set", &x.to_string(), &y.to_string()]);
        for action in ["press", "release"] {
            run("swaymsg", &["seat", "seat0", "cursor", action, "button1"]);
        }
    } else {
        run("xdotool", &["mousemove", &x.to_string(), &y.to_string(), "click", "1"]);
    }
    assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::PressDown(x * scale, y * scale));
    assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::PressUp(x * scale, y * scale));
    let action = reported.recv_timeout(TIMEOUT).unwrap();
    assert!(action.contains(r#""event":"choose:1""#), "{action}");
    // On Wayland the enclosing Xvfb feeds Sway a physical US key position.
    run("xdotool", &["key", "Down", "a"]);
    assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::Key(Key::Down));
    assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::Text("a".into()));
    eprintln!("press and release at ({x}, {y}) points, {action}, Down, text a");
    // Releasing the previous owner must not stop w. Shift changes its
    // symbol without taking ownership, on both X11 and Wayland.
    run("xdotool", &["keydown", "q", "keydown", "w", "keyup", "q"]);
    let next = || received.recv_timeout(TIMEOUT).unwrap();
    let letter = |s: &str| Input::Text(s.into());
    let shift = |pressed| Input::Key(Key::Modifier { modifier: "shift", pressed });
    let until_shift = |pressed, previous| {
        let end = Instant::now() + TIMEOUT;
        loop {
            let input = received.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap();
            if input == shift(pressed) {
                break;
            }
            assert_eq!(input, letter(previous));
        }
    };
    assert_eq!(next(), letter("q"));
    assert_eq!(next(), letter("w"));
    assert_eq!(next(), letter("w"));
    for (action, pressed, before, after) in [("keydown", true, "w", "W"), ("keyup", false, "W", "w")] {
        run("xdotool", &[action, "Shift_L"]);
        until_shift(pressed, before);
        assert_eq!(next(), letter(after));
    }
    run("xdotool", &["keyup", "w", "key", "Shift_L"]);
    until_shift(true, "w");
    assert_eq!(next(), shift(false));
    assert_eq!(received.recv_timeout(Duration::from_millis(350)), Err(std::sync::mpsc::RecvTimeoutError::Timeout));
    eprintln!("repeat q → w → W → w → quiet");
    if wayland {
        run("swaymsg", &["input", "type:keyboard", "xkb_options", "compose:menu"]);
    } else {
        run("setxkbmap", &["-layout", "us", "-option", "compose:menu"]);
    }
    // Holding the first letter of Compose o e must not finish the pair
    // with another o. The final e, in contrast, can repeat as plain text.
    run("xdotool", &["key", "135", "keydown", "o", "sleep", "1.1", "keyup", "o", "keydown", "e"]);
    assert_eq!(next(), letter("œ"));
    assert_eq!(next(), letter("e"));
    run("xdotool", &["keyup", "e", "key", "Shift_L"]);
    until_shift(true, "e");
    assert_eq!(next(), shift(false));
    // Holding Backspace to cancel Compose must not start editing the field.
    run("xdotool", &["key", "135", "o", "keydown", "BackSpace", "sleep", "1.1", "keyup", "BackSpace", "key", "e"]);
    assert_eq!(next(), letter("e"));
    // Releasing and pressing the same letter is not autorepeat.
    run("xdotool", &["key", "135", "s", "s"]);
    assert_eq!(next(), letter("ß"));
    // Both orders of the acute pair commit once, before the next plain key.
    run("xdotool", &["key", "135", "apostrophe", "a", "135", "e", "apostrophe", "x"]);
    assert_eq!(next(), letter("á"));
    assert_eq!(next(), letter("é"));
    assert_eq!(next(), letter("x"));
    eprintln!("Compose: held o + held e → œ then e, held Backspace cancels, separate s taps → ß");
    if wayland {
        let keyboard = |setting, value| {
            run("swaymsg", &["input", "type:keyboard", setting, value]);
        };
        let text = |keys: &str, expected: &str| {
            run("xdotool", &format!("key {keys}").split_whitespace().collect::<Vec<_>>());
            assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::Text(expected.into()));
        };
        keyboard("xkb_layout", "de");
        // Xvfb supplies Sway's modifier mask. Use the actual right Alt key
        // (X11 108, evdev 100), not the virtual ISO_Level3_Shift key.
        run("setxkbmap", &["-layout", "us", "-option", "lv3:ralt_switch"]);
        text("equal 108+a", "ǽ");
        text("108+q", "@");
        text("108+e", "€");
        run("xdotool", &["key", "Caps_Lock", "y", "shift+y", "1", "Caps_Lock", "shift+108+q", "alt+y"]);
        let modifier = |modifier, pressed| Input::Key(Key::Modifier { modifier, pressed });
        for expected in [
            modifier("caps-lock", true),
            Input::Text("Z".into()),
            modifier("shift", true),
            Input::Text("z".into()),
            modifier("shift", false),
            Input::Text("1".into()),
            modifier("caps-lock", false),
            modifier("shift", true),
            Input::Text("Ω".into()),
            modifier("shift", false),
            modifier("alt", true),
            Input::Key(Key::Command(Chord::named("alt+y"))),
            modifier("alt", false),
        ] {
            assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), expected);
        }
        run("python3", &["tests/linux/groups.py"]);
        let groups = ";:mMöÖñÑæÆQAaq";
        for expected in groups.chars() {
            assert_eq!(next(), Input::Text(expected.to_string()));
        }
        eprintln!("Wayland US/FR/DE/ES, AltGr, Caps Lock and dead-key reset: {groups}");
        run("setxkbmap", &["-layout", "us", "-option", ""]);
        keyboard("xkb_variant", "neo");
        // Neo puts a nonprinting level selector on the US backslash key.
        text("backslash q", "x");
        keyboard("xkb_variant", "basic");
        keyboard("xkb_layout", "fr");
        text("q", "a");
        run("xdotool", &["key", "ctrl+a"]);
        for key in [
            Key::Modifier { modifier: "ctrl", pressed: true },
            Key::Command(Chord::named("ctrl+a")),
            Key::SelectAll,
            Key::Modifier { modifier: "ctrl", pressed: false },
        ] {
            assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::Key(key));
        }
        keyboard("xkb_layout", "us");
        text("q", "q");
        keyboard("xkb_variant", "intl");
        keyboard("xkb_options", "compose:menu");
        text("apostrophe e", "é");
        text("Menu o e", "œ");
        text("apostrophe Escape e", "e");
        run("xdotool", &["key", "apostrophe"]);
        keyboard("xkb_variant", "basic");
        text("e", "e");
        // The other output has no client. Only the press reaches this surface.
        run("xdotool", &["keydown", "Shift_L"]);
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), modifier("shift", true));
        run("swaymsg", &["focus", "output", "X11-1"]);
        run("xdotool", &["keyup", "Shift_L"]);
        run("swaymsg", &["focus", "output", "HEADLESS-1"]);
        run("xdotool", &["key", "a"]);
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), modifier("shift", false));
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::Text("a".into()));

        keyboard("repeat_delay", "200");
        keyboard("repeat_rate", "10");
        run("xdotool", &["keydown", "b"]);
        let b = Input::Text("b".into());
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), b);
        assert_eq!(received.recv_timeout(Duration::from_secs(3)).expect("held b should repeat"), b);
        // Shift is not repeatable, so it cannot mask a missed release by
        // replacing b. Drain repeats that were already in flight before it.
        run("xdotool", &["keyup", "b", "keydown", "Shift_L"]);
        loop {
            let input = received.recv_timeout(TIMEOUT).unwrap();
            if input == modifier("shift", true) {
                break;
            }
            assert_eq!(input, b);
        }
        let quiet = || {
            assert_eq!(received.recv_timeout(Duration::from_millis(400)), Err(std::sync::mpsc::RecvTimeoutError::Timeout));
        };
        quiet();
        run("xdotool", &["keyup", "Shift_L"]);
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), modifier("shift", false));
        run("xdotool", &["keydown", "d"]);
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::Text("d".into()));
        run("swaymsg", &["focus", "output", "X11-1"]);
        run("xdotool", &["keyup", "d"]);
        run("swaymsg", &["focus", "output", "HEADLESS-1"]);
        // Wait for the client to process the focus round trip before timing silence.
        // Shift cannot replace a stuck repeat, and no intervening text is allowed.
        run("xdotool", &["key", "Shift_L"]);
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), modifier("shift", true));
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), modifier("shift", false));
        quiet();
        keyboard("repeat_rate", "0");
        run("xdotool", &["keydown", "e"]);
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::Text("e".into()));
        quiet();
        run("xdotool", &["keyup", "e"]);
    }
    run("xdotool", &["key", "Up"]);
    assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), Input::Key(Key::Up));
    let error = window.join().unwrap().unwrap_err();
    assert!(error.contains("end of companion script"), "{error}");
}
