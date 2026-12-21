//! Metal draws the same records as the processor, and the two pictures agree.

/// A file of the `examples` folder, wherever the workspace was built.
fn example(path: &str) -> String {
    let mut file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    file.push("../..");
    file.push(path);
    file.to_str().expect("the workspace path is text").to_string()
}

use inuit_gpu::{Renderer, Source, TOLERANCE};
use inuit_soft::{paint, Target};

/// The largest difference, and how many pixels differ by more than `limit`.
fn compare(metal: &[u8], processor: &[u8], limit: u8) -> (u8, usize) {
    let (mut largest, mut beyond) = (0u8, 0usize);
    for (one, other) in metal.chunks_exact(4).zip(processor.chunks_exact(4)) {
        let mut worst = 0u8;
        for channel in 0..3 {
            worst = worst.max(one[channel].abs_diff(other[channel]));
        }
        largest = largest.max(worst);
        if worst > limit {
            beyond += 1;
        }
    }
    (largest, beyond)
}

fn processor_picture(frame: &inuit::Frame<'_>) -> Vec<u8> {
    let width = frame.layout.width as usize;
    let height = frame.layout.height as usize;
    let mut pixels = vec![0u8; width * height * 4];
    paint(
        frame.records,
        &frame.pages,
        &frame.images,
        &mut Target { pixels: &mut pixels, stride: width * 4, width: width as u32, height: height as u32 },
    );
    pixels
}

#[test]
fn metal_and_the_processor_draw_the_keycap_alike() {
    let renderer = Renderer::new().unwrap();
    let (font, index) = inuit::system_font().unwrap();
    let mut host = inuit::Host::new(font, index).unwrap();
    let ir = std::fs::read_to_string(example("examples/keycap/keycap.v7.json")).unwrap();
    for context in [example("examples/keycap/selected.json"), example("examples/keycap/idle.json")] {
        let context = std::fs::read_to_string(context).unwrap();
        let context = context.as_str();
        let frame = host.frame(ir.as_bytes(), context.as_bytes(), 64.0, 24.0, 2.0).unwrap();
        let source = Source { records: frame.records, masks: &frame.pages, pictures: &frame.images, marks: &frame.marks };
        let metal = renderer.render(&source, 128, 48).unwrap();
        let processor = processor_picture(&frame);
        let (largest, beyond) = compare(&metal.pixels, &processor, TOLERANCE);
        assert_eq!(beyond, 0, "{largest} is the largest difference between Metal and the processor");
    }
}

#[test]
fn metal_and_the_processor_draw_the_companion_screen_alike() {
    let renderer = Renderer::new().unwrap();
    let (font, index) = inuit::system_font().unwrap();
    let mut host = inuit::Host::new(font, index).unwrap();
    host.set_folder(example("examples/companion"));
    let screen = std::fs::read_to_string(example("examples/companion/CompanionScreen.inui")).unwrap();
    let ir = inuit_crepus::lower_for_inuit(&screen).unwrap();
    let context = std::fs::read_to_string(example("examples/companion/context.json")).unwrap();
    let context = context.as_str();
    let frame = host.frame(ir.as_bytes(), context.as_bytes(), 390.0, 844.0, 2.0).unwrap();
    assert!(!frame.records.is_empty());
    let source = Source { records: frame.records, masks: &frame.pages, pictures: &frame.images, marks: &frame.marks };
    let metal = renderer.render(&source, 780, 1688).unwrap();
    let processor = processor_picture(&frame);
    let (largest, beyond) = compare(&metal.pixels, &processor, TOLERANCE);
    assert_eq!(beyond, 0, "{largest} is the largest difference between Metal and the processor");
}
