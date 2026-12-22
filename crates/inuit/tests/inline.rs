use inuit::Host;
use inuit_core::tree::Family;
use inuit_scene::{DrawRecord, op};
use inuit_text::Face;

const SANS: &[u8] = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
const MONO: &[u8] = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");

#[test]
fn nested_faces_share_baselines_and_selection_wraps_with_the_words() {
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/inline/paragraph.inui")).unwrap();
    let mut host = Host::new(SANS.to_vec(), 0).unwrap();
    host.set_mono_font(MONO.to_vec(), 0).unwrap();
    let data = br#"{"inuit":{"fields":{"route":{"caret":32,"anchor":5}}}}"#;
    let frame = host.frame(ir.as_bytes(), data, 580., 245., 1.).unwrap();
    let index = frame.screen.find("route").unwrap() as usize;
    let node = frame.screen.nodes[index];
    let laid = frame.layout.nodes[index];
    let text = laid.text.unwrap();
    assert_eq!(text.lines, 2);
    assert_eq!(node.inline.len(), 4);
    let bold = Face::new(SANS, 0, 700).unwrap();
    let regular = Face::new(SANS, 0, 400).unwrap();
    let mono = Face::new(MONO, 0, 700).unwrap();
    let first = bold.line_height() * 38.;
    assert!((text.height - first - regular.line_height() * 26.).abs() < 0.001);
    let cell = |byte| text.cells.iter().find(|c| c.start == byte).unwrap();
    let glyph = |byte| text.glyphs[cell(byte).glyph_end - 1];
    for byte in [0, 9, 21, 25] {
        assert!((glyph(byte).baseline - bold.ascent() * 38.).abs() < 0.001);
    }
    assert_eq!(node.inline[2].family, Family::Mono);
    assert_eq!(node.inline[2].font_weight, 700);
    assert!((cell(21).right - cell(21).left - mono.advance(mono.glyph('N')) * 26.).abs() < 0.001);
    assert_eq!(cell(30).left, 0.);
    let caret = laid.caret.unwrap();
    assert_eq!(caret.x, laid.text_origin.0 + glyph(32).x);
    assert!((caret.top - laid.text_origin.1 - first).abs() < 0.001);
    let blits: Vec<_> = frame.records.iter().filter(|r| r.operation() == op::BLIT).collect();
    for (byte, color) in [(0, 0x163c36ff), (9, 0xae422bff), (21, 0xae422bff), (25, 0x163c36ff)] {
        assert_eq!(blits[cell(byte).glyph_end - 1].color, color);
    }
    let boxes: Vec<_> = frame
        .records
        .iter()
        .filter(|r| r.operation() == op::RECT && r.color == 0x163c363f)
        .collect();
    assert_eq!(boxes.len(), 5);
    for (rect, (start, end)) in boxes.iter().zip([(5, 8), (9, 20), (21, 23), (24, 29), (30, 31)]) {
        assert_eq!(rect.rect[0], (laid.text_origin.0 + cell(start).left).round());
        assert_eq!(
            rect.rect[0] + rect.rect[2],
            (laid.text_origin.0 + cell(end).right).round()
        );
    }
    assert_eq!(size_of::<DrawRecord>(), 64);
}

#[test]
fn colour_inside_an_arabic_word_preserves_joining_forms() {
    let Ok(font) = std::fs::read("/System/Library/Fonts/SFArabic.ttf") else {
        eprintln!("Skipping Arabic: SFArabic.ttf not installed");
        return;
    };
    let ir =
        inuit_crepus::lower_for_inuit("p\n  \"ببب\"\np\n  \"ب\"\n  span text-[#ae422b]\n    \"ب\"\n  \"ب\"\n").unwrap();
    let mut host = Host::new(font, 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 240., 100., 1.).unwrap();
    let glyphs = |i: usize| {
        frame.layout.nodes[i]
            .text
            .unwrap()
            .glyphs
            .iter()
            .map(|g| g.glyph)
            .collect::<Vec<_>>()
    };
    assert_eq!(glyphs(1), glyphs(2));
    assert_eq!(frame.screen.nodes[2].inline.len(), 3);
}

#[test]
fn selecting_the_first_hebrew_letter_leaves_the_second_unpainted() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"query","style":{"id":"q","fontSize":32}}]}"#;
    let mut host = Host::new(SANS.to_vec(), 0).unwrap();
    let data = r#"{"query":"abc אב end","inuit":{"fields":{"q":{"caret":6,"anchor":1}}}}"#;
    let frame = host.frame(ir, data.as_bytes(), 410., 80., 1.).unwrap();
    let field = frame.layout.nodes[1];
    let cells = field.text.unwrap().cells;
    assert_eq!((cells[4].start, cells[5].start), (6, 4));
    let boxes: Vec<_> = frame
        .records
        .iter()
        .filter(|r| r.operation() == op::RECT && r.color & 255 == 63)
        .collect();
    assert_eq!(boxes.len(), 2);
    assert_eq!(
        boxes[0].rect[0] + boxes[0].rect[2],
        (field.text_origin.0 + cells[4].left).round()
    );
    assert_eq!(boxes[1].rect[0], (field.text_origin.0 + cells[5].left).round());
    assert!(boxes[1].rect[0] > boxes[0].rect[0] + boxes[0].rect[2]);
}
