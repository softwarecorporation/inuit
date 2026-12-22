use inuit_core::{read_view_ir, scratch::Scratch};
use inuit_layout::layout;
use inuit_text::{Face, SingleFace, layout_styled};

#[test]
#[ignore = "requires DejaVu Sans with Hebrew positioning tables"]
fn hebrew_marks_follow_host_ink() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let data = std::fs::read(path).expect("read DejaVu Sans");
    let face = Face::new(&data, 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s",
        "style":{"width":256,"height":40,"padding":0,"fontSize":20,"letterSpacing":1.5}}]}"#;
    for text in [
        "אַב", "בּ", "א\u{301}", "12שָׁב  ",
        "בַּג", "בַּג", // Two anchors on the letter, in either input order.
        "שָׁ", "שָׁ", "שָּׁ", // The shin dot is itself a GDEF base.
        "ב\u{301}ַ", "ב\u{5b7}\u{5b0}\u{5bd}",
    ] {
        let mut bytes = vec![0; 64 * 1024];
        let scratch = &mut Scratch::new(&mut bytes);
        let values = format!(r#"{{"s":"{text}"}}"#);
        let screen = read_view_ir(ir, Some(values.as_bytes()), 1., scratch).unwrap();
        let field = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let host = layout_styled(&face, &[], text, &screen.nodes[1].style, f32::INFINITY, scratch).unwrap();
        let plain = field.text.unwrap();
        assert!((plain.width - host.width).abs() < 0.001, "{text}");
        assert_eq!(plain.glyphs.len(), host.glyphs.len());
        for (actual, expected) in plain.glyphs.iter().zip(host.glyphs) {
            assert!((actual.x - expected.x).abs() < 0.001, "{text}: {actual:?} vs {expected:?}");
            assert_eq!((actual.glyph, actual.baseline), (expected.glyph, expected.baseline), "{text}");
        }
    }

    // Mixed-script fields still draw the source run, including the plain pen offset.
    let mut bytes = vec![0; 64 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(r#"{"s":"בּa"}"#.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    assert!(field.cells().is_empty());
    let [bet, dot, latin] = field.text.unwrap().glyphs else { panic!("expected three glyphs") };
    assert_eq!((bet.glyph, dot.glyph, latin.glyph), (face.glyph('ב'), face.glyph('\u{5bc}'), face.glyph('a')));
    assert_eq!(dot.x, face.advance(bet.glyph) * 20.);

    // A label can give each mark its own colour, so it still needs source order.
    let label = r#"{"version":7,"root":[{"kind":"text","content":"שָׁ"}]}"#;
    let screen = read_view_ir(label.as_bytes(), None, 1., scratch).unwrap();
    let label = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    assert!(label.text.unwrap().glyphs.iter().map(|g| g.glyph).eq("שָׁ".chars().map(|c| face.glyph(c))));
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn mixed_field_clicks_match_shaped_stops() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let data = std::fs::read(path).unwrap();
    let face = Face::new(&data, 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"fontSize":20,"letterSpacing":1.5}}]}"#;
    for text in ["אב fi", "fi אב", "AV אבג", "א fly"] {
        let values = serde_json::json!({"s":text}).to_string();
        let mut bytes = vec![0; 64 * 1024];
        let mem = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir, Some(values.as_bytes()), 1., mem).unwrap();
        let field = layout(&screen, 256., 40., &mut SingleFace(&face), mem).unwrap().nodes[1];
        let runs = inuit_text::shape(&face, &[], text, 20.);
        for stop in inuit_text::shaping::stops_spaced(text, &runs, 1.5) {
            let (x, _) = inuit_layout::field_position(text, field.cells(), 40., stop.byte);
            assert!((x - stop.x).abs() < 0.001, "{text}: {stop:?} vs {x}");
            assert_eq!(inuit_layout::field_hit(text, field.cells(), 40., stop.x, 0.), stop.byte);
        }
    }
}

#[test]
#[ignore = "requires DejaVu Sans with Hebrew positioning tables"]
fn marked_field_fits_one_cell_per_grapheme() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let data = std::fs::read(path).expect("read DejaVu Sans");
    let face = Face::new(&data, 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s"}]}"#;
    let values = format!(r#"{{"s":"{}"}}"#, "שָׁ".repeat(1024));
    let mut bytes = vec![0; 512 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(values.as_bytes()), 1., scratch).unwrap();
    let start = scratch.used();
    let field = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    assert_eq!(field.cells().len(), 1024);
    assert_eq!(field.text.unwrap().glyphs.len(), 3072);
    let used = scratch.used() - start;
    eprintln!("marked field layout: {used} bytes");
    assert!(used <= 224 * 1024);
}
