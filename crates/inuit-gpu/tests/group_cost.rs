//! cargo test --release -p inuit-gpu --test group_cost -- --ignored --nocapture
#![cfg(target_os = "macos")]

use inuit::Host;
use inuit_gpu::{Renderer, Source};
use inuit_scene::op;
use objc2_metal::MTLCommandBuffer;
use std::time::Instant;

const SCREEN: &str = include_str!("../../../examples/companion/CompanionScreen.inui");
const CONTEXT: &[u8] = include_bytes!("../../../examples/companion/context.json");

#[test]
#[ignore = "release measurement on a Mac with Metal"]
fn companion_sheet() {
    let (font, index) = match std::env::var_os("INUIT_TEST_FONT") {
        Some(path) => (std::fs::read(path).unwrap(), 0),
        None => inuit::system_font().unwrap_or_else(|_| {
            (
                include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
                0,
            )
        }),
    };
    let mut host = Host::new(font.clone(), index).unwrap();
    let renderer = Renderer::new().unwrap();
    let (width, height) = (780, 1688);
    let texture = renderer.texture(width, height).unwrap();
    let mut pixels = vec![0; (width * height * 4) as usize];

    // The list keeps its full height but its unclipped parent takes no space,
    // so the next sibling paints over it from the top of the screen.
    let list = SCREEN
        .trim_end()
        .replacen("list inset", "list inset h-[844px] shrink-0", 1);
    let sheet = format!(
        "vstack w-[390px] h-[844px]\n  div max-h-[0px] shrink-0\n    {}\n  div w-[390px] h-[844px] shrink-0 bg-[#15283c] opacity-50",
        list.replace('\n', "\n    ")
    );
    let mut measure = |name: &str, template: &str, grouped: bool| {
        let ir = inuit_crepus::lower_for_inuit(template).unwrap();
        let frame = host.frame(ir.as_bytes(), CONTEXT, 390., 844., 2.).unwrap();
        let source = Source {
            records: frame.records,
            masks: &frame.pages,
            pictures: &frame.images,
            marks: &frame.marks,
        };
        let begin = source
            .records
            .iter()
            .position(|r| r.operation() == op::BEGIN);
        assert_eq!(begin.is_some(), grouped);
        if let Some(i) = begin {
            assert_eq!(source.records[i].border, 0.5);
            assert_eq!(source.records[i + 1].rect, [0., 0., 780., 1688.]);
            assert!(source.records[..i].iter().any(|r| r.operation() == op::BLIT));
        }

        let fits = |room| {
            let mut probe = Host::with_room(font.clone(), index, room).unwrap();
            probe.frame(ir.as_bytes(), CONTEXT, 390., 844., 2.).is_ok()
        };
        let (mut low, mut high) = (0, 4 * 1024 * 1024);
        while low + 1 < high {
            let mid = (low + high) / 2;
            if fits(mid) {
                high = mid;
            } else {
                low = mid;
            }
        }
        assert!(fits(high) && !fits(low));

        let mut cpu = Vec::new();
        let mut bands = Vec::new();
        let mut work = vec![0; 256 * 1024];
        let mut wide = vec![0; pixels.len()];
        let mut gpu = Vec::new();
        let mut wall = Vec::new();
        let draw = |pixels: &mut [u8], scratch: &mut [u8]| {
            pixels.fill(0);
            let start = Instant::now();
            inuit_soft::paint_with_scratch(
                source.records,
                &(source.masks, source.pictures),
                &mut inuit_soft::Target {
                    pixels,
                    stride: width as usize * 4,
                    width,
                    height,
                },
                scratch,
            ).unwrap();
            let elapsed = start.elapsed();
            std::hint::black_box(pixels);
            elapsed
        };
        for i in 0..110 {
            let (elapsed, band_time) = if i % 2 == 0 {
                (draw(&mut pixels, &mut []), draw(&mut wide, &mut work))
            } else {
                let band = draw(&mut wide, &mut work);
                (draw(&mut pixels, &mut []), band)
            };
            let start = Instant::now();
            let commands = renderer.commit(&source, &texture, width, height).unwrap();
            commands.waitUntilCompleted();
            let completed = start.elapsed();
            assert!(commands.error().is_none());
            if i >= 10 {
                cpu.push(elapsed.as_secs_f64() * 1e6);
                bands.push(band_time.as_secs_f64() * 1e6);
                gpu.push((commands.GPUEndTime() - commands.GPUStartTime()) * 1e6);
                wall.push(completed.as_secs_f64() * 1e6);
            }
        }
        assert!(pixels == wide);
        for times in [&mut cpu, &mut bands, &mut gpu, &mut wall] {
            times.sort_unstable_by(f64::total_cmp);
        }
        let picture = renderer.render(&source, width, height).unwrap();
        let sample = &picture.pixels[..3];
        for (&a, &b) in sample.iter().zip(&pixels) {
            assert!(a.abs_diff(b) <= inuit_gpu::TOLERANCE);
        }
        eprintln!(
            "{name}: minimum Host::with_room {high} bytes, CPU {:.2}, bands {:.2}, GPU {:.2}, submit through completion {:.2} µs, BGR {sample:?}",
            cpu[50], bands[50], gpu[50], wall[50]
        );
        sample.to_vec()
    };
    let plain = measure("companion", SCREEN, false);
    let covered = measure("companion + sheet", &sheet, true);
    assert_ne!(plain, covered);
}

#[test]
#[ignore = "release measurement on a Mac with Metal"]
fn blur_card() {
    use inuit_scene::DrawRecord;

    let renderer = Renderer::new().unwrap();
    let texture = renderer.texture(320, 240).unwrap();
    let viewport = [0., 0., 320., 240.];
    let background = DrawRecord::fill(viewport, viewport, 0x15283cff);
    let card = DrawRecord {
        detail: [24.; 4],
        ..DrawRecord::fill([60., 60., 200., 120.], viewport, 0xfc6257ff)
    };
    let mut pixels = vec![0; 320 * 240 * 4];
    for radius in [0, 4, 12, 24, 64] {
        let begin = DrawRecord {
            op: op::BEGIN,
            extra: radius,
            border: 1.,
            ..DrawRecord::fill(viewport, viewport, 1)
        };
        let records = &[background, begin, card, DrawRecord::end()];
        let source = Source {
            records,
            masks: &[],
            pictures: &[],
            marks: &[],
        };
        let mut scratch = vec![0; inuit_soft::scratch_bytes(records)];
        let mut target = inuit_soft::Target {
            pixels: &mut pixels,
            stride: 320 * 4,
            width: 320,
            height: 240,
        };
        let mut cpu = Vec::new();
        let mut gpu = Vec::new();
        for i in 0..14 {
            target.pixels.fill(0);
            let start = Instant::now();
            inuit_soft::paint_with_scratch(
                records,
                &(source.masks, source.pictures),
                &mut target,
                &mut scratch,
            )
            .unwrap();
            let elapsed = start.elapsed();
            std::hint::black_box(&target.pixels);
            let commands = renderer.commit(&source, &texture, 320, 240).unwrap();
            commands.waitUntilCompleted();
            assert!(commands.error().is_none());
            if i >= 3 {
                cpu.push(elapsed.as_secs_f64() * 1e6);
                gpu.push((commands.GPUEndTime() - commands.GPUStartTime()) * 1e6);
            }
        }
        let picture = renderer.render(&source, 320, 240).unwrap();
        assert_eq!(picture.pixels.len(), pixels.len());
        for image in [&pixels, &picture.pixels] {
            let red = |x: usize| image[(120 * 320 + x) * 4 + 2];
            assert!(red(160) > red(59));
            assert_eq!(red(59) > 0x15, radius > 0);
        }
        let worst = pixels
            .chunks_exact(4)
            .zip(picture.pixels.chunks_exact(4))
            .flat_map(|(a, b)| (0..3).map(move |c| a[c].abs_diff(b[c])))
            .max()
            .unwrap();
        assert!(
            worst <= inuit_gpu::TOLERANCE,
            "radius {radius}: RGB delta {worst}"
        );
        cpu.sort_unstable_by(f64::total_cmp);
        gpu.sort_unstable_by(f64::total_cmp);
        eprintln!(
            "320x240 card radius {radius}: {} scratch bytes, CPU {:.2}, GPU {:.2} µs, max RGB delta {worst}",
            scratch.len(),
            cpu[5],
            gpu[5]
        );
    }
}
