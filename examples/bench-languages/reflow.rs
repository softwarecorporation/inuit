use super::{Face, Instant, Scratch, black_box, languages, rounds};
use inuit_text::{layout, shape};

pub const PX: f32 = 18.;
type Cluster = [u32; 2];
unsafe extern "C" {
    fn zig_reflow(input: *const Cluster, count: usize, metrics: &[f32; 3], out: *mut u32);
    fn in_reflow(input: *const Cluster, count: usize, metrics: &[f32; 3], out: *mut u32);
}

// The same single-space, left-to-right subset as the two native ports.
fn reflow(mut input: &[Cluster], [height, ascent, room]: [f32; 3], out: &mut [u32]) {
    let mut word = 0.;
    let mut longest = 0f32;
    for &[id, advance] in input {
        word = if id == 0 {
            0.
        } else {
            word + f32::from_bits(advance)
        };
        longest = longest.max(word);
    }
    let mut lines = 0;
    let mut widest = 0f32;
    let mut glyphs = out[4..].as_chunks_mut::<3>().0.iter_mut();
    while !input.is_empty() {
        let mut pen = 0.;
        let mut after_space = None;
        let mut end = input.len();
        for (i, &[id, advance]) in input.iter().enumerate() {
            pen += f32::from_bits(advance);
            if id == 0 {
                after_space = Some(i + 1);
            }
            if i > 0 && pen > room + 0.01 {
                end = after_space.unwrap_or(i);
                break;
            }
        }
        let (row, rest) = input.split_at(end);
        let baseline = lines as f32 * height + ascent;
        pen = 0.;
        for &[id, advance] in row {
            if id != 0 {
                *glyphs.next().unwrap() = [id, pen.to_bits(), baseline.to_bits()];
            }
            pen += f32::from_bits(advance);
        }
        if let Some(&[0, advance]) = row.last() {
            pen -= f32::from_bits(advance);
        }
        widest = widest.max(pen);
        lines += 1;
        input = rest;
    }
    out[..4].copy_from_slice(&[
        lines,
        widest.to_bits(),
        longest.to_bits(),
        (lines as f32 * height).to_bits(),
    ]);
}

pub struct Packed {
    input: Vec<Cluster>,
    words: usize,
}

impl Packed {
    pub fn new(face: &Face<'_>, text: &str) -> Self {
        // Pack shaping only. Neither pen positions nor break decisions cross the ABI.
        let runs = shape(face, &[], text, PX);
        assert_eq!(runs.clusters.len(), text.len());
        let mut input = Vec::new();
        for (i, c) in runs.clusters.iter().enumerate() {
            assert_eq!(c.bytes, i..i + 1);
            assert_eq!(c.glyphs.len(), 1);
            let g = runs.glyphs[c.glyphs.start];
            assert_eq!((g.fallback, g.dx, g.dy, g.advance), (0, 0., 0., c.advance));
            assert!(g.id != 0 && c.advance > 0.);
            let id = if text.as_bytes()[i] == b' ' {
                0
            } else {
                u32::from(g.id)
            };
            input.push([id, c.advance.to_bits()]);
        }
        let words = 4 + 3 * input.iter().filter(|c| c[0] != 0).count();
        Self { input, words }
    }

    pub fn advances(&self) -> impl Iterator<Item = f32> + '_ {
        self.input.iter().map(|c| f32::from_bits(c[1]))
    }

    pub fn run(&self, lang: usize, metrics: [f32; 3], out: &mut [u32]) -> usize {
        assert!(out.len() >= self.words);
        let metrics = black_box(metrics);
        let input = black_box(self.input.as_slice());
        if lang == 0 {
            reflow(input, metrics, out);
        } else {
            let f = if lang == 1 { zig_reflow } else { in_reflow };
            // The size check covers one triple per non-space cluster, plus four metrics.
            unsafe { f(input.as_ptr(), input.len(), &metrics, out.as_mut_ptr()) };
        }
        (self.words - 4) / 3
    }
}

pub fn measure(n: usize, cycles: usize) -> String {
    let face = Face::new(include_bytes!("../fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let height = face.line_height() * PX;
    let ascent = face.ascent() * PX;
    let mut memory = vec![0; 32 << 10];
    let mut expected = Vec::new();
    let labels = [
        ("Read the trail guide", 88., 61., 5, [1, 1, 2, 2, 4]),
        ("Save the route marker", 88., 61., 5, [1, 1, 2, 3, 4]),
        ("13458 76029", 24., 8., 3, [1, 1, 2, 6, 10]),
        // The original digit order can trigger contextual reshaping.
        ("12345 67890", 24., 8., 0, [1, 1, 2, 6, 10]),
    ]
    .map(|(text, wrap, narrow, timed, lines)| {
        let input = Packed::new(&face, text);
        let mut exact = 0f32;
        let mut probes = Vec::new();
        for advance in input.advances() {
            exact += advance;
            if text == "13458 76029" {
                let edge = exact - 0.01;
                probes.extend([
                    edge.next_down(),
                    edge,
                    edge.next_up(),
                    exact - 0.02,
                    exact - 0.005,
                    exact,
                ]);
            }
        }
        let widths = [exact, exact - 0.005, exact - 0.02, wrap, narrow];
        if !probes.is_empty() {
            probes.extend((1..=360).map(|i| i as f32 * 0.5));
            probes.sort_by(f32::total_cmp);
            probes.dedup();
            probes.retain(|room| !widths.contains(room));
            println!("{text:?}: {} extra untimed width checks", probes.len());
        }
        let words = input.words;
        for (i, &room) in widths.iter().chain(&probes).enumerate() {
            // Shape afresh through the public entry point, independent of the timed cache.
            let l = layout(&face, text, PX, room, &mut Scratch::new(&mut memory)).unwrap();
            if i < timed {
                assert!(room >= l.min_width, "timed break within a word");
            }
            assert_eq!(4 + l.glyphs.len() * 3, words);
            let start = expected.len();
            expected.extend([
                l.lines,
                l.width.to_bits(),
                l.min_width.to_bits(),
                l.height.to_bits(),
            ]);
            for g in l.glyphs {
                assert_eq!(g.fallback, 0);
                expected.extend([u32::from(g.glyph), g.x.to_bits(), g.baseline.to_bits()]);
            }
            for (lang, name) in languages() {
                let mut out = vec![u32::MAX; words];
                input.run(lang, [height, ascent, room], &mut out);
                assert_eq!(out, &expected[start..], "{name} {text:?} room={room}");
            }
            if i >= timed {
                expected.truncate(start);
            }
            if i >= widths.len() {
                continue;
            }
            assert_eq!(l.lines, lines[i]);
            println!(
                "reflow {text:?} room={room} lines={} width={} min={} height={} timed={}",
                l.lines,
                l.width,
                l.min_width,
                l.height,
                i < timed
            );
        }
        (input, widths[..timed].to_vec())
    });
    let cases = labels.iter().map(|(_, widths)| widths.len()).sum::<usize>();
    let mut out = vec![u32::MAX; cycles * expected.len()];
    rounds(
        n,
        &format!("Cached text reflow × {}", cycles * cases),
        |lang| {
            out.fill(u32::MAX);
            #[cfg(feature = "memory")]
            crate::memory::prepared(size_of_val(out.as_slice()));
            let start = Instant::now();
            for set in out.chunks_exact_mut(expected.len()) {
                let mut dst = black_box(set);
                for (input, widths) in &labels {
                    for &room in widths {
                        let (out, rest) = dst.split_at_mut(input.words);
                        input.run(lang, [height, ascent, room], out);
                        dst = rest;
                    }
                }
            }
            let ms = start.elapsed().as_secs_f64() * 1000.;
            #[cfg(feature = "memory")]
            crate::memory::checkpoint("calls");
            let differences = out
                .iter()
                .zip(expected.iter().cycle())
                .filter(|(a, b)| a != b)
                .count();
            (ms, differences)
        },
    )
}
