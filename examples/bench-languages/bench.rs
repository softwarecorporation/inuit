mod data;
mod discover;
mod edit;
mod layout;
mod mask;
#[cfg(feature = "memory")]
mod memory;
mod reflow;
mod shrink;
mod springs;
mod wrapped;

use inuit_core::scratch::Scratch;
use inuit_scene::DrawRecord;
use inuit_soft::{Target, coverage, distance, paint};
use inuit_text::{Face, MaskPage};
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
    fn in_points(
        p: *const Point,
        n: usize,
        shapes: *const Shape,
        out: *mut u64,
        shape: &mut [u64; 8],
    );
    fn in_paint(
        records: *const DrawRecord,
        n: usize,
        pixels: *mut u32,
        masks: *const u8,
        side: usize,
        shape: &mut [u64; 8],
    );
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

fn batch(lang: usize, points: &[Point], shapes: &[Shape], out: &mut [u64]) {
    if lang != 0 {
        let p = points.as_ptr();
        let n = points.len();
        let shapes = shapes.as_ptr();
        let out = out.as_mut_ptr();
        unsafe {
            if lang == 1 {
                zig_points(p, n, shapes, out)
            } else {
                in_points(p, n, shapes, out, &mut [0; 8])
            }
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

fn draw(lang: usize, records: &[DrawRecord], pages: &[MaskPage], pixels: &mut [u32]) {
    if lang != 0 {
        let n = records.len();
        let records = records.as_ptr();
        let pixels = pixels.as_mut_ptr();
        unsafe {
            if lang == 1 {
                zig_paint(records, n, pixels, MASKS.as_ptr(), SIDE)
            } else {
                in_paint(records, n, pixels, MASKS.as_ptr(), SIDE, &mut [0; 8])
            }
        }
    } else {
        paint(records, pages, &[], &mut target(pixels));
    }
}

fn target(pixels: &mut [u32]) -> Target<'_> {
    Target {
        pixels: unsafe {
            std::slice::from_raw_parts_mut(pixels.as_mut_ptr().cast(), size_of_val(pixels))
        },
        stride: 780 * 4,
        width: 780,
        height: 1688,
    }
}

const LANGS: [&str; 3] = ["Rust", "Zig", "Inauguration"];

fn languages() -> impl Iterator<Item = (usize, &'static str)> {
    let all = LANGS.into_iter().enumerate();
    #[cfg(feature = "memory")]
    let all = all.filter(|&(i, _)| i == memory::language());
    all
}

#[cfg(feature = "memory")]
fn rounds(n: usize, name: &str, mut measure: impl FnMut(usize) -> (f64, usize)) -> String {
    assert_eq!(n, 1);
    let lang = memory::language();
    let (_, differences) = measure(lang);
    println!("{name} {} differences={differences}", LANGS[lang]);
    assert_eq!(differences, 0);
    String::new()
}

#[cfg(not(feature = "memory"))]
fn rounds(n: usize, name: &str, mut measure: impl FnMut(usize) -> (f64, usize)) -> String {
    let mut samples = LANGS.map(|_| Vec::with_capacity(n));
    for round in 0..n {
        for offset in 0..LANGS.len() {
            let lang = (round + offset) % LANGS.len();
            let (ms, differences) = measure(lang);
            println!(
                "{name} {} round={} ms={ms} differences={differences}",
                LANGS[lang],
                round + 1
            );
            assert_eq!(differences, 0);
            samples[lang].push(ms);
        }
    }
    let stats = samples.map(|mut t| {
        t.sort_by(f64::total_cmp);
        (t[0], (t[(n - 1) / 2] + t[n / 2]) / 2., t[n - 1])
    });
    let rust_median = stats[0].1;
    let mut row = format!("| {name} |");
    for (lang, (min, median, max)) in LANGS.into_iter().zip(stats) {
        println!("{name} {lang} min={min:.4} median={median:.4} max={max:.4} ms");
        row.push_str(&format!(
            " {median:.4} ms ({:.2}×) [{min:.4}–{max:.4}] |",
            median / rust_median
        ));
    }
    row
}

fn checked<T: Copy + Eq>(
    n: usize,
    name: &str,
    count: usize,
    poison: T,
    mut run: impl FnMut(usize, &mut [T]),
) -> String {
    let mut expected = vec![poison; count];
    run(0, &mut expected);
    assert!(expected.iter().any(|&v| v != poison));
    let mut out = vec![poison; count];
    rounds(n, name, |lang| {
        out.fill(poison);
        let start = Instant::now();
        run(lang, black_box(&mut out));
        let ms = start.elapsed().as_secs_f64() * 1000.;
        let differences = expected.iter().zip(&out).filter(|(a, b)| a != b).count();
        (ms, differences)
    })
}

// All three painters already understand rectangular record clips. Keep the
// original geometry and atlas coordinates, including for partially cut glyphs.
fn restrict(scene: &[DrawRecord], [l, t, r, b]: [u32; 4], out: &mut [DrawRecord]) {
    use inuit_core::math::Rect;
    let damage = Rect::new(l as f32, t as f32, (r - l) as f32, (b - t) as f32);
    out.copy_from_slice(scene);
    for record in out {
        let [x, y, w, h] = record.clip;
        let clip = Rect::new(x, y, w, h)
            .intersect(damage)
            .unwrap_or(Rect::ZERO);
        record.clip = [clip.x, clip.y, clip.w, clip.h];
    }
}

fn changed_paint(
    n: usize,
    cycles: usize,
    records: &[DrawRecord],
    pages: &[MaskPage],
    original: &[u32],
    pixels: &mut [u32],
) -> String {
    let mut tint = records.to_vec();
    let mut shift = records.to_vec();
    let mut clip = records.to_vec();
    // The frozen stream has five panels followed by glyphs in reverse row order.
    assert!(records[130..135].iter().all(|r| r.op == 1));
    tint[130].color = 0x96d6caff;
    for glyph in &mut shift[135..153] {
        assert_eq!(glyph.op, 2);
        glyph.rect[0] += 17.;
    }
    clip[132].clip[2] = 530.;
    // Save only the changed rows. The full scan proves every other row
    // can come from the original when comparing subsequent draws.
    let mut picture = |name: &str, scene: &[DrawRecord], [left, top, right, bottom]: [usize; 4]| {
        pixels.fill(0);
        draw(0, scene, pages, pixels);
        let mut changed = 0;
        for (i, (&a, &b)) in original.iter().zip(&*pixels).enumerate() {
            if a != b {
                assert!(
                    (left..right).contains(&(i % 780)) && (top..bottom).contains(&(i / 780)),
                    "{name}: unexpected change at pixel {i}"
                );
                changed += 1;
            }
        }
        assert!(changed > 0, "{name}: unchanged picture");
        println!("fresh paint {name}: pixels changed from original={changed}");
        (top * 780, pixels[top * 780..bottom * 780].to_vec())
    };
    let tinted = picture("tint", &tint, [40, 262, 740, 371]);
    let shifted = picture("shift", &shift, [73, 801, 437, 827]);
    let clipped = picture("clip", &clip, [530, 511, 740, 620]);
    assert_eq!(tinted.1[315 * 780 + 450 - tinted.0], 0xff96d6ca);
    for y in 801..827 {
        let i = y * 780;
        let j = i - shifted.0;
        assert!(
            shifted.1[j + 73..j + 437] == original[i + 56..i + 420],
            "shift: expected 17px translation at row {y}"
        );
    }
    assert_eq!(clipped.1[560 * 780 + 550 - clipped.0], 0xffffffff);
    println!(
        "fresh paint bytes: records/state={} original and destination={} each, reference bands={}, shared masks={}",
        size_of_val(records),
        size_of_val(original),
        (tinted.1.len() + shifted.1.len() + clipped.1.len()) * size_of::<u32>(),
        MASKS.len()
    );
    let frames = [
        ("tint", tint.as_slice(), tinted),
        ("shift", shift.as_slice(), shifted),
        ("clip", clip.as_slice(), clipped),
        ("restore", records, (0, Vec::new())),
    ];
    let mismatches = |pixels: &[u32], (offset, band): &(usize, Vec<u32>)| {
        original[..*offset]
            .iter()
            .chain(band)
            .chain(&original[*offset + band.len()..])
            .zip(pixels)
            .filter(|(a, b)| a != b)
            .count()
    };

    // Damage comes from the actual preceding frame, not the original picture
    // or the reference bands. Mask bytes stay fixed throughout the cycle.
    pixels.copy_from_slice(original);
    let mut previous = records;
    let mut area = 0;
    let regions = frames.each_ref().map(|(name, scene, reference)| {
        let region = inuit_soft::repaint_region_with_scratch(
            Some(previous),
            scene,
            &(pages, &[][..]),
            &mut target(pixels),
            &mut [],
        )
        .unwrap();
        assert_eq!(
            mismatches(pixels, reference),
            0,
            "production damage: {name}"
        );
        let [l, t, r, b] = region;
        assert!(l < r && r <= 780 && t < b && b <= 1688);
        area += (r - l) * (b - t);
        println!("retained {name}: {region:?}");
        previous = scene;
        region
    });
    let discovery = discover::measure(n, cycles * 200, [records, &tint, &shift, &clip], regions);
    if cfg!(feature = "memory") {
        return discovery;
    }
    let mut clipped = records.to_vec();
    println!(
        "retained pixels/cycle={area} full={} clip buffer bytes={}",
        frames.len() * original.len(),
        size_of_val(clipped.as_slice())
    );

    // Drop the right half of the tinted panel. A full repaint masquerading
    // as a clipped draw must fail this control, as must a blind comparator.
    let [l, t, r, b] = regions[0];
    let middle = (l + r) / 2;
    let (offset, band) = &frames[0].2;
    let missed = band
        .iter()
        .enumerate()
        .filter(|(i, pixel)| i % 780 >= middle as usize && **pixel != original[offset + i])
        .count();
    assert!(missed > 0);
    for (lang, name) in LANGS.iter().enumerate() {
        restrict(&tint, [l, t, middle, b], &mut clipped);
        pixels.copy_from_slice(original);
        draw(lang, &clipped, pages, pixels);
        let wrong = mismatches(pixels, &frames[0].2);
        assert_eq!(wrong, missed, "{name}: bad region undetected");
        println!("{name} deliberately short tint: {wrong} wrong pixels");

        // Equal final pictures can hide redundant writes outside damage.
        // The opaque backdrop must replace exactly the damaged area.
        for ((state, scene, _), region) in frames.iter().zip(regions) {
            restrict(scene, region, &mut clipped);
            pixels.fill(0);
            draw(lang, &clipped, pages, pixels);
            let [l, t, r, b] = region.map(|v| v as usize);
            for (i, &pixel) in pixels.iter().enumerate() {
                let inside = (l..r).contains(&(i % 780)) && (t..b).contains(&(i / 780));
                assert_eq!(pixel != 0, inside, "{name} {state}: footprint at {i}");
            }
        }
    }

    let mut replay = |lang: usize, repeats, retained: bool| {
        pixels.copy_from_slice(original);
        let mut elapsed = std::time::Duration::ZERO;
        let mut differences = 0;
        for _ in 0..repeats {
            for ((name, scene, reference), region) in frames.iter().zip(regions) {
                let input = if retained {
                    restrict(scene, region, &mut clipped);
                    clipped.as_slice()
                } else {
                    pixels.fill(0);
                    *scene
                };
                let start = Instant::now();
                draw(lang, black_box(input), pages, black_box(&mut *pixels));
                elapsed += start.elapsed();
                let wrong = mismatches(pixels, reference);
                if wrong != 0 {
                    eprintln!("{} {name}: {wrong} wrong pixels", LANGS[lang]);
                }
                differences += wrong;
            }
        }
        (elapsed.as_secs_f64() * 1000., differences)
    };
    for lang in 0..LANGS.len() {
        for retained in [false, true] {
            assert_eq!(replay(lang, 1, retained).1, 0, "changed paint preflight");
        }
    }
    let paints = [("full repaint", false), ("retained damage", true)]
        .map(|(mode, retained)| {
            rounds(
                n,
                &format!("Changed companion ({mode}) × {}", cycles * frames.len()),
                |lang| replay(lang, cycles, retained),
            )
        })
        .join("\n");
    format!("{discovery}\n{paints}")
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
    let face = Face::new(include_bytes!("../fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut memory = vec![0; 4 << 20];
    let viewport = (780., 1688.);
    layout::check(&screen, &face, viewport, &mut memory);
    checked(
        n,
        &format!("37-node layout without wrapping × {frames}"),
        37 * 4 * frames,
        u32::MAX,
        |lang, out| {
            for frame in out.as_chunks_mut::<4>().0.as_chunks_mut::<37>().0 {
                if lang == 0 {
                    layout::reference(black_box(&screen), &face, viewport, &mut memory, frame);
                } else {
                    layout::run(lang, black_box(&screen), &face, frame);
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
    #[cfg(feature = "memory")]
    memory::start(&args);
    benchmark(&args, n, percent);
    #[cfg(feature = "memory")]
    memory::checkpoint("dropped");
}

fn benchmark(args: &[String], n: usize, percent: usize) {
    if args[3] == "wrapped" {
        wrapped::measure(n, 10 * percent);
        return;
    }
    if cfg!(feature = "memory") && args[3] == "reflow" {
        reflow::measure(n, 10 * percent);
        return;
    }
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
    if cfg!(feature = "memory") && args[3] == "mask" {
        mask::measure(n, 10 * percent, &records);
        return;
    }
    let mut plain = vec![0; 780 * 1688];
    let mut full = plain.clone();
    if cfg!(feature = "memory") {
        assert_eq!(args[3], "discover");
        draw(0, &records, &pages, &mut full);
        changed_paint(n, percent, &records, &pages, &full, &mut plain);
        return;
    }
    draw(0, &rects, &pages, &mut plain);
    draw(0, &records, &pages, &mut full);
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
            780 * 1688,
            0,
            |lang, pixels| {
                for _ in 0..percent {
                    draw(lang, black_box(scene), &pages, black_box(pixels));
                    black_box(&*pixels);
                }
            },
        )
    };
    data::check_bindings();
    let bindings = checked(
        n,
        &format!("Companion data × {}", 100 * percent),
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
            points.len(),
            u64::MAX,
            |lang, out| batch(lang, black_box(&points), black_box(&shapes), out),
        )
    };
    let table = [
        bindings,
        editing,
        springs,
        points_row,
        mask::measure(n, 10 * percent, &records),
        paint_row("Six rectangles", &rects),
        paint_row("Whole companion", &records),
        changed_paint(n, percent, &records, &pages, &full, &mut plain),
        layout(n, percent),
        reflow::measure(n, 10 * percent),
        wrapped::measure(n, 10 * percent),
        shrink::measure(n, 100 * percent),
    ]
    .join("\n");
    // The timed glyphs are opaque. Check overlapping translucent ink separately.
    let mut glyph = records[1];
    assert_eq!(glyph.op, 2);
    glyph.color = 0x13245680;
    let mut clipped = glyph;
    clipped.color = 0xe7913555;
    clipped.clip = [45., 926., 6., 7.];
    let scene = [
        glyph,
        clipped,
        DrawRecord {
            color: 0xfacede00,
            ..glyph
        },
    ];
    full.fill(0xff739cb1);
    draw(0, &scene, &pages, &mut full);
    assert!(full.iter().any(|&pixel| pixel != 0xff739cb1));
    for (lang, name) in LANGS.iter().enumerate().skip(1) {
        plain.fill(0xff739cb1);
        draw(lang, &scene, &pages, &mut plain);
        if let Some(i) = plain.iter().zip(&full).position(|(a, b)| a != b) {
            panic!(
                "{name} glyph pixel {i}: {:08x} != Rust {:08x}",
                plain[i], full[i]
            );
        }
    }
    if cfg!(target_os = "linux") {
        println!(
            "Linux x86-64: {n} rounds at {percent}%\n{}\nZig {}\n{}\n{}",
            args[3], args[4], args[5], args[6]
        );
        println!("Median ms (ratio to Rust’s median) [min–max]");
        println!("| Work | Rust | Zig | Inauguration |\n| --- | ---: | ---: | ---: |");
        println!("{table}\nAll comparisons matched.");
        return;
    }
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
    std::fs::write("../../docs/benchmarks/languages-median.md", report).unwrap();
    println!("{table}\nAll comparisons matched. Wrote docs/benchmarks/languages-median.md");
}
