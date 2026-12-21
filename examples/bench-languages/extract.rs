use inuit_core::scratch::Scratch;
use inuit_scene::{DrawRecord, ImageSource, op};
use inuit_text::{Atlas, Face, SingleFace};
use std::fs::write;

struct NoImages;
impl ImageSource for NoImages {
    fn image(&mut self, name: &str) -> Option<(u32, u32, u32)> {
        panic!("unexpected image {name}")
    }
}

fn main() {
    let source = include_str!("../companion/CompanionScreen.inui");
    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    let font = include_bytes!("../fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let mut arena = vec![0; 4 << 20];
    let scratch = &mut Scratch::new(&mut arena);
    let screen = inuit_core::read_view_ir(
        ir.as_bytes(),
        Some(include_bytes!("../companion/context.json")),
        2.,
        scratch,
    )
    .unwrap();
    let layout =
        inuit_layout::layout(&screen, 780., 1688., &mut SingleFace(&face), scratch).unwrap();
    assert_eq!(layout.nodes.len(), 37);
    let mut atlas = Atlas::new(font, 0, 256);
    let records = scratch.filled(1024, DrawRecord::fill([0.; 4], [0.; 4], 0)).unwrap();
    let n = inuit_scene::build(
        &screen,
        &layout,
        &mut atlas,
        &mut NoImages,
        scratch,
        records,
    )
    .unwrap();
    let records = &records[..n];
    let rects: Vec<_> = records.iter().filter(|r| r.op == op::RECT).collect();
    assert_eq!(rects.len(), 6);
    // DrawRecord is a padding-free C record of sixteen native 32-bit words.
    assert!(cfg!(target_endian = "little"));
    let bytes = unsafe { std::slice::from_raw_parts(records.as_ptr().cast::<u8>(), n * 64) };
    let masks: Vec<_> = atlas
        .pages()
        .iter()
        .flat_map(|p| p.data.iter().copied())
        .collect();
    write("companion.ir", &ir).unwrap();
    write("records.rs", format!("{rects:#?}\n")).unwrap();
    write("companion.records", bytes).unwrap();
    write("companion.masks", masks).unwrap();
    println!("{n} records, {} pages", atlas.pages().len());
}
