use inuit::{Host, software};
use inuit_scene::op;

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../inuit-text/tests/fixtures/colour/colr.ttf"),
    include_bytes!("../../inuit-text/tests/fixtures/colour/cbdt.ttf"),
    include_bytes!("../../inuit-text/tests/fixtures/colour/svg.ttf"),
    include_bytes!("../../inuit-text/tests/fixtures/colour/sbix.ttf"),
];

#[test]
fn colour_glyph_pages_share_opacity_without_tinting_the_atlas() {
    let mut host = Host::new(FONTS[0].to_vec(), 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit(concat!(
        "p text-[64px]\n",
        "  span text-[#ff000080] \"\u{e001}\"\n",
        "  span text-[#0000ff01] \"\u{e001}\"\n",
        "  span text-[#00ff0080] \"\u{e001}\"\n",
        "  span text-[#000000ff] \"\u{e001}\"\n",
    )).unwrap();
    for _ in 0..2 {
        let frame = host.frame(ir.as_bytes(), b"{}", 256., 96., 1.).unwrap();
        let pages: Vec<_> = frame.records.iter().filter(|r| r.operation() == op::IMAGE).map(|r| r.extra).collect();
        assert_eq!(pages, [0, 1, 0, 2]);
        assert_eq!(frame.images.len(), 3);
        for (page, alpha) in frame.images.iter().zip([128, 1, 255]) {
            assert_eq!(&page.pixels[..4], &[255, 0, 0, alpha]);
            assert_eq!(&page.pixels[128..132], &[0, 0, 255, alpha]);
        }
        let pixels = software(&frame);
        for (x, white) in [(16, 127), (80, 254), (144, 127), (208, 0)] {
            let i = (256 * 40 + x) * 4;
            assert_eq!(&pixels[i..i + 3], &[white, white, 255]);
        }
        #[cfg(target_os = "macos")]
        if let Some(metal) = metal_pixels(&frame) {
            // The display target's fourth byte is unused, unlike RGBA picture pages.
            assert_eq!(pixels.len(), metal.len());
            for (cpu, gpu) in pixels.chunks_exact(4).zip(metal.chunks_exact(4)) {
                assert_eq!(&cpu[..3], &gpu[..3]);
            }
        }
    }
}

#[test]
fn four_colour_formats_share_the_same_baseline_and_advance() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    for font in FONTS {
        host.add_fallback(font.to_vec(), 0).unwrap();
    }
    let ir = inuit_crepus::lower_for_inuit(
        "span text-[64px] text-[#00ff00] \"\u{e001}\u{e002}\u{e003}\u{e004}\"\n",
    )
    .unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 256., 96., 1.).unwrap();
    assert_eq!(frame.images.len(), 4);
    let layout = frame.layout.nodes[1];
    let line = layout.text.unwrap();
    assert_eq!(line.width, 256.);
    let baseline = (layout.text_origin.1 + line.glyphs[0].baseline).round();
    let images: Vec<_> = frame
        .records
        .iter()
        .filter(|r| r.operation() == op::IMAGE)
        .collect();
    assert_eq!(images.len(), 4);
    for (i, r) in images.iter().enumerate() {
        assert_eq!(line.glyphs[i].fallback, i as u16 + 1);
        assert_eq!(r.rect, [i as f32 * 64., baseline - 64., 64., 64.]);
    }
    let pixels = software(&frame);
    for (i, p) in pixels.chunks_exact(4).enumerate() {
        let (x, y) = (i % 256, i / 256);
        if (baseline as usize - 64..baseline as usize).contains(&y) {
            // The picture pages hold RGBA, both painters return BGRA.
            let expected = if x % 64 < 32 {
                [0, 0, 255, 255]
            } else {
                [255, 0, 0, 255]
            };
            assert!(
                p.iter()
                    .zip(expected)
                    .all(|(c, e)| c.abs_diff(e) <= u8::from(x >= 192)),
                "{x},{y}: {p:?}"
            );
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(metal) = metal_pixels(&frame) {
        assert_eq!(pixels.len(), metal.len());
        let differences = pixels
            .chunks_exact(4)
            .zip(metal.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        eprintln!("Software vs Metal: {differences} of 24576 pixels differ");
        assert_eq!(differences, 0);
    }
}

#[cfg(target_os = "macos")]
fn metal_pixels(frame: &inuit::Frame<'_>) -> Option<Vec<u8>> {
    let Ok(renderer) = inuit_gpu::metal::Renderer::new() else {
        eprintln!("Skipping colour comparison: no Metal device");
        return None;
    };
    let source = inuit_gpu::Source {
        records: frame.records,
        masks: &frame.pages,
        pictures: &frame.images,
        marks: &frame.marks,
    };
    Some(renderer.render(&source, 256, 96).unwrap().pixels)
}
