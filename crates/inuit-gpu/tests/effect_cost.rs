//! One draw per pass. Keep the solid box rounded so Metal cannot turn it into a clear.
#![cfg(target_os = "macos")]

use inuit_gpu::{Renderer, Source};
use inuit_scene::{DrawRecord, op};
use objc2_metal::MTLCommandBuffer;
use std::time::Instant;

#[test]
#[ignore = "release measurement on a Mac with Metal"]
fn one_rounded_box() {
    let renderer = Renderer::new().unwrap();
    let texture = renderer.texture(256, 128).unwrap();
    let rect = [0., 0., 256., 128.];
    let solid = DrawRecord { detail: [16.; 4], ..DrawRecord::fill(rect, rect, 0xec565cff) };
    let gradient = [DrawRecord { op: op::EFFECT, color: 0, ..solid },
        DrawRecord::linear_gradient(rect, solid.color, 0xffc65eff)];
    for _ in 0..5 {
        for records in [&[solid][..], &gradient] {
            let source = Source { records, masks: &[], pictures: &[], marks: &[] };
            let mut pixels = vec![0; 256 * 128 * 4];
            let mut cpu = Vec::new();
            let mut gpu = Vec::new();
            let mut wall = Vec::new();
            for i in 0..110 {
                let start = Instant::now();
                inuit_soft::paint(records, &[], &[], &mut inuit_soft::Target {
                    pixels: &mut pixels, stride: 1024, width: 256, height: 128,
                });
                let elapsed = start.elapsed();
                std::hint::black_box(&pixels);
                let start = Instant::now();
                let commands = renderer.commit(&source, &texture, 256, 128).unwrap();
                commands.waitUntilCompleted();
                let completed = start.elapsed();
                assert!(commands.error().is_none());
                if i >= 10 {
                    cpu.push(elapsed.as_secs_f64() * 1e6);
                    gpu.push((commands.GPUEndTime() - commands.GPUStartTime()) * 1e6);
                    wall.push(completed.as_secs_f64() * 1e6);
                }
                pixels.fill(0);
            }
            let picture = renderer.render(&source, 256, 128).unwrap();
            let sample = |x: usize| &picture.pixels[(64 * 256 + x) * 4..][..3];
            assert_eq!(sample(32) == sample(224), records.len() == 1);
            for times in [&mut cpu, &mut gpu, &mut wall] { times.sort_unstable_by(f64::total_cmp); }
            eprintln!("op {}: CPU {:.2}, GPU {:.2}, submit through completion {:.2} µs", records[0].op, cpu[50], gpu[50], wall[50]);
        }
    }
}
