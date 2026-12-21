//! Draws a screen in a thread whose stack has only as many bytes as it is
//! given, to find how much stack the functions need.
//!
//! ```text
//! cargo run --release -p inuit-abi --example stack -- <bytes> [levels] [controls]
//! ```
//!
//! With `controls`, only the two control queries run, `inuit_controls` and
//! `inuit_focus_next`.

use inuit_abi::{inuit_render, inuit_export_scene, RenderRequest, RenderReport, SceneExport};
use inuit_abi::{inuit_controls, inuit_focus_next, ControlExport, FocusReport};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let size: usize = args.first().map_or(262_144, |size| size.parse().expect("a number of bytes"));
    let levels: usize = args.get(1).map_or(0, |arg| arg.parse().expect("a number of levels"));
    let controls_only = args.get(2).is_some_and(|arg| arg == "controls");
    let (font, index) = match std::fs::read("examples/fonts/Geist-Regular.ttf") {
        Ok(bytes) => (bytes, 0),
        Err(_) => (std::fs::read("/System/Library/Fonts/Supplemental/Arial.ttf").expect("a font"), 0),
    };
    // A screen nested `levels` deep: that many stacks inside one another,
    // each holding a text.
    let mut nested = r#"{"kind":"text","content":"x"}"#.to_string();
    for _ in 0..levels {
        nested = format!(r#"{{"kind":"stack","axis":"column","style":{{"padding":1.0}},"children":[{nested}]}}"#);
    }
    let nested = format!(r#"{{"version":7,"root":[{nested}]}}"#);
    let screens: Vec<(String, String)> = if levels > 0 {
        vec![(nested, "{}".to_string())]
    } else {
        vec![
            (include_str!("../../../examples/controls/controls.v7.json").to_string(), "{}".to_string()),
            (std::fs::read_to_string("examples/companion/CompanionScreen.inui").map(|_| String::new()).unwrap_or_default(), String::new()),
            (std::fs::read_to_string("examples/scene/scene.v7.json").expect("the fixture"), std::fs::read_to_string("examples/scene/context.json").expect("its context")),
            (std::fs::read_to_string("examples/keycap/keycap.v7.json").expect("the keycap"), std::fs::read_to_string("examples/keycap/selected.json").expect("its context")),
        ]
        .into_iter()
        .filter(|(screen, _)| !screen.is_empty())
        .collect()
    };
    let handle = std::thread::Builder::new().stack_size(size).spawn(move || {
        for (screen, context) in screens {
            let mut scratch = vec![0u8; 1024 * 1024];
            let mut pixels = vec![0u8; 780 * 1688 * 4];
            let request = RenderRequest {
                view_ir: screen.as_ptr(),
                view_ir_len: screen.len() as u32,
                context: context.as_ptr(),
                context_len: context.len() as u32,
                width: 390.0,
                height: 844.0,
                scale: 2.0,
                font: font.as_ptr(),
                font_len: font.len() as u32,
                font_index: index,
                scratch: scratch.as_mut_ptr(),
                scratch_len: scratch.len() as u32,
                pixels: pixels.as_mut_ptr(),
                stride: 780 * 4,
            };
            let mut controls = ControlExport::default();
            let mut focus = FocusReport::default();
            // SAFETY: the buffers live across both calls. Only the count survives scratch reuse.
            unsafe {
                assert_eq!(inuit_controls(&request, &mut controls, 0), 0);
                assert_eq!(inuit_focus_next(&request, &mut focus, 0, 1, 0), 0);
            }
            if controls_only {
                println!("{} controls, last focus {}", controls.records, focus.id);
                continue;
            }
            let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
            // SAFETY: every buffer is alive and as long as its length says.
            let code = unsafe { inuit_render(&request, &mut report) };
            let mut export = SceneExport { size: 0, version: 0, code: 0, node: 0, needed: 0, width: 0, height: 0, scale: 0.0, records: 0, record_offset: 0, record_size: 0, masks: 0, pictures: 0, page_offset: 0, page_size: 0, used: 0, warnings: 0 };
            // SAFETY: every buffer is alive and as long as its length says.
            let exported = unsafe { inuit_export_scene(&request, &mut export) };
            assert_eq!((code, exported), (0, 0));
            println!("{:>9} bytes of working memory, {:>3} records, {:>2} pages", export.used, export.records, export.masks + export.pictures);
            let _ = core::mem::size_of::<inuit_text::Face>();
        }
    }).expect("the thread is made");
    handle.join().expect("the thread finished");
    println!("ok in {size} bytes; one face is {} bytes", core::mem::size_of::<inuit_text::Face>());
}
