//! xvfb-run -a -s '-noreset' cargo test -p inuit-window --test x11 -- --ignored
#![cfg(target_os = "linux")]

use inuit_window::{Chord, Frames, Input, Key, Options, show};
use std::{process::Command, sync::mpsc, thread, time::Duration};

struct Probe(mpsc::Sender<Input>, mpsc::Receiver<()>);

impl Frames for Probe {
    fn frame(
        &mut self,
        _: f32,
        _: f32,
        _: f32,
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        for event in input {
            if !matches!(event, Input::Hover(Some(_))) {
                self.0.send(event.clone()).unwrap();
            }
            if *event == Input::Key(Key::Up) {
                self.1.recv_timeout(Duration::from_secs(10)).unwrap();
            }
            if *event == Input::Key(Key::Down) {
                return Err("end of script".into());
            }
        }
        draw(inuit_gpu::Source { records: &[], masks: &[], pictures: &[], marks: &[] });
        Ok(())
    }
}

#[test]
#[ignore = "changes the keyboard map on a private Xvfb display"]
fn composed_text_and_focus_loss() {
    assert!(std::env::var_os("WAYLAND_DISPLAY").is_none());
    let run = |cmd: &str| {
        let output = Command::new("timeout").arg("10").args(cmd.split_whitespace()).output().unwrap();
        assert!(output.status.success(), "{cmd}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    run("setxkbmap -layout us -variant intl -option compose:menu");
    let (tx, rx) = mpsc::channel();
    let (resume, paused) = mpsc::channel();
    let window =
        thread::spawn(move || show(Options { size: (64., 64.), title: "ComposeProbe".into() }, Box::new(Probe(tx, paused))));
    let id = run("xdotool search --sync --onlyvisible --name ComposeProbe");
    run(&format!("xdotool windowfocus {id} key dead_acute e Multi_key o e dead_acute Escape e"));
    run("xdotool key Multi_key o BackSpace a dead_acute shift+e dead_acute");
    // 1 is PointerRoot. The pointer is outside our 64×64 window.
    run(&format!("xdotool windowfocus 1 windowfocus {id} key e dead_acute ctrl+a e"));
    // Release Shift elsewhere. A pointer grab can still deliver motion and
    // button-up to the original window after focus moves away and back.
    run(&format!("xdotool keydown Shift_L windowfocus 1 keyup Shift_L windowfocus {id} key a"));
    // Both Shift keys represent one modifier. Their late releases after
    // refocus must not deliver a second logical release.
    run(&format!("xdotool keydown Shift_L keydown Shift_R mousemove --window {id} 12 20 mousedown 1"));
    run(&format!("xdotool windowfocus 0 windowfocus {id} keyup Shift_R keyup Shift_L"));
    run(&format!("xdotool mousemove --window {id} 13 21 mouseup 1 click 1 key b"));
    run("setxkbmap -layout us -variant basic");
    run("xdotool key apostrophe e Caps_Lock 24 Up");
    let mut events = Vec::new();
    let mut receive_through = |end| loop {
        events.push(rx.recv_timeout(Duration::from_secs(5)).unwrap());
        if events.last() == Some(&end) {
            break;
        }
    };
    receive_through(Input::Key(Key::Up));
    // Hold the frame until the remap and the AZERTY keys are already queued.
    run("setxkbmap -layout fr -variant basic");
    // Caps Lock stays on across the remap. US Q becomes AZERTY A, and
    // Shift reverses the case. Release the lock before testing AltGr.
    run("xdotool key --delay 0 24 shift+24 Caps_Lock 24 Up");
    resume.send(()).unwrap();
    receive_through(Input::Key(Key::Up));
    // Hold Menu (135) for French. Q (24) and 2 (11) change groups without
    // a remap. The French dead circumflex (34) must not follow us back to US.
    run("setxkbmap -layout us,fr,de,es -variant basic,basic,basic,basic -option grp:menu_switch -option lv3:ralt_switch");
    run("xdotool key 24 11 keydown 135 key 24 shift+24 11 shift+11 34 keyup 135 key 24 11");
    // AC10 (47) gives ; m ö ñ across the four groups. In French, Right
    // Alt (108) selects levels three and four of Q, not an Alt shortcut.
    run("xdotool key 47 keydown 135 key 47 keydown 108 key 24 shift+24 keyup 108 keyup 135");
    run("xdotool key odiaeresis shift+odiaeresis ntilde shift+ntilde 47 Down");
    resume.send(()).unwrap();
    receive_through(Input::Key(Key::Down));
    assert!(window.join().unwrap().unwrap_err().contains("end of script"));
    assert_eq!(
        events,
        [
            Input::Text("é".into()),
            Input::Text("œ".into()),
            Input::Text("e".into()),
            Input::Text("a".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Text("É".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Text("e".into()),
            Input::Key(Key::Modifier { modifier: "ctrl", pressed: true }),
            Input::Key(Key::Command(Chord::named("ctrl+a"))),
            Input::Key(Key::SelectAll),
            Input::Key(Key::Modifier { modifier: "ctrl", pressed: false }),
            Input::Text("e".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Text("a".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::PressDown(12., 20.),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Hover(None),
            Input::PressDown(13., 21.),
            Input::PressUp(13., 21.),
            Input::Text("b".into()),
            Input::Text("'".into()),
            Input::Text("e".into()),
            Input::Key(Key::Modifier { modifier: "caps-lock", pressed: true }),
            Input::Text("Q".into()),
            Input::Key(Key::Up),
            Input::Text("A".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Text("a".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Key(Key::Modifier { modifier: "caps-lock", pressed: false }),
            Input::Text("a".into()),
            Input::Key(Key::Up),
            Input::Text("q".into()),
            Input::Text("2".into()),
            Input::Text("a".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Text("A".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Text("é".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Text("2".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Text("q".into()),
            Input::Text("2".into()),
            Input::Text(";".into()),
            Input::Text("m".into()),
            Input::Text("æ".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Text("Æ".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Text("ö".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Text("Ö".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Text("ñ".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Text("Ñ".into()),
            Input::Key(Key::Modifier { modifier: "shift", pressed: false }),
            Input::Text(";".into()),
            Input::Key(Key::Down),
        ]
    );
}
