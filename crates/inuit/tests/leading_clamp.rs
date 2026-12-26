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

#[cfg(feature = "gpui-wrap")]
#[test]
fn gpui_breaks_the_shaped_paragraph_without_splitting_clusters() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap().with_aligned_baselines();
    let rows = |host: &mut Host, text: &str, width: f32, scale: f32| {
        let ir = serde_json::to_vec(&serde_json::json!({"version":7,"root":[
            {"kind":"text","content":text,"style":{"width":width,"fontSize":17,"lineHeight":1.618034}}
        ]})).unwrap();
        let frame = host.frame(&ir, b"{}", 120., 240., scale).unwrap();
        let laid = frame.layout.nodes.iter().find_map(|n| n.text).unwrap();
        let mut counts = vec![0; laid.lines as usize];
        let height = laid.height / laid.lines as f32;
        for glyph in laid.glyphs {
            counts[(glyph.baseline / height).floor() as usize] += 1;
        }
        counts
    };
    // Switching a warm host must discard replay and its cached line breaks.
    assert_eq!(rows(&mut host, "red blue green", 63.25, 1.), [7, 5]);
    let mut host = host.with_gpui_wrapping();
    for scale in [1., 1.25, 1.5, 2., 1.] {
        // GPUI 0.2.2, Linux: the space after blue overflows first. Kerning
        // between a and t lets the seventh letter fit in the long word.
        assert_eq!(rows(&mut host, "red blue green", 63.25, scale), [3, 4, 5]);
        assert_eq!(rows(&mut host, "red blue green", 67.5, scale), [7, 5]);
        assert_eq!(rows(&mut host, "internationally", 53.25, scale), [7, 7, 1]);
        assert_eq!(rows(&mut host, "A  B   C", 40., scale), [1, 2]);
        assert_eq!(rows(&mut host, "A\tBC", 43., scale), [3]);
        assert_eq!(rows(&mut host, "foo/bar/baz", 58.5, scale), [3, 4, 4]);
        // Linux shapes across a decimal point but not between the period
        // and backslash. A hyphen before '>' must not form Geist's arrow.
        assert_eq!(rows(&mut host, "m.\\b", 35.125, scale), [2, 2]);
        assert_eq!(rows(&mut host, ".1", 9., scale), [2]);
        assert_eq!(rows(&mut host, "->", 15., scale), [1, 1]);
        assert_eq!(rows(&mut host, "->", 17., scale), [2]);
        // U+0345 is alphabetic, but belongs to the hyphen's grapheme.
        assert_eq!(rows(&mut host, "-\u{345}>", 2., scale), [2, 1]);
        // The middle span uses UTF-8 clusters between two ASCII runs.
        assert_eq!(rows(&mut host, "A->B\u{301}/Z->W", 2., scale), [1, 1, 1, 2, 1, 1, 1, 1, 1]);
        assert_eq!(rows(&mut host, "A\n\nB\n", 2., scale), [1, 0, 1, 0]);
        assert_eq!(rows(&mut host, "A\r\nB", 2., scale), [1, 1]);
        assert_eq!(rows(&mut host, "B\u{301}B\u{301}", 2., scale), [2, 2]);
    }

    // A clamp uses Inuit's original ligature even beside the same label.
    let ir = br#"{"version":7,"root":[
        {"kind":"text","content":"->","style":{"fontSize":17}},
        {"kind":"text","content":"->","style":{"fontSize":17,"lineClamp":1}},
        {"kind":"text","content":"->","style":{"fontSize":17}}
    ]}"#;
    let frame = host.frame(ir, b"{}", 120., 240., 1.).unwrap();
    let counts: Vec<_> = frame.layout.nodes.iter().filter_map(|n| n.text.map(|t| t.glyphs.len())).collect();
    assert_eq!(counts, [2, 1, 2]);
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
