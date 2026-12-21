//! Run the same file with the window dependencies for live parity (see abi.md).
#![allow(unexpected_cfgs)]
use inuit_abi::*;
use std::mem::{MaybeUninit, offset_of};

fn event(usage: u32, scalar: Option<char>, modifiers: u32) -> KeyRequest {
    KeyRequest {
        size: size_of::<KeyRequest>() as u32,
        version: 1,
        phase: 1,
        usage_page: 7,
        usage,
        kind: if scalar.is_some() { 2 } else { 1 },
        logical: scalar.map_or(usage, u32::from),
        modifiers,
        focused: 3,
        ..KeyRequest::default()
    }
}

fn send(e: &KeyRequest, code: u32) -> KeyReport {
    let mut report = MaybeUninit::uninit();
    // SAFETY: all buffers belong to the test, and the call initializes the report even on error.
    unsafe {
        assert_eq!(inuit_key(e, report.as_mut_ptr()), code);
        let report = report.assume_init();
        assert_eq!((report.code, report.version, report.size), (code, 1, 176));
        report
    }
}

fn line(r: &KeyReport) -> &str {
    std::str::from_utf8(&r.line[..r.line_len as usize]).unwrap()
}

#[test]
fn layout_and_invalid_events() {
    assert_eq!(size_of::<KeyRequest>(), 96);
    assert_eq!(offset_of!(KeyRequest, buffer), 40);
    assert_eq!(offset_of!(KeyRequest, text), 72);
    assert_eq!(offset_of!(KeyReport, line), 48);
    let mut e = event(14, Some('k'), 0);
    for (size, version, phase, logical) in [
        (4, 1, 1, 75),
        (96, 2, 1, 75),
        (96, 1, 4, 75),
        (96, 1, 1, 0xd800),
    ] {
        e.size = size;
        e.version = version;
        e.phase = phase;
        e.logical = logical;
        send(&e, INVALID);
    }
    let mut e = event(14, Some('k'), 0);
    e.buffer = b"x\xff".as_ptr();
    e.buffer_len = 2;
    e.commit_len = 1;
    for offset in [1, 2, u32::MAX] {
        e.commit_offset = offset;
        send(&e, INVALID);
    }
    e.commit_offset = 0;
    assert_eq!(send(&e, NO_ROOM).needed, 1);
}

fn guest_lines() -> Vec<String> {
    let mut lines = vec![];
    let mut field = String::new();
    for (mut e, commit) in [
        (event(43, None, 2), ""),
        (event(44, None, 16), " "),
        (event(14, Some('K'), 32 | 8), "K"),
        (event(8, Some('e'), 64), "€"),
        (event(17, Some('n'), 0), "你好😀"),
    ] {
        let buffer = format!("!{commit}!");
        let mut out = [0xa5; 32];
        e.buffer = buffer.as_ptr();
        e.buffer_len = buffer.len() as u32;
        e.commit_offset = 1;
        e.commit_len = commit.len() as u32;
        e.text = field.as_ptr();
        e.text_len = field.len() as u32;
        e.caret = e.text_len;
        e.anchor = e.caret;
        e.out = out.as_mut_ptr();
        e.out_len = out.len() as u32;
        let r = send(&e, OK);
        assert_eq!(r.suppress_text, 1);
        if r.line_len != 0 {
            lines.push(line(&r).to_owned());
        }
        if r.effect == 2 {
            assert_eq!(
                (r.handled, r.op, r.caret, r.anchor),
                (1, edit::INSERT, r.needed, r.needed)
            );
            field = String::from_utf8(out[..r.needed as usize].to_vec()).unwrap();
            lines.push(format!(r#"{{"change":"{field}","type":"change"}}"#));
        } else {
            assert_eq!((r.handled, r.effect, out), (0, 1, [0xa5; 32]));
        }
    }
    lines
}

#[test]
fn shortcuts_altgr_and_multi_scalar_commit() {
    assert_eq!(
        guest_lines(),
        [
            r#"{"key":"shift+tab","physical":"shift+tab","type":"key"}"#,
            r#"{"key":"ctrl+space","physical":"ctrl+space","type":"key"}"#,
            r#"{"key":"shift+cmd+k","physical":"shift+cmd+k","type":"key"}"#,
            r#"{"key":"alt+e","physical":"alt+e","type":"key"}"#,
            r#"{"change":"€","type":"change"}"#,
            r#"{"change":"€你好😀","type":"change"}"#,
        ]
    );
}

#[test]
fn capture_is_one_down_in_the_same_field() {
    let mut e = event(229, None, 32);
    e.capture = 3;
    let r = send(&e, OK);
    assert_eq!(
        line(&r),
        r#"{"modifier":"shift","pressed":true,"type":"modifier"}"#
    );
    assert_eq!(r.capture, 3);
    e = event(14, Some('К'), 32 | 128 | 256);
    e.capture = r.capture;
    for phase in [2, 3] {
        e.phase = phase;
        let r = send(&e, OK);
        assert_eq!((r.capture, r.effect, r.line_len), (3, 0, 0));
    }
    e.phase = 1;
    let r = send(&e, OK);
    assert_eq!(
        (r.capture, r.handled, r.effect, r.suppress_text),
        (0, 1, 3, 1)
    );
    assert_eq!(
        line(&r),
        r#"{"key":"shift+cmd+к","physical":"shift+cmd+k","type":"key"}"#
    );
    e = event(41, None, 0);
    e.capture = 3;
    let r = send(&e, OK);
    assert_eq!((r.capture, r.effect), (0, 4));
    e.focused = 4;
    let r = send(&e, OK);
    assert_eq!((r.capture, r.effect), (0, 1));
}

#[test]
fn shift_left_and_altgr_replace_a_scalar() {
    let mut out = [0; 12];
    let mut e = event(80, None, 2);
    e.text = "x中".as_ptr();
    e.text_len = 4;
    e.caret = 4;
    e.anchor = 4;
    e.out = out.as_mut_ptr();
    e.out_len = 12;
    let r = send(&e, OK);
    assert_eq!((r.op, r.caret, r.anchor), (edit::MOVE_BACKWARD, 1, 4));
    e.caret = r.caret;
    e.kind = 2;
    e.logical = 'q' as u32;
    e.usage = 20;
    e.modifiers = 1 | 64;
    e.buffer = b"@".as_ptr();
    e.buffer_len = 1;
    e.commit_len = 1;
    let r = send(&e, OK);
    assert_eq!(&out[..r.needed as usize], b"x@");
    e.caret = 2;
    send(&e, INVALID);
}

#[cfg(window_parity)]
#[test]
fn matches_window_callbacks_in_order() {
    use inuit::{Host, ScreenFrames};
    use inuit_window::{Chord, Frames, Input, Key};
    use std::{cell::RefCell, rc::Rc};
    let lines = Rc::new(RefCell::new(Vec::new()));
    let sink = lines.clone();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut window = ScreenFrames::new(
        Host::new(font.to_vec(), 0).unwrap(),
        include_str!("../../../examples/bar/bar.inui"),
        include_bytes!("../../../examples/bar/empty.json"),
    )
    .unwrap()
    .on_event(move |line| {
        let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
        if value["type"] == "change" {
            // The guest supplies its own routing and event IDs.
            for key in ["id", "path", "key"] {
                value.as_object_mut().unwrap().remove(key);
            }
        }
        sink.borrow_mut().push(value.to_string());
    });
    window.frame(620., 520., 1., &[], &mut |_| {}).unwrap();
    lines.take();
    window.handle().capture_next_key();
    let command = |name: &str, ctrl, alt, shift, cmd| {
        Input::Key(Key::Command(Chord::named(Key::chord(
            name, ctrl, alt, shift, cmd,
        ))))
    };
    window
        .frame(
            620.,
            520.,
            1.,
            &[
                Input::Key(Key::BackTab),
                command("space", true, false, false, false),
                command("K", false, false, true, true),
                command("e", false, true, false, false),
                Input::Text("€".into()),
                Input::Text("你好😀".into()),
            ],
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(lines.take(), guest_lines());
}

#[cfg(all(target_arch = "aarch64", target_os = "macos"))]
#[test]
fn flat_field_watermark() {
    let mut out = [0u8; 32];
    let mut stack = vec![0u128; 8192];
    for (mut e, commit) in [
        (event(43, None, 2), ""),
        (event(44, None, 1), ""),
        (event(14, Some('K'), 2 | 8), ""),
        (event(8, Some('e'), 64), "€"),
        (event(17, Some('n'), 0), "你好😀"),
        (event(225, None, 2), ""),
        (event(42, None, 0), ""),
        (event(80, None, 2), ""),
    ] {
        e.buffer = commit.as_ptr();
        e.buffer_len = commit.len() as u32;
        e.commit_len = e.buffer_len;
        e.text = "x中".as_ptr();
        e.text_len = 4;
        e.caret = 4;
        e.anchor = 4;
        e.out = out.as_mut_ptr();
        e.out_len = 32;
        let mut report = send(&e, OK);
        stack.fill(u128::from_ne_bytes([0xa5; 16]));
        let top = stack.as_mut_ptr_range().end;
        // SAFETY: 128 KiB of aligned stack, live disjoint buffers, no unwinding.
        // x20 survives the C call. Restore SP before Rust touches its frame.
        unsafe {
            core::arch::asm!(
                "mov x20, sp", "mov sp, x2", "bl {key}", "mov sp, x20",
                key = sym inuit_key, in("x0") &raw const e, in("x1") &raw mut report,
                in("x2") top, out("x20") _, clobber_abi("C"),
            );
        }
        assert_eq!(report.code, OK);
        let depth = stack.len() * 16
            - stack
                .iter()
                .flat_map(|word| word.to_ne_bytes())
                .position(|byte| byte != 0xa5)
                .unwrap();
        println!("inuit_key usage {}: {depth} bytes", e.usage);
    }
}
