//! Compare guest events with the callbacks of the same screen in a window.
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
    e.phase = 2;
    let r = send(&e, OK);
    assert_eq!(line(&r), r#"{"modifier":"shift","pressed":false,"type":"modifier"}"#);
    e.phase = 3;
    let r = send(&e, OK);
    assert_eq!((r.capture, r.effect, r.line_len, r.suppress_text), (3, 0, 0, 0));
    e = event(14, Some('К'), 32 | 128 | 256);
    e.capture = r.capture;
    for phase in [2, 3] {
        e.phase = phase;
        let r = send(&e, OK);
        assert_eq!((r.capture, r.effect, r.line_len), (3, 0, 0));
        assert_eq!(r.suppress_text, u32::from(phase == 3));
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
    e.usage = 4; // Logical Escape alone cancels.
    let r = send(&e, OK);
    assert_eq!((r.capture, r.effect), (0, 4));
    e.focused = 4;
    let r = send(&e, OK);
    assert_eq!((r.capture, r.effect), (0, 1));
    e = event(41, Some('x'), 0);
    e.capture = 3;
    assert_eq!(send(&e, OK).effect, 4); // Physical Escape on the keyboard page.
    e.usage_page = 8;
    assert_eq!(send(&e, OK).effect, 3);
    e.phase = 2;
    e.focused = 0;
    assert_eq!(send(&e, OK).capture, 0);
}

#[test]
fn visual_arrows_select_whole_graphemes_but_backspace_stays_logical() {
    for (text, start, end, right_to_left) in [
        ("e\u{301}x", 0, 3, false),
        ("👍🏽x", 0, 8, false),
        ("🇨🇦x", 0, 8, false),
        ("👨‍👩‍👧‍👦x", 0, 25, false),
        (" بِت", 1, 5, true),
        ("1שׁת", 1, 5, true),
    ] {
        let mut out = [0; 32];
        let (forward, backward) = if right_to_left { (80, 79) } else { (79, 80) };
        let mut press = |usage, mods, caret, anchor| {
            let mut e = event(usage, None, mods);
            e.text = text.as_ptr();
            e.text_len = text.len() as u32;
            e.out = out.as_mut_ptr();
            e.out_len = out.len() as u32;
            e.caret = caret;
            e.anchor = anchor;
            send(&e, OK)
        };
        let r = press(forward, 2, start, start);
        assert_eq!((r.op, r.caret, r.anchor), (edit::MOVE_FORWARD, end, start), "{text}");
        let r = press(backward, 0, end, end);
        assert_eq!((r.op, r.caret, r.anchor), (edit::MOVE_BACKWARD, start, start), "{text}");
        let r = press(79, 8, start, start);
        assert_eq!((r.op, r.caret), (edit::MOVE_TO_END, text.len() as u32), "{text}");
        let r = press(42, 0, end, end);
        assert_eq!((r.caret, r.anchor), (start, start), "{text}");
        let expected = format!("{}{}", &text[..start as usize], &text[end as usize..]);
        assert_eq!(&out[..r.needed as usize], expected.as_bytes(), "{text}");
    }
}

#[test]
fn grapheme_selection_and_deletion_match_the_host() {
    use inuit::{Fields, Host};
    use inuit_core::edit::Move;
    use inuit_window::{Input, Key};

    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let screen = include_bytes!("../../../examples/dark-field/Search.v7.json");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ltr = "e\u{301}👩‍👧!";
    let rtl = "שׁ👩‍👧ב";
    let movement = |to, extend| Key::Move { to, extend };
    for (text, usage, key, caret, anchor, expected, end, base) in [
        // Both ends snap to the start of the joined emoji.
        (ltr, 76, Key::Delete, 7, 3, "e\u{301}!", 3, 3),
        (ltr, 42, Key::Backspace, 3, 7, "👩‍👧!", 0, 0),
        // Left advances in RTL, but Home and End still use logical byte order.
        (rtl, 80, movement(Move::Backward, true), 4, 0, rtl, 15, 0),
        (rtl, 79, movement(Move::Forward, true), 15, 17, rtl, 4, 17),
        (rtl, 42, Key::Backspace, 15, 4, "שׁב", 4, 4),
        (rtl, 76, Key::Delete, 4, 15, "שׁב", 4, 4),
        (rtl, 74, movement(Move::Start, true), 15, 4, rtl, 0, 4),
        (rtl, 77, movement(Move::End, true), 4, 15, rtl, 17, 15),
        (rtl, 74, movement(Move::Start, false), 15, 4, rtl, 0, 0),
        (rtl, 77, movement(Move::End, false), 4, 15, rtl, 17, 17),
    ] {
        let context = format!(r#"{{"query":"{text}"}}"#);
        let frame = host.frame(screen, context.as_bytes(), 300., 80., 1.).unwrap();
        let units = |byte: u32| text[..byte as usize].encode_utf16().count();
        let mut fields = Fields::new();
        fields.focus_key(&frame, "search").unwrap();
        fields.apply(&Input::Select { caret: units(caret), anchor: units(anchor) }).unwrap();
        let shift = matches!(key, Key::Move { extend: true, .. });
        fields.apply(&Input::Key(key)).unwrap();
        let field = fields.field().unwrap();
        assert_eq!((field.text.as_str(), field.caret, field.anchor), (expected, units(end), units(base)));

        let mut out = [0; 32];
        let mut e = event(usage, None, if shift { 2 } else { 0 });
        e.text = text.as_ptr();
        e.text_len = text.len() as u32;
        e.caret = caret;
        e.anchor = anchor;
        e.out = out.as_mut_ptr();
        e.out_len = out.len() as u32;
        let report = send(&e, OK);
        assert_eq!((report.effect, report.caret, report.anchor), (2, end, base), "HID {usage}");
        assert_eq!(&out[..report.needed as usize], field.text.as_bytes());
    }
}

#[test]
fn multiline_keys_use_rows_from_the_guest_screen() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"notes","multiline":true}]}"#;
    let data = br#"{"notes":"abc\nabc"}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut scratch = vec![0; 256 * 1024];
    let screen = RenderRequest {
        view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: data.as_ptr(), context_len: data.len() as u32,
        width: 240., height: 100., scale: 1., font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32, pixels: std::ptr::null_mut(), stride: 0,
    };
    for (usage, at, caret, anchor, expected) in [(82, 6, 2, 6, "abc\nabc"), (81, 2, 6, 2, "abc\nabc"), (40, 2, 3, 3, "ab\nc\nabc")] {
        let mut output = [0; 8];
        let e = MultilineKeyRequest { screen: &screen, key: KeyRequest {
            version: 2, size: size_of::<MultilineKeyRequest>() as u32, focused: 1,
            text: b"abc\nabc".as_ptr(), text_len: 7, caret: at, anchor: at,
            out: output.as_mut_ptr(), out_len: 8, ..event(usage, None, 2)
        }};
        let mut report = MaybeUninit::uninit();
        // SAFETY: pass the whole v2 allocation through its prefix. All buffers are disjoint.
        let result = unsafe { inuit_key((&raw const e).cast(), report.as_mut_ptr()) };
        assert_eq!(result, OK);
        let r = unsafe { report.assume_init() };
        assert_eq!((r.caret, r.anchor, r.line_len, r.effect), (caret, anchor, 0, 2));
        assert_eq!(&output[..r.needed as usize], expected.as_bytes());
    }
}

#[test]
fn vertical_arrows_keep_an_overwide_letter_with_its_accent() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"notes","multiline":true,
        "style":{"fontSize":20,"width":11,"height":100,"padding":0}}]}"#;
    let text = "q\u{301}x";
    let data = br#"{"notes":"q\u0301x"}"#;
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let mut scratch = vec![0; 256 * 1024];
    let screen = RenderRequest {
        view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: data.as_ptr(), context_len: data.len() as u32,
        width: 11., height: 100., scale: 1., font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32, pixels: std::ptr::null_mut(), stride: 0,
    };
    for (usage, from, to) in [(81, 0, 3), (82, 3, 0)] {
        let mut output = [0; 4];
        let e = MultilineKeyRequest { screen: &screen, key: KeyRequest {
            version: 2, size: size_of::<MultilineKeyRequest>() as u32, focused: 1,
            text: text.as_ptr(), text_len: text.len() as u32, caret: from, anchor: from,
            out: output.as_mut_ptr(), out_len: 4, ..event(usage, None, 0)
        }};
        let mut report = MaybeUninit::uninit();
        // SAFETY: pass the complete v2 request with disjoint buffers.
        assert_eq!(unsafe { inuit_key((&raw const e).cast(), report.as_mut_ptr()) }, OK);
        let r = unsafe { report.assume_init() };
        assert_eq!((r.caret, r.anchor), (to, to));
    }
}

#[test]
fn secure_rows_move_by_bullets_but_report_source_bytes() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"notes","multiline":true,"secure":true,"style":{"width":2,"height":100}}]}"#;
    let data = r#"{"notes":"😀ab"}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut scratch = vec![0; 256 * 1024];
    let screen = RenderRequest {
        view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: data.as_ptr(), context_len: data.len() as u32,
        width: 240., height: 100., scale: 1., font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32, pixels: std::ptr::null_mut(), stride: 0,
    };
    // One bullet per row. The first two rows both represent the smiley.
    for (source, usage, at, target) in [("😀ab", 82, 5, Some(4)), ("😀ab", 82, 4, Some(0)),
        ("😀ab", 81, 4, Some(5)), ("😀ac", 82, 5, None), ("••••", 82, 3, None)] {
        let mut output = [0; 16];
        let e = MultilineKeyRequest { screen: &screen, key: KeyRequest {
            version: 2, size: size_of::<MultilineKeyRequest>() as u32, focused: 1,
            text: source.as_ptr(), text_len: source.len() as u32, caret: at, anchor: at,
            out: output.as_mut_ptr(), out_len: 16, ..event(usage, None, 2)
        }};
        let mut report = MaybeUninit::uninit();
        // SAFETY: the request has the entire v2 tail and disjoint buffers.
        let result = unsafe { inuit_key((&raw const e).cast(), report.as_mut_ptr()) };
        let Some(caret) = target else { assert_eq!(result, INVALID); continue };
        assert_eq!(result, OK);
        let r = unsafe { report.assume_init() };
        assert_eq!((r.caret, r.anchor), (caret, at));
        assert_eq!(&output[..r.needed as usize], source.as_bytes());
    }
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
