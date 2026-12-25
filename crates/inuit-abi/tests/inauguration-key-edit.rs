//! Isolate the process-wide engine switch from other keyboard tests.
use inuit_abi::{KeyReport, KeyRequest, MultilineKeyRequest, OK, RenderRequest, inuit_key};
use inuit_inaug::{Way, choose};
use std::mem::MaybeUninit;

#[test]
fn key_edits_match_for_every_modifier_combination() {
    if inuit_inaug::key_edit(42, 0, false, false).is_none() { return; }
    assert!(inuit_inaug::key_input(4, 0, true, true, false).is_some());
    assert!(inuit_inaug::key_route(42, 0, false, false).is_some());
    let text = "שׁ👩‍👧!";
    for code in [0, 4, 39, 40, 42, 43, 44, 56, 58, 74, 76, 77, 79, 80, 81, 82] {
        for modifiers in 0..=0x7ff {
            for commit in ["", "€"] {
                let run = |way| {
                    choose(way);
                    let mut output = [0xa5; 32];
                    let event = KeyRequest {
                        size: size_of::<KeyRequest>() as u32, version: 1, phase: 1,
                        usage_page: 7, usage: code, kind: if code == 0 { 2 } else { 1 },
                        logical: if code == 0 { 'A' as u32 } else { code }, modifiers,
                        buffer: commit.as_ptr(), buffer_len: commit.len() as u32, commit_len: commit.len() as u32,
                        // Exercise both a caret and a selection collapsing at the emoji.
                        focused: 1, text: text.as_ptr(), text_len: text.len() as u32, caret: 4,
                        anchor: if matches!(code, 42 | 76) && !commit.is_empty() { 8 } else { 4 },
                        out: output.as_mut_ptr(), out_len: output.len() as u32, ..KeyRequest::default()
                    };
                    let mut report = MaybeUninit::<KeyReport>::uninit();
                    // SAFETY: the disjoint buffers outlive the call, which initializes the report.
                    let r = unsafe {
                        assert_eq!(inuit_key(&event, report.as_mut_ptr()), OK);
                        report.assume_init()
                    };
                    if matches!(code, 0 | 4 | 39 | 43 | 44 | 56 | 58)
                        && matches!(modifiers, 0 | 0x40 | 0x41 | 0x50 | 0x5 | 0x14 | 0x48 | 0xc0)
                    {
                        // AltGr (with either synthetic Ctrl) inserts; Ctrl+Left Alt
                        // and Meta+AltGr do not. Empty commits never insert.
                        let shortcut = matches!(modifiers, 0x5 | 0x14 | 0x48 | 0xc0);
                        let printable = !matches!(code, 43 | 58);
                        let inserts = printable && !shortcut && !commit.is_empty();
                        assert_eq!(r.suppress_text, u32::from(inserts || shortcut || !printable));
                        if inserts {
                            let expected = format!("{}€{}", &text[..4], &text[4..]);
                            assert_eq!((r.op, r.effect, r.handled), (inuit_abi::edit::INSERT, 2, 1));
                            assert_eq!(r.needed as usize, expected.len());
                            assert_eq!(&output[..r.needed as usize], expected.as_bytes());
                        } else {
                            assert_eq!((r.op, r.handled, r.needed), (0, 0, 0));
                            assert_eq!(output, [0xa5; 32]);
                        }
                    }
                    (r.op, r.effect, r.handled, r.suppress_text, r.caret, r.anchor, r.needed, r.line_len, r.line, output)
                };
                assert_eq!(run(Way::Rust), run(Way::Built), "{code} {modifiers:#x} {commit:?}");
            }
        }
    }

    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"notes","multiline":true}]}"#;
    let data = br#"{"notes":"abc\nabc"}"#;
    let text = "abc\nabc";
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut scratch = vec![0; 256 * 1024];
    let screen = RenderRequest {
        view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
        context: data.as_ptr(), context_len: data.len() as u32,
        width: 240., height: 100., scale: 1.,
        font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
        pixels: std::ptr::null_mut(), stride: 0,
    };
    // Keep shaped-row work bounded instead of rendering for all 2,048 masks.
    for code in [81, 82, 40, 88, 43, 41] {
        for modifiers in [0, 0x2, 0x20, 0x22, 0x1, 0x10, 0x4, 0x40,
            0x8, 0x80, 0x3, 0x12, 0x44, 0x88, 0x7ff] {
            for focused in [0, 1] {
                let run = |way| {
                    choose(way);
                    let mut output = [0xa5; 32];
                    let at = if code == 82 { 6 } else { 2 };
                    let event = MultilineKeyRequest { screen: &screen, key: KeyRequest {
                        size: size_of::<MultilineKeyRequest>() as u32, version: 2, phase: 1,
                        usage_page: 7, usage: code, kind: 1, logical: code, modifiers,
                        focused, text: text.as_ptr(), text_len: text.len() as u32,
                        caret: at, anchor: at, out: output.as_mut_ptr(), out_len: output.len() as u32,
                        ..KeyRequest::default()
                    }};
                    let mut report = MaybeUninit::<KeyReport>::uninit();
                    // SAFETY: the v2 tail and screen scratch are valid; all writable buffers
                    // are exclusive and disjoint, and each engine completes before the next.
                    let r = unsafe {
                        assert_eq!(inuit_key((&raw const event).cast(), report.as_mut_ptr()), OK);
                        report.assume_init()
                    };
                    let multiline = focused != 0 && modifiers & 0xdd == 0;
                    if multiline && matches!(code, 81 | 82) {
                        let target = if code == 82 { 2 } else { 6 };
                        let anchor = if modifiers & 0x22 != 0 { at } else { target };
                        assert_eq!((r.effect, r.handled, r.suppress_text, r.line_len), (2, 1, 1, 0));
                        assert_eq!((r.caret, r.anchor), (target, anchor));
                        assert_eq!(&output[..r.needed as usize], text.as_bytes());
                    } else if multiline && matches!(code, 40 | 88) {
                        assert_eq!((r.effect, r.handled, r.suppress_text, r.line_len), (2, 1, 1, 0));
                        assert_eq!((r.caret, r.anchor), (3, 3));
                        assert_eq!(&output[..r.needed as usize], b"ab\nc\nabc");
                    } else {
                        assert!(r.line_len > 0, "HID {code} should report a chord");
                        if focused == 0 || matches!(code, 43 | 41) {
                            assert_eq!((r.effect, r.handled, r.needed), (1, 0, 0));
                            assert_eq!(output, [0xa5; 32]);
                        }
                    }
                    (
                        (r.size, r.version, r.code, r.handled, r.effect, r.suppress_text, r.capture, r.op),
                        (r.needed, r.caret, r.anchor, r.line_len, r.line), output,
                    )
                };
                assert_eq!(run(Way::Rust), run(Way::Built), "v2 {code} {modifiers:#x} focused={focused}");
            }
        }
    }
}
