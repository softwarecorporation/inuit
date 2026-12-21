#![cfg(target_os = "macos")]

use inuit_gpu::{Renderer, Source, TOLERANCE};
use inuit_scene::{DrawRecord, op};
use inuit_text::RgbaPage;

#[test]
fn successive_metal_frames_match_full_repaints() {
    if objc2_metal::MTLCreateSystemDefaultDevice().is_none() {
        eprintln!("Skipping damage parity: no Metal device");
        return;
    }
    let renderer = Renderer::new().unwrap();
    let clip = [5., 4., 22., 16.];
    let layer = DrawRecord::fill([2., 2., 20., 20.], clip, 0xff331180);
    let image = DrawRecord {
        op: op::IMAGE,
        rect: [8., 6., 24., 12.],
        detail: [0., 0., 1., 1.],
        ..layer
    };
    for (case, caret, red, width, height) in [
        ("initial", Some(10.), 20, 32, 24),
        ("unchanged", Some(10.), 20, 32, 24),
        ("moved", Some(18.), 20, 32, 24),
        ("removed", None, 20, 32, 24),
        ("page only", None, 230, 32, 24),
        ("resized", None, 230, 40, 28),
    ] {
        let mut records = vec![layer, image];
        if let Some(x) = caret {
            records.push(DrawRecord::fill([x, 3., 1., 18.], clip, 0xffffffff));
        }
        let source = Source {
            records: &records,
            masks: &[],
            marks: &[],
            pictures: &[RgbaPage {
                width: 1,
                height: 1,
                pixels: &[red, 100, 200, 160],
            }],
        };
        let actual = renderer.render(&source, width, height).unwrap();
        let fresh = Renderer::new()
            .unwrap()
            .render(&source, width, height)
            .unwrap();
        let stride = width as usize * 4;
        let mut soft = vec![0; stride * height as usize];
        inuit_soft::paint(
            &records,
            source.masks,
            source.pictures,
            &mut inuit_soft::Target {
                width,
                height,
                stride,
                pixels: &mut soft,
            },
        );
        assert_eq!(actual.pixels.len(), soft.len(), "{case}");
        assert_eq!(fresh.pixels.len(), soft.len(), "{case}");
        for (i, pixel) in actual.pixels.chunks_exact(4).enumerate() {
            assert_eq!(pixel, &fresh.pixels[i * 4..i * 4 + 4], "{case} pixel {i}");
            for channel in 0..3 {
                let expected = soft[i * 4 + channel];
                assert!(
                    pixel[channel].abs_diff(expected) <= TOLERANCE,
                    "{case} pixel {i} channel {channel}: {} vs {expected}",
                    pixel[channel]
                );
            }
        }
    }
}
