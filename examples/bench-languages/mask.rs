use super::{MASKS, SIDE, languages, rounds};
use inuit_core::scratch::Scratch;
use inuit_scene::DrawRecord;
use inuit_text::{Face, raster};
use std::{hint::black_box, time::Instant};

// Character, device pixels and origin in the frozen companion atlas.
const CASES: [(char, u8, usize, usize); 8] = [
    ('A', 40, 147, 22),
    ('i', 24, 184, 0),
    ('t', 34, 0, 101),
    ('o', 28, 0, 22),
    ('e', 34, 197, 76),
    ('g', 34, 61, 127),
    ('s', 40, 218, 22),
    ('?', 34, 65, 101),
];

type Edge = [f32; 4];
type Bounds = [isize; 4];
unsafe extern "C" {
    fn zig_mask(edges: *const Edge, count: usize, bounds: &Bounds, out: *mut u8) -> usize;
    fn in_mask(
        edges: *const Edge,
        count: usize,
        bounds: &Bounds,
        out: *mut u8,
        work: &mut [usize; 128],
    ) -> usize;
}

pub fn measure(n: usize, cycles: usize, records: &[DrawRecord]) -> String {
    let face = Face::new(include_bytes!("../fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut storage = vec![0; 64 << 10];
    let mut arena = Scratch::new(&mut storage);
    let mut expected = Vec::new();
    let mut uses = 0;
    let glyphs = CASES.map(|(ch, size, u, v)| {
        let id = face.glyph(ch);
        assert_ne!(id, 0);
        let outline = raster::outline(&face, id, size.into(), &mut arena).unwrap();
        let (w, h) = (outline.width as usize, outline.height as usize);
        assert!((1..=64).contains(&w) && h > 0 && u + w <= SIDE && v + h <= SIDE);
        let draws = records
            .iter()
            .filter(|r| {
                r.op == 2 && r.extra == 0 && r.detail == [u as f32, v as f32, w as f32, h as f32]
            })
            .count();
        assert!(draws > 0, "missing companion mask {ch} at {size}px");
        uses += draws;
        for y in v..v + h {
            let start = y * SIDE + u;
            expected.extend_from_slice(&MASKS[start..start + w]);
        }
        // Segment has Rust layout. Pack its original f32 values explicitly.
        let edges: Vec<Edge> = outline
            .segments
            .iter()
            .map(|e| [e.x0, e.y0, e.x1, e.y1])
            .collect();
        let bounds = [
            outline.left as isize,
            outline.top as isize,
            w as isize,
            h as isize,
        ];
        println!(
            "mask {ch} {size}px: {w}x{h}, edges={}, draws={draws}",
            edges.len()
        );
        (outline, edges, bounds)
    });
    let bytes = expected.len();
    let mut out = vec![0; bytes * cycles];
    let mut work = [0; 128];
    println!(
        "mask draws={uses}/{} bytes/set={bytes} outline arena used={} output bytes={}",
        records.iter().filter(|r| r.op == 2).count(),
        arena.used(),
        out.len()
    );
    let mut generate = |lang: usize, set: &mut [u8]| {
        let mut rest = set;
        for (outline, edges, bounds) in &glyphs {
            let len = (bounds[2] * bounds[3]) as usize;
            let (dst, tail) = rest.split_at_mut(len);
            rest = tail;
            // Exact-size scratch proves these masks never need a spill buffer.
            let written = match lang {
                0 => raster::rasterize(outline, &mut Scratch::new(dst))
                    .unwrap()
                    .pixels
                    .len(),
                // Bounds and output size checked above. The ports reject row
                // and crossing overflow rather than truncating a contour.
                1 => unsafe { zig_mask(edges.as_ptr(), edges.len(), bounds, dst.as_mut_ptr()) },
                _ => unsafe {
                    in_mask(
                        edges.as_ptr(),
                        edges.len(),
                        bounds,
                        dst.as_mut_ptr(),
                        &mut work,
                    )
                },
            };
            assert_eq!(written, len);
        }
    };
    for (lang, name) in languages() {
        let set = &mut out[..bytes];
        for (dst, reference) in set.iter_mut().zip(&expected) {
            *dst = !reference;
        }
        generate(lang, set);
        if let Some(i) = set.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!("{name} mask byte {i}: {} != atlas {}", set[i], expected[i]);
        }
    }
    rounds(
        n,
        &format!("Glyph masks × {}", cycles * glyphs.len()),
        |lang| {
            for (dst, reference) in out.iter_mut().zip(expected.iter().cycle()) {
                *dst = !reference;
            }
            #[cfg(feature = "memory")]
            crate::memory::prepared(size_of_val(out.as_slice()));
            let start = Instant::now();
            for set in out.chunks_exact_mut(bytes) {
                generate(lang, black_box(set));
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
