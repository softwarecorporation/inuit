//! The C interface on a whole screen, with the font of the machine the tests
//! run on. The tests do nothing where the font is not installed.

use inuit_abi::{inuit_render, RenderReport, RenderRequest, OK};

const KEYCAP: &str = include_str!("../../../examples/keycap/keycap.v7.json");

fn arial() -> Option<Vec<u8>> {
    std::fs::read("/System/Library/Fonts/Supplemental/Arial.ttf").ok()
}

/// Draws the keycap through the C interface and gives the report and the pixels.
fn draw(selected: bool, scratch_len: usize) -> (u32, RenderReport, Vec<u8>) {
    let font = arial().unwrap();
    let context = format!(r#"{{"selected":{selected},"title":"Ctrl"}}"#);
    let mut scratch = vec![0u8; scratch_len];
    let mut pixels = vec![0u8; 64 * 24 * 4];
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let request = RenderRequest {
        view_ir: KEYCAP.as_ptr(),
        view_ir_len: KEYCAP.len() as u32,
        context: context.as_ptr(),
        context_len: context.len() as u32,
        width: 64.0,
        height: 24.0,
        scale: 1.0,
        font: font.as_ptr(),
        font_len: font.len() as u32,
        font_index: 0,
        scratch: scratch.as_mut_ptr(),
        scratch_len: scratch_len as u32,
        pixels: pixels.as_mut_ptr(),
        stride: 64 * 4,
    };
    // SAFETY: every buffer is alive and as long as its length says.
    let code = unsafe { inuit_render(&request, &mut report) };
    (code, report, pixels)
}

#[test]
fn the_keycap_is_drawn_through_the_c_interface() {
    if arial().is_none() {
        return;
    }
    for (selected, background) in [(true, [0xe7u8, 0xe4, 0xe4]), (false, [0x47u8, 0x41, 0x41])] {
        let (code, report, pixels) = draw(selected, 512 * 1024);
        assert_eq!((code, report.code, report.warnings), (OK, OK, 0));
        assert_eq!(report.records, 6, "the screen, the keycap and four glyphs");
        let at = (12 * 64 + 4) * 4;
        assert_eq!(&pixels[at..at + 3], &background, "the plain background");
    }
}

#[test]
fn a_small_arena_is_reported_not_crashed() {
    if arial().is_none() {
        return;
    }
    let (code, report, _) = draw(true, 64);
    assert_eq!(code, inuit_abi::NO_ROOM);
    assert!(report.needed > 64, "{}", report.needed);
}

#[test]
fn a_null_pointer_is_refused() {
    let font = arial().unwrap();
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let request = RenderRequest {
        view_ir: std::ptr::null(),
        view_ir_len: 10,
        context: std::ptr::null(),
        context_len: 0,
        width: 64.0,
        height: 24.0,
        scale: 1.0,
        font: font.as_ptr(),
        font_len: font.len() as u32,
        font_index: 0,
        scratch: std::ptr::null_mut(),
        scratch_len: 0,
        pixels: std::ptr::null_mut(),
        stride: 0,
    };
    // SAFETY: the null pointers are what is being tested, and the function
    // must refuse them before it follows any.
    assert_eq!(unsafe { inuit_render(&request, &mut report) }, inuit_abi::INVALID);
}
