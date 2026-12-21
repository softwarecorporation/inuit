mod data;
mod edit;
mod springs;

use inuit_core::scratch::Scratch;
use inuit_scene::DrawRecord;
use inuit_soft::{Target, coverage, distance, paint};
use inuit_text::{Face, MaskPage, SingleFace};
use std::{hint::black_box, time::Instant};

// Native static libraries at b77db352 leave these memory primitives to
// the host. All addresses point into the caller's input, scratch or output.
#[unsafe(no_mangle)]
unsafe extern "C" fn load8(p: *const u8) -> u64 {
    unsafe { p.read() as u64 }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn store8(p: *mut u8, value: u64) {
    unsafe { p.write(value as u8) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn load64(p: *const u64) -> u64 {
    unsafe { p.read_unaligned() }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn store64(p: *mut u64, value: u64) {
    unsafe { p.write_unaligned(value) }
}

#[repr(C)]
struct Point {
    x: f32,
    y: f32,
    shape: u32,
}
#[repr(C)]
struct Shape {
    rect: [f32; 4],
    radii: [f32; 4],
}
unsafe extern "C" {
    fn zig_points(p: *const Point, n: usize, shapes: *const Shape, out: *mut u64);
    fn zig_paint(
        records: *const DrawRecord,
        n: usize,
        pixels: *mut u32,
        masks: *const u8,
        side: usize,
    );
}

fn inputs(count: usize) -> (Vec<Shape>, Vec<Point>) {
    let mut state = 177013u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.0
    };
    let mut shapes = Vec::new();
    let mut points = Vec::with_capacity(count);
    for shape in 0..1024u32 {
        let x = (shape % 17) as f32 - 8.75;
        let y = (shape % 37) as f32 - 16.375;
        let w = (shape % 113) as f32 + 1.25;
        let h = (shape % 67) as f32 + 2.75;
        let r = |i: u32| [0., 0.125, 1.5, w / 4., h / 2., w / 2., w + 1., w + h][i as usize % 8];
        let radii = if shape % 16 < 8 {
            [r(shape); 4]
        } else {
            std::array::from_fn(|i| r(shape + i as u32))
        };
        shapes.push(Shape {
            rect: [x, y, w, h],
            radii,
        });
    }
    for i in 0..count {
        let shape = (random() * 1024.) as u32;
        let [x, y, w, h] = shapes[shape as usize].rect;
        let (x, y) = match i % 32 {
            0 => (x, y + h / 2.),
            1 => (x + w, y + h / 2.),
            2 => (x + w / 2., y),
            3 => (x + w / 2., y + h),
            4..=11 => (x + random() - 0.5, y + random() * h),
            _ => (x + random() * (w + 8.) - 4., y + random() * (h + 8.) - 4.),
        };
        points.push(Point { x, y, shape });
    }
    (shapes, points)
}

fn batch(zig: bool, points: &[Point], shapes: &[Shape], out: &mut [u64]) {
    if zig {
        unsafe {
            zig_points(
                points.as_ptr(),
                points.len(),
                shapes.as_ptr(),
                out.as_mut_ptr(),
            )
        }
    } else {
        for (p, result) in points.iter().zip(out) {
            let s = &shapes[p.shape as usize];
            let d = distance(p.x, p.y, s.rect, s.radii);
            *result = ((d.to_bits() as u64) << 32) | coverage(d) as u64;
        }
    }
}

const SIDE: usize = 256;
const MASKS: &[u8] = include_bytes!("companion.masks");

fn draw(zig: bool, records: &[DrawRecord], pages: &[MaskPage], pixels: &mut [u32]) {
    if zig {
        unsafe {
            zig_paint(
                records.as_ptr(),
                records.len(),
                pixels.as_mut_ptr(),
                MASKS.as_ptr(),
                SIDE,
            )
        }
    } else {
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(
                pixels.as_mut_ptr().cast(),
                std::mem::size_of_val(pixels),
            )
        };
        paint(
            records,
            pages,
            &[],
            &mut Target {
                pixels: bytes,
                stride: 780 * 4,
                width: 780,
                height: 1688,
            },
        );
    }
}

const LANGS: [&str; 3] = ["Rust", "Zig", "Inauguration"];

fn rounds(
    n: usize,
    name: &str,
    languages: usize,
    mut measure: impl FnMut(usize) -> (f64, usize),
) -> String {
    let mut samples = vec![vec![0.; n]; 3];
    for round in 0..n {
        for offset in 0..languages {
            let lang = (round + offset) % languages;
            let (ms, differences) = measure(lang);
            println!(
                "{name} {} round={} ms={ms:.4} differences={differences}",
                LANGS[lang],
                round + 1
            );
            assert_eq!(differences, 0);
            samples[lang][round] = ms;
        }
    }
    let mut row = format!("| {name} |");
    for (lang, t) in samples.iter_mut().enumerate() {
        t.sort_by(f64::total_cmp);
        if lang < languages {
            println!(
                "{name} {} min={:.4} median={:.4} max={:.4} ms",
                LANGS[lang],
                t[0],
                (t[(n - 1) / 2] + t[n / 2]) / 2.,
                t[n - 1]
            );
        }
    }
    for (lang, t) in samples.iter().enumerate() {
        if lang < languages {
            row.push_str(&format!(" {:.2} ms ({:.2}×) |", t[0], t[0] / samples[0][0]));
        } else if lang == 2 {
            row.push_str(" — `in: .in: unknown type in fn half_width parameter w` |");
        } else {
            row.push_str(" — No layout port |");
        }
    }
    row
}

fn checked<T: Copy + Eq>(
    n: usize,
    name: &str,
    languages: usize,
    count: usize,
    poison: T,
    mut run: impl FnMut(usize, &mut [T]),
) -> String {
    let mut expected = vec![poison; count];
    run(0, &mut expected);
    assert!(expected.iter().any(|&v| v != poison));
    let mut out = vec![poison; count];
    rounds(n, name, languages, |lang| {
        out.fill(poison);
        let start = Instant::now();
        run(lang, black_box(&mut out));
        let ms = start.elapsed().as_secs_f64() * 1000.;
        let differences = expected.iter().zip(&out).filter(|(a, b)| a != b).count();
        (ms, differences)
    })
}

fn layout(n: usize, frames: usize) -> String {
    let mut arena = vec![0; 4 << 20];
    let screen = inuit_core::read_view_ir(
        include_bytes!("companion.ir"),
        Some(include_bytes!("../companion/context.json")),
        2.,
        &mut Scratch::new(&mut arena),
    )
    .unwrap();
    assert_eq!(screen.nodes.len(), 37);
    let face = Face::new(include_bytes!("../fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut memory = vec![0; 4 << 20];
    checked(
        n,
        &format!("37-node layout × {frames}"),
        1,
        37 * frames,
        [u32::MAX; 4],
        |_, out| {
            for frame in out.chunks_exact_mut(37) {
                let layout = inuit_layout::layout(
                    black_box(&screen),
                    780.,
                    1688.,
                    &mut SingleFace(&face),
                    &mut Scratch::new(&mut memory),
                )
                .unwrap();
                for (node, dest) in layout.nodes.iter().zip(frame) {
                    let r = node.rect;
                    *dest = [r.x, r.y, r.w, r.h].map(f32::to_bits);
                }
            }
        },
    )
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n: usize = args[1].parse().expect("rounds: 1–12");
    let percent: usize = args[2].parse().expect("work percentage: 1–100");
    assert!((1..=12).contains(&n) && (1..=100).contains(&percent));
    let rects: [DrawRecord; 6] = include!("records.rs");
    let bytes = include_bytes!("companion.records");
    assert_eq!(bytes.len() % 64, 0);
    // All bit patterns are valid in the sixteen words of a DrawRecord.
    let records: Vec<DrawRecord> = bytes
        .chunks_exact(64)
        .map(|b| unsafe { b.as_ptr().cast::<DrawRecord>().read_unaligned() })
        .collect();
    assert_eq!(MASKS.len() % (SIDE * SIDE), 0);
    let pages: Vec<_> = MASKS
        .chunks_exact(SIDE * SIDE)
        .map(|pixels| MaskPage {
            width: SIDE as u32,
            height: SIDE as u32,
            pixels,
        })
        .collect();
    assert!(
        records
            .iter()
            .all(|r| r.op == 1 || (r.op == 2 && (r.extra as usize) < pages.len()))
    );
    assert!(records.iter().filter(|r| r.op == 1).eq(&rects));
    let mut plain = vec![0; 780 * 1688];
    let mut full = plain.clone();
    draw(false, &rects, &pages, &mut plain);
    draw(false, &records, &pages, &mut full);
    let ink = plain.iter().zip(&full).filter(|(a, b)| a != b).count();
    assert!(ink > 0);
    println!(
        "records={} pages={} glyph_pixels={ink}",
        records.len(),
        pages.len()
    );
    let paint_row = |name: &str, scene: &[DrawRecord]| {
        checked(
            n,
            &format!("{name} × {percent}"),
            2,
            780 * 1688,
            0,
            |lang, pixels| {
                for _ in 0..percent {
                    draw(lang == 1, black_box(scene), &pages, black_box(pixels));
                    black_box(&*pixels);
                }
            },
        )
    };
    let bindings = checked(
        n,
        &format!("Companion data × {}", 100 * percent),
        3,
        data::SIZE * 100 * percent,
        255,
        |lang, out| {
            for dst in out.chunks_exact_mut(data::SIZE) {
                data::run(lang, dst);
            }
        },
    );
    let editing = checked(
        n,
        &format!("Field edit × {}", 1000 * percent),
        3,
        edit::SIZE * 1000 * percent,
        255,
        |lang, out| {
            for dst in out.chunks_exact_mut(edit::SIZE) {
                edit::run(lang, dst);
            }
        },
    );
    let springs = springs::measure(n, 1000 * percent);
    let points_row = {
        let (shapes, points) = inputs(100_000 * percent);
        checked(
            n,
            &format!("{} points", points.len()),
            2,
            points.len(),
            u64::MAX,
            |lang, out| batch(lang == 1, black_box(&points), black_box(&shapes), out),
        )
    };
    let table = [
        bindings,
        editing,
        springs,
        points_row,
        paint_row("Six rectangles", &rects),
        paint_row("Whole companion", &records),
        layout(n, percent),
    ]
    .join("\n");
    let report = format!(
        include_str!("report.md"),
        rounds = n,
        percent = percent,
        mode = if n == 12 && percent == 100 {
            "Full run"
        } else {
            "Short run, provisional timings"
        },
        table = table,
        rust = args[3],
        zig = args[4],
        compiler = args[5],
        load = args[6],
        records = records.len(),
        pages = pages.len(),
        ink = ink
    );
    std::fs::write("../../docs/benchmarks/languages.md", report).unwrap();
    println!("{table}\nAll comparisons matched. Wrote docs/benchmarks/languages.md");
}
