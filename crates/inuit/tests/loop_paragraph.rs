use inuit::Host;
use inuit_core::{read_view_ir, scratch::Scratch};
use inuit_crepus::lower_for_inuit;
use inuit_layout::{Layout, layout};
use inuit_text::{Face, Placed, SingleFace};

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");

#[derive(Debug, PartialEq)]
struct Paragraph {
    origin: (f32, f32),
    min_width: f32,
    glyphs: Vec<Placed>,
    line_lengths: Vec<usize>,
}

fn paragraph(layout: &Layout<'_>) -> Paragraph {
    let mut texts = layout
        .nodes
        .iter()
        .filter_map(|n| Some((n.text_origin, n.text?)));
    let (origin, text) = texts.next().unwrap();
    assert!(texts.next().is_none());
    let line_lengths: Vec<_> = text
        .glyphs
        .chunk_by(|a, b| a.baseline == b.baseline)
        .map(|line| line.len())
        .collect();
    assert_eq!(line_lengths.len(), text.lines as usize);
    Paragraph {
        origin,
        min_width: text.min_width,
        glyphs: text.glyphs.to_vec(),
        line_lengths,
    }
}

fn render(ir: &str, data: &[u8], width: f32) -> (Paragraph, Paragraph) {
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let frame = host.frame(ir.as_bytes(), data, width, 800., 1.).unwrap();

    let mut arena = vec![0; 512 * 1024];
    let mut scratch = Scratch::new(&mut arena);
    let screen = read_view_ir(ir.as_bytes(), Some(data), 1., &mut scratch).unwrap();
    let face = Face::new(FONT, 0, 400).unwrap();
    let guest = layout(&screen, width, 800., &mut SingleFace(&face), &mut scratch).unwrap();
    (paragraph(&frame.layout), paragraph(&guest))
}

#[test]
fn license_line_wraps_like_literal_text_on_host_and_guest() {
    // Reflow the last two sentences of the preamble as one logical license line.
    // No ligatures: one visible glyph per non-space character on both paths.
    let preamble = include_str!("../../../examples/fonts/OFL.txt")
        .split_once("DEFINITIONS")
        .unwrap()
        .0
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let (_, line) = preamble.split_once("by derivative works. ").unwrap();
    let data = serde_json::to_vec(&serde_json::json!({"license": line, "lines": [line]})).unwrap();
    let literal = lower_for_inuit(&format!(
        "vstack items-start\n  span text-[16px]\n    \"{line}\"\n"
    ))
    .unwrap();
    let bound = lower_for_inuit(
        r#"vstack items-start
  for line in {license.lines()}
    span text-[16px]
      "{line}"
"#,
    )
    .unwrap();

    let counts = [320., 412., 600.].map(|width| {
        let fixed = lower_for_inuit(&format!(
            "vstack items-start\n  for line in {{lines}}\n    span w-[{width}px] text-[16px]\n      \"{{line}}\"\n"
        )).unwrap();
        let (host, guest) = render(&literal, &data, width);
        let (loop_host, loop_guest) = render(&bound, &data, width);
        let (fixed_host, fixed_guest) = render(&fixed, &data, width);
        let count = host.line_lengths.len();
        println!(
            "{width} pt: {count} lines (host), {} (guest)",
            guest.line_lengths.len()
        );
        assert_eq!(host, loop_host, "host at {width} pt");
        assert_eq!(guest, loop_guest, "guest at {width} pt");
        assert_eq!(host, fixed_host, "fixed loop host at {width} pt");
        assert_eq!(guest, fixed_guest, "fixed loop guest at {width} pt");
        assert!(host.min_width > 0. && host.min_width < width);
        assert_eq!(
            host.line_lengths, guest.line_lengths,
            "breaks at {width} pt"
        );
        assert_eq!(
            host.glyphs.len(),
            line.split_whitespace().map(str::len).sum::<usize>()
        );
        count
    });
    assert!(counts[0] > counts[1] && counts[1] > counts[2], "{counts:?}");
}
