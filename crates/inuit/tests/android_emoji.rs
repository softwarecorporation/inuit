#[test]
fn android_emoji_fallback_draws_a_colour_picture() {
    let path = std::env::var_os("NOTO_COLOR_EMOJI")
        .unwrap_or_else(|| "/system/fonts/NotoColorEmoji.ttf".into());
    let emoji = match std::fs::read(&path) {
        Ok(font) => font,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("Skipping Android emoji: NotoColorEmoji.ttf not installed");
            return;
        }
        Err(e) => panic!("Cannot read {path:?}: {e}"),
    };
    let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let glyph = inuit_text::Face::new(&emoji, 0, 400).unwrap().glyph('😀');
    assert_ne!(glyph, 0);
    host.add_fallback(emoji, 0).unwrap();
    let ir = r#"{"version":7,"root":[{"kind":"text","content":"ok 😀 ok"}]}"#;
    let frame = host.frame(ir.as_bytes(), b"{}", 300., 100., 2.).unwrap();
    let pictures = frame
        .records
        .iter()
        .filter(|r| r.operation() == inuit_scene::op::IMAGE)
        .count();
    let colour = inuit::software(&frame)
        .chunks_exact(4)
        .filter(|p| p[2].abs_diff(p[0]) > 40 && p[3] > 0)
        .count();
    eprintln!(
        "glyph {glyph}, images {}, pages {}, records {}, picture records {pictures}, coloured pixels {colour}",
        frame.images.len(),
        frame.pages.len(),
        frame.records.len()
    );
    assert_eq!(frame.images.len(), 1);
    assert_eq!(pictures, 1);
    assert!(
        frame.layout.nodes[1]
            .text
            .unwrap()
            .glyphs
            .iter()
            .any(|g| g.fallback == 1 && g.glyph == glyph)
    );
    assert!(colour > 0);
}
