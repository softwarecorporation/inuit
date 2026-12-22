#![cfg(target_os = "macos")]

use inuit_gpu::{Renderer, Source};
use objc2_metal::MTLCommandBuffer;
use std::time::Instant;

#[test]
#[ignore = "release measurement on a Mac with Metal"]
fn turned_card() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let card = include_str!("../../../examples/effects/turned.v7.json");
    let scenes = [0, 12].map(|angle| {
        let ir = card.replace("\"rotate\":12", &format!("\"rotate\":{angle}"));
        host.frame(ir.as_bytes(), b"{}", 160., 140., 1.)
            .unwrap()
            .records
            .to_vec()
    });
    let renderer = Renderer::new().unwrap();
    let texture = renderer.texture(160, 140).unwrap();
    let mut work = vec![0; 256 * 1024];
    let mut pixels = vec![0; 160 * 140 * 4];
    let mut cpu = [Vec::new(), Vec::new()];
    let mut gpu = [Vec::new(), Vec::new()];
    let mut wall = [Vec::new(), Vec::new()];
    for i in 0..110 {
        for n in [i % 2, 1 - i % 2] {
            let source = Source {
                records: &scenes[n],
                masks: &[],
                pictures: &[],
                marks: &[],
            };
            let mut target = inuit_soft::Target {
                pixels: &mut pixels,
                width: 160,
                height: 140,
                stride: 640,
            };
            let start = Instant::now();
            inuit_soft::paint_with_scratch(
                source.records,
                &(source.masks, source.pictures),
                &mut target,
                &mut work,
            )
            .unwrap();
            let elapsed = start.elapsed();
            let at = (31 * 160 + 48) * 4;
            assert_eq!(
                &pixels[at..at + 3],
                if n == 0 {
                    &[56, 44, 22]
                } else {
                    &[71, 82, 236]
                }
            );
            let submitted = Instant::now();
            let commands = renderer.commit(&source, &texture, 160, 140).unwrap();
            commands.waitUntilCompleted();
            let completed = submitted.elapsed();
            assert!(commands.error().is_none());
            if i >= 10 {
                cpu[n].push(elapsed.as_secs_f64() * 1e6);
                gpu[n].push((commands.GPUEndTime() - commands.GPUStartTime()) * 1e6);
                wall[n].push(completed.as_secs_f64() * 1e6);
            }
        }
    }
    for n in 0..2 {
        for (name, times) in [
            ("CPU", &mut cpu[n]),
            ("Metal", &mut gpu[n]),
            ("submit to completion", &mut wall[n]),
        ] {
            times.sort_unstable_by(f64::total_cmp);
            assert!(times[0] > 0.);
            eprintln!(
                "{}° {name} median {:.2} µs, range {:.2}–{:.2}",
                n * 12,
                (times[49] + times[50]) / 2.,
                times[0],
                times[99]
            );
        }
    }
}
