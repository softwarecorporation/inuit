use inuit::Host;
use inuit_text::Face;

const MONO: &[u8] = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");

#[test]
fn aligned_baselines_snap_the_block_once_and_keep_fractional_line_steps() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"padding":8.25},"children":[
        {"kind":"text","content":"H\nH\nH","style":{"fontSize":17,"lineHeight":1.618034}}
    ]}]}"#;
    let mut host = Host::new(MONO.to_vec(), 0).unwrap();
    let face = Face::new(MONO, 0, 400).unwrap();
    for (scale, plain, aligned) in [(1., [28, 56, 83], [27, 55, 82]), (1.5, [42, 83, 125], [41, 82, 124])] {
        let mut buf = [0; 8192];
        let mut scratch = inuit_core::scratch::Scratch::new(&mut buf);
        let top = inuit_text::raster::outline(&face, face.glyph('H'), 17. * scale, &mut scratch).unwrap().top;
        let positions = |host: &mut Host| {
            let frame = host.frame(ir, b"{}", 120., 120., scale).unwrap();
            let mut ys: Vec<_> = frame.records.iter().filter(|r| r.operation() == inuit_scene::op::BLIT)
                .map(|r| r.rect[1] as i32 - top).collect();
            ys.sort_unstable();
            ys
        };
        assert_eq!(positions(&mut host), plain);
        let mut snapped = Host::new(MONO.to_vec(), 0).unwrap().with_aligned_baselines();
        assert_eq!(positions(&mut snapped), aligned);
        assert_eq!(positions(&mut snapped), aligned);
    }
}

// At 12 points, five Geist Mono glyphs fit in 39 points but six do not.
fn template(classes: &str, text: &str) -> String {
    let source = format!("vstack\n  span text-[12px] w-[39px] {classes}\n    \"{text}\"\n");
    inuit_crepus::lower_for_inuit(&source).unwrap()
}

#[test]
fn leading_sets_both_baseline_distance_and_measured_height() {
    let mut host = Host::new(MONO.to_vec(), 0).unwrap();
    for (class, points) in [("leading-4", 16.), ("leading-tight", 15.), ("leading-[19px]", 19.), ("leading-[1.5]", 18.)] {
        let ir = template(class, "abcdefghij");
        for scale in [1., 2.] {
            let frame = host.frame(ir.as_bytes(), b"{}", 100., 100., scale).unwrap();
            let node = frame.layout.nodes.iter().find(|n| n.text.is_some()).unwrap();
            let text = node.text.unwrap();
            assert_eq!(text.lines, 2, "{class}");
            let step = text.glyphs[5].baseline - text.glyphs[0].baseline;
            assert!((step - points * scale).abs() < 0.01, "{class} at {scale}x: {step}");
            assert_eq!(text.height, 2. * points * scale, "{class}");
            assert_eq!(node.rect.h, text.height, "{class}");
        }
    }
}

#[test]
fn data_styles_resolve_after_inheritance_and_truncate_wins_over_clamp() {
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"lineHeight":1.5},
        "children":[{"kind":"text","content":"abc\ndef\nghi","style":{"fontSize":12,"lineClamp":2}},
                    {"kind":"text","content":"abc\ndef","style":{"fontSize":12,"lineHeight":16,"lineClamp":3,"textOverflow":"truncate"}}]}]}"#;
    let mut host = Host::new(MONO.to_vec(), 0).unwrap();
    let frame = host.frame(ir, b"{}", 100., 100., 2.).unwrap();
    let texts: Vec<_> = frame.layout.nodes.iter().filter_map(|n| n.text).collect();
    assert_eq!((texts[0].lines, texts[0].height), (2, 72.));
    assert_eq!((texts[1].lines, texts[1].height), (1, 32.));
    let face = Face::new(MONO, 0, 400).unwrap();
    for text in texts {
        assert_eq!(text.glyphs.last().unwrap().glyph, face.glyph('…'));
    }
}

#[test]
fn only_overflowing_text_ends_in_an_ellipsis_on_the_last_allowed_line() {
    let mut host = Host::new(MONO.to_vec(), 0).unwrap();
    let face = Face::new(MONO, 0, 400).unwrap();
    for (class, lines, fitting, clipped) in [
        ("truncate", 1, "abcde", "abcd…"),
        ("line-clamp-1", 1, "abcde", "abcd…"),
        ("line-clamp-2", 2, "abcdefghij", "abcdefghi…"),
    ] {
        for (input, expected) in [("abcdefghijklmnopqrstuvwxyz", clipped), (fitting, fitting)] {
            let ir = template(&format!("leading-4 {class}"), input);
            let frame = host.frame(ir.as_bytes(), b"{}", 100., 100., 1.).unwrap();
            let node = frame.layout.nodes.iter().find(|n| n.text.is_some()).unwrap();
            let text = node.text.unwrap();
            assert_eq!(text.lines, lines, "{class}: {input}");
            assert_eq!(text.height, 16. * lines as f32, "{class}: {input}");
            assert_eq!(node.rect.h, text.height, "{class}: {input}");
            assert!(text.width <= 39., "{class}: {input}");
            let glyphs: Vec<_> = text.glyphs.iter().map(|g| g.glyph).collect();
            let wanted: Vec<_> = expected.chars().map(|c| face.glyph(c)).collect();
            assert_eq!(glyphs, wanted, "{class}: {input}");
        }
    }
}
