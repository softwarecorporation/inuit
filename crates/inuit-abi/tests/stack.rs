//! How much stack the functions need. A guest lends the stack out of its own,
//! so it must be small.
//!
//! The numbers in `docs/design/abi.md` come from a release build. This test is
//! a debug build, whose frames are larger: the deepest screen needs more than
//! 256 KiB here and no more than 512 KiB, where a release build needs 20 KiB.

use inuit_abi::{inuit_export_scene, inuit_render, RenderRequest, SceneExport};

/// Draws and exports screens in a thread whose stack has only as many bytes
/// as it is lent, and fails if that is too little.
#[test]
fn screens_are_drawn_and_exported_on_a_small_stack() {
    const LENT: usize = 512 * 1024;
    let font = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/fonts/Geist-Regular.ttf")).expect("the font of the tests");
    // A screen nested as deeply as the reader accepts: 22 stacks, each inside
    // the one before, with a text at the bottom.
    let mut nested = r#"{"kind":"text","content":"x"}"#.to_string();
    for _ in 0..22 {
        nested = format!(r#"{{"kind":"stack","axis":"column","style":{{"padding":1.0}},"children":[{nested}]}}"#);
    }
    let deep = format!(r#"{{"version":7,"root":[{nested}]}}"#);
    let fixture = include_str!("../../../examples/scene/scene.v7.json").to_string();
    let held = include_str!("../../../examples/scene/context.json").to_string();
    let keycap = include_str!("../../../examples/keycap/keycap.v7.json").to_string();
    let selected = include_str!("../../../examples/keycap/selected.json").to_string();
    let handle = std::thread::Builder::new().stack_size(LENT).spawn(move || {
        for (screen, context) in [(deep.as_str(), "{}"), (fixture.as_str(), held.as_str()), (keycap.as_str(), selected.as_str())] {
            let mut scratch = vec![0u8; 1024 * 1024];
            let mut pixels = vec![0u8; 160 * 140 * 4];
            let request = RenderRequest {
                view_ir: screen.as_ptr(),
                view_ir_len: screen.len() as u32,
                context: context.as_ptr(),
                context_len: context.len() as u32,
                width: 160.0,
                height: 140.0,
                scale: 1.0,
                font: font.as_ptr(),
                font_len: font.len() as u32,
                font_index: 0,
                scratch: scratch.as_mut_ptr(),
                scratch_len: scratch.len() as u32,
                pixels: pixels.as_mut_ptr(),
                stride: 160 * 4,
            };
            let mut report = inuit_abi::RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
            // SAFETY: every buffer is alive and as long as its length says.
            let code = unsafe { inuit_render(&request, &mut report) };
            let mut export = SceneExport {
                size: 0,
                version: 0,
                code: 0,
                node: 0,
                needed: 0,
                width: 0,
                height: 0,
                scale: 0.0,
                records: 0,
                record_offset: 0,
                record_size: 0,
                masks: 0,
                pictures: 0,
                page_offset: 0,
                page_size: 0,
                used: 0,
                warnings: 0,
            };
            // SAFETY: every buffer is alive and as long as its length says.
            let exported = unsafe { inuit_export_scene(&request, &mut export) };
            assert_eq!((code, exported), (inuit_abi::OK, inuit_abi::OK), "records {} used {}", report.records, export.used);
        }
    }).expect("the thread is made");
    handle.join().expect("the thread finished without overflowing its stack");
}
