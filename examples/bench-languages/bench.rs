use inuit_scene::DrawRecord;
use inuit_soft::{Target, coverage, distance, paint};
use std::{hint::black_box, time::Instant};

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
    fn zig_paint(records: *const DrawRecord, n: usize, pixels: *mut u32);
}

fn inputs() -> (Vec<Shape>, Vec<Point>) {
    let mut state = 177013u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.0
    };
    let mut shapes = Vec::new();
    let mut points = Vec::with_capacity(10_000_000);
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
    for i in 0..10_000_000 {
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

fn draw(zig: bool, records: &[DrawRecord], pixels: &mut [u32]) {
    if zig {
        unsafe { zig_paint(records.as_ptr(), records.len(), pixels.as_mut_ptr()) }
    } else {
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(
                pixels.as_mut_ptr().cast(),
                std::mem::size_of_val(pixels),
            )
        };
        paint(
            records,
            &[],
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

fn main() {
    let records: [DrawRecord; 6] = include!("records.rs");
    let (shapes, points) = inputs();
    let mut expected = vec![0; points.len()];
    let mut out = vec![u64::MAX; points.len()];
    batch(false, &points, &shapes, &mut expected);
    batch(true, &points, &shapes, &mut out);
    let diff = |mask| {
        expected
            .iter()
            .zip(&out)
            .filter(|(a, b)| (*a ^ *b) & mask != 0)
            .count()
    };
    println!(
        "points={} distance_bit_mismatches={} coverage_mismatches={}",
        points.len(),
        diff(0xffffffff00000000u64),
        diff(0xffffffffu64)
    );
    assert!(out == expected);
    let mut image = vec![0; 780 * 1688];
    let mut pixels = image.clone();
    draw(false, &records, &mut image);
    draw(true, &records, &mut pixels);
    println!(
        "rectangles={} pixels={} different_pixels={} nonzero={}",
        records.len(),
        image.len(),
        image.iter().zip(&pixels).filter(|(a, b)| a != b).count(),
        image.iter().filter(|v| **v != 0).count()
    );
    assert!(image == pixels && image.iter().any(|&v| v != 0));
    let mut samples = [[Vec::new(), Vec::new()], [Vec::new(), Vec::new()]];
    for round in 0..12 {
        for lang in [round % 2, 1 - round % 2] {
            let zig = lang == 1;
            out.fill(u64::MAX);
            let start = Instant::now();
            batch(
                zig,
                black_box(&points),
                black_box(&shapes),
                black_box(&mut out),
            );
            let pts = start.elapsed().as_secs_f64() * 1000.;
            assert!(out == expected);
            pixels.fill(0);
            let start = Instant::now();
            for _ in 0..100 {
                draw(zig, black_box(&records), black_box(&mut pixels));
                black_box(&pixels);
            }
            let frames = start.elapsed().as_secs_f64() * 1000.;
            assert!(pixels == image);
            println!(
                "{} round={} points_ms={pts:.4} paint_ms={frames:.4}",
                ["Rust", "Zig"][lang],
                round + 1
            );
            samples[0][lang].push(pts);
            samples[1][lang].push(frames);
        }
    }
    for (case, mut times) in ["points", "paint"].into_iter().zip(samples) {
        for t in &mut times {
            t.sort_by(f64::total_cmp);
        }
        for (lang, t) in ["Rust", "Zig"].into_iter().zip(&times) {
            println!(
                "{case} {lang} min={:.4} median={:.4} max={:.4} ms relative={:.3}",
                t[0],
                (t[5] + t[6]) / 2.,
                t[11],
                t[0] / times[0][0]
            );
        }
    }
}
