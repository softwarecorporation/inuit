use super::{Face, Instant, Scratch, black_box, languages, reflow, rounds};
use inuit_core::{Screen, read_view_ir, scratch::Full, tree::Family};
use inuit_text::{Placed, TextLayout, TextMeasurer};
use reflow::PX;

const IR: &[u8] = br#"{"version":7,"root":[
  {"kind":"stack","axis":"column","alignItems":"stretch","spacing":5,"children":[
    {"kind":"text","content":"Read the trail guide","style":{"fontSize":18}},
    {"kind":"text","content":"Save the route marker","style":{"fontSize":18}}
  ]}]}"#;

struct Fresh<'a>(&'a Face<'a>);

impl TextMeasurer for Fresh<'_> {
    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        _: u16,
        _: Family,
        room: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        assert_eq!(px, PX);
        let laid = inuit_text::layout(self.0, text, px, room, scratch)?;
        assert!(
            room >= laid.min_width,
            "within-word break: {text} at {room}"
        );
        Ok(laid)
    }
}

struct Cached<'a> {
    lang: usize,
    labels: [(&'a str, reflow::Packed); 2],
    height: f32,
    ascent: f32,
}

impl TextMeasurer for Cached<'_> {
    fn measure<'a>(
        &mut self,
        text: &str,
        _: f32,
        _: u16,
        _: Family,
        room: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        let (_, input) = self
            .labels
            .iter()
            .find(|(label, _)| *label == text)
            .unwrap();
        let mut words = [u32::MAX; 4 + 3 * 21];
        let count = input.run(self.lang, [self.height, self.ascent, room], &mut words);
        let glyphs = scratch.filled(
            count,
            Placed {
                glyph: 0,
                fallback: 0,
                x: 0.,
                baseline: 0.,
            },
        )?;
        for (g, triple) in glyphs.iter_mut().zip(words[4..].as_chunks::<3>().0) {
            g.glyph = triple[0].try_into().unwrap();
            g.x = f32::from_bits(triple[1]);
            g.baseline = f32::from_bits(triple[2]);
        }
        Ok(TextLayout {
            lines: words[0],
            width: f32::from_bits(words[1]),
            min_width: f32::from_bits(words[2]),
            height: f32::from_bits(words[3]),
            glyphs,
            cells: &[],
        })
    }
}

// Four rectangles, two text origins and metric sets, 35 glyph triples.
const WORDS: usize = 4 * 4 + 2 * 6 + 35 * 3;
const LINES: [usize; 2] = [16, 22];
const SECOND_Y: usize = 3 * 4 + 1;

fn frame(
    screen: &Screen<'_>,
    width: f32,
    fonts: &mut impl TextMeasurer,
    arena: &mut [u8],
    out: &mut [u32; WORDS],
) {
    let placed =
        inuit_layout::layout(screen, width, 320., fonts, &mut Scratch::new(arena)).unwrap();
    let (rects, text) = out.split_at_mut(16);
    for (node, dst) in placed.nodes.iter().zip(rects.as_chunks_mut::<4>().0) {
        let r = node.rect;
        dst.copy_from_slice(&[r.x, r.y, r.w, r.h].map(f32::to_bits));
    }
    let (metrics, mut glyphs) = text.split_at_mut(12);
    for (node, dst) in placed.nodes[2..].iter().zip(metrics.as_chunks_mut::<6>().0) {
        let t = node.text.unwrap();
        let (x, y) = node.text_origin;
        dst.copy_from_slice(&[
            t.lines,
            t.width.to_bits(),
            t.min_width.to_bits(),
            t.height.to_bits(),
            x.to_bits(),
            y.to_bits(),
        ]);
        for g in t.glyphs {
            assert_eq!(g.fallback, 0);
            glyphs[..3].copy_from_slice(&[u32::from(g.glyph), g.x.to_bits(), g.baseline.to_bits()]);
            glyphs = &mut glyphs[3..];
        }
    }
    assert!(glyphs.is_empty());
}

pub fn measure(n: usize, cycles: usize) -> String {
    let face = Face::new(include_bytes!("../fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut binding = vec![0; 32 << 10];
    let screen = read_view_ir(IR, None, 1., &mut Scratch::new(&mut binding)).unwrap();
    assert!(screen.warnings.is_empty());
    assert_eq!(screen.nodes.len(), 4);
    let mut cached = Cached {
        lang: 0,
        labels: [2, 3].map(|i| {
            let text = screen.nodes[i].text;
            (text, reflow::Packed::new(&face, text))
        }),
        height: face.line_height() * PX,
        ascent: face.ascent() * PX,
    };
    let mut arena = vec![0; 64 << 10];
    let mut widths = vec![88., 61.];
    for (_, input) in &cached.labels {
        let exact = input.advances().fold(0., |pen, advance| pen + advance);
        let edge = exact - 0.01;
        widths.extend([edge.next_down(), edge, edge.next_up(), exact]);
    }
    let mut expected = vec![[0; WORDS]; widths.len()];
    for (&width, reference) in widths.iter().zip(&mut expected) {
        frame(&screen, width, &mut Fresh(&face), &mut arena, reference);
        println!(
            "wrapped width={width} bits={:08x} lines={},{} second_y={}",
            width.to_bits(),
            reference[LINES[0]],
            reference[LINES[1]],
            f32::from_bits(reference[SECOND_Y])
        );
        for (lang, name) in languages() {
            cached.lang = lang;
            let mut out = [u32::MAX; WORDS];
            frame(&screen, width, &mut cached, &mut arena, &mut out);
            assert_eq!(&out, reference, "{name} width={width}");
        }
    }
    assert_eq!(LINES.map(|i| expected[0][i]), [2, 3]);
    assert_eq!(LINES.map(|i| expected[1][i]), [4, 4]);
    for (lines, threshold) in LINES.into_iter().zip(expected[2..].as_chunks::<4>().0) {
        assert_eq!(threshold[0][lines], 2);
        assert!(threshold[1..].iter().all(|f| f[lines] == 1));
    }
    // The next sibling moves by a whole line, even across a one-ULP resize.
    assert_eq!(expected[2][SECOND_Y], (2. * cached.height + 5.).to_bits());
    assert_eq!(expected[3][SECOND_Y], (cached.height + 5.).to_bits());
    let mut out = vec![[u32::MAX; WORDS]; cycles * widths.len()];
    rounds(n, &format!("Wrapped screens × {}", out.len()), |lang| {
        cached.lang = lang;
        out.fill([u32::MAX; WORDS]);
        #[cfg(feature = "memory")]
        crate::memory::prepared(size_of_val(out.as_slice()));
        let start = Instant::now();
        for (dst, &width) in out.iter_mut().zip(widths.iter().cycle()) {
            frame(&screen, black_box(width), &mut cached, &mut arena, dst);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.;
        #[cfg(feature = "memory")]
        crate::memory::checkpoint("calls");
        let differences = out
            .iter()
            .flatten()
            .zip(expected.iter().cycle().flatten())
            .filter(|(a, b)| a != b)
            .count();
        (ms, differences)
    })
}
