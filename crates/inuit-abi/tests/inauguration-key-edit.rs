//! Isolate the process-wide engine switch from other keyboard tests.
use inuit_abi::{KeyReport, KeyRequest, OK, inuit_key};
use inuit_inaug::{Way, choose};
use std::mem::MaybeUninit;

#[test]
fn key_edits_match_for_every_modifier_combination() {
    if inuit_inaug::key_edit(42, 0, false, false).is_none() { return; }
    let text = "שׁ👩‍👧!";
    for code in [0, 4, 40, 42, 44, 74, 76, 77, 79, 80, 81, 82] {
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
                        focused: 1, text: text.as_ptr(), text_len: text.len() as u32, caret: 4, anchor: 4,
                        out: output.as_mut_ptr(), out_len: output.len() as u32, ..KeyRequest::default()
                    };
                    let mut report = MaybeUninit::<KeyReport>::uninit();
                    // SAFETY: the disjoint buffers outlive the call, which initializes the report.
                    let r = unsafe {
                        assert_eq!(inuit_key(&event, report.as_mut_ptr()), OK);
                        report.assume_init()
                    };
                    (r.op, r.effect, r.handled, r.suppress_text, r.caret, r.anchor, r.needed, r.line_len, r.line, output)
                };
                assert_eq!(run(Way::Rust), run(Way::Built), "{code} {modifiers:#x} {commit:?}");
            }
        }
    }
}
