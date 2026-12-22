//! Compare partial occlusion with the same draws submitted one at a time.

use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint, paint_with_scratch, scratch_bytes};
use inuit_text::{MaskPage, RgbaPage};

fn scene(w: u32, h: u32) -> [DrawRecord; 4] {
    let (w, h) = (w as f32, h as f32);
    let screen = [0., 0., w, h];
    [
        DrawRecord::fill(screen, screen, 0x1728_39ff),
        DrawRecord {
            detail: [13., 4., 11., 2.],
            ..DrawRecord::fill([0.25, 1.5, w - 2., h - 2.], screen, 0xaf39_57a0)
        },
        DrawRecord::fill(screen, screen, 0x50d9_3450),
        DrawRecord::fill(
            [w / 8. + 0.25, 3.75, w * 0.75, h - 6.],
            [3.5, 6.25, w - 5., h - 8.],
            0x436c_ceff,
        ),
    ]
}

fn draw(records: &[DrawRecord], target: &mut Target<'_>, separate: bool) {
    if separate {
        for record in records {
            paint(std::slice::from_ref(record), &[], &[], target);
        }
    } else {
        paint(records, &[], &[], target);
    }
}

#[test]
fn partial_cover_preserves_edges_and_translucent_ink() {
    let mut records = scene(127, 83);
    let cover = records[3];
    for last in [
        cover,
        DrawRecord {
            color: 0x436c_cefe,
            ..cover
        },
        DrawRecord {
            detail: [10., 2., 7., 15.],
            ..cover
        },
        DrawRecord {
            border: 3.,
            extra: 0xff00_0080,
            ..cover
        },
    ] {
        records[3] = last;
        let render = |separate| {
            let mut pixels = vec![91; 512 * 83];
            let mut target = Target {
                pixels: &mut pixels,
                stride: 512,
                width: 127,
                height: 83,
            };
            draw(&records, &mut target, separate);
            pixels
        };
        assert!(render(false) == render(true));
    }
}

#[test]
fn clipped_strips_sample_the_original_image() {
    let [base, _, _, cover] = scene(127, 83);
    let picture = DrawRecord {
        op: op::IMAGE, detail: [0., 0., 2., 2.], color: 0, ..base
    };
    let images = [RgbaPage {
        width: 2, height: 2,
        pixels: &[255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 255, 255, 0, 192],
    }];
    let render = |separate| {
        let mut pixels = vec![0; 127 * 83 * 4];
        let mut target = Target { pixels: &mut pixels, stride: 127 * 4, width: 127, height: 83 };
        if separate {
            paint(&[picture], &[], &images, &mut target);
            paint(&[cover], &[], &images, &mut target);
        } else {
            paint(&[picture, cover], &[], &images, &mut target);
        }
        pixels
    };
    let expected = render(true);
    assert_ne!(expected[..4], expected[expected.len() - 4..]);
    assert!(render(false) == expected);
}

#[test]
fn a_cover_inside_a_blur_only_hides_its_siblings() {
    let [base, mut ink, tint, cover] = scene(127, 83);
    // Splitting a wide clipped row can leave two spans shorter than the native clip path.
    ink.op |= 3 << 8;
    let begin = DrawRecord {
        op: op::BEGIN,
        extra: 3,
        border: 0.6,
        color: 1,
        ..base
    };
    // A constant gradient draws the same pixels but cannot act as a cover.
    let render = |mut last: DrawRecord, rounded| {
        if rounded {
            last.op |= 2 << 8;
        }
        let records = [
            base,
            begin,
            ink,
            tint,
            last,
            DrawRecord::end(),
            DrawRecord::linear_gradient([0.; 4], cover.color, cover.color),
            DrawRecord::rounded_clip(cover.rect, [20.; 4], 0),
            DrawRecord::rounded_clip([4.25, 2.75, 119.5, 76.5], [22., 13., 8., 19.], 0),
        ];
        let mut pixels = vec![0; 127 * 83 * 4];
        let mut target = Target {
            pixels: &mut pixels,
            stride: 127 * 4,
            width: 127,
            height: 83,
        };
        let pages: (&[MaskPage], &[RgbaPage]) = (&[], &[]);
        paint_with_scratch(&records, &pages, &mut target, &mut vec![0; scratch_bytes(&records)]).unwrap();
        pixels
    };
    let control = DrawRecord {
        op: op::EFFECT,
        color: 0,
        ..cover
    };
    let square = render(cover, false);
    let rounded = render(cover, true);
    assert!(square != rounded);
    assert!(square == render(control, false));
    assert!(rounded == render(control, true));
}

#[test]
#[ignore = "time release builds with --ignored --nocapture"]
fn partly_obscured_frame() {
    use std::{hint::black_box, time::Instant};
    let records = scene(960, 540);
    let mut pixels = vec![0; 960 * 540 * 4];
    let mut target = Target {
        pixels: &mut pixels,
        stride: 960 * 4,
        width: 960,
        height: 540,
    };
    draw(&records, &mut target, true);
    let expected = target.pixels.to_vec();
    const FRAMES: u32 = 5;
    for i in 0..14 {
        let separate = i % 2 == 0;
        target.pixels.fill(0);
        let start = Instant::now();
        for _ in 0..FRAMES {
            draw(black_box(&records), &mut target, separate);
            black_box(&target.pixels);
        }
        let ms = start.elapsed().as_secs_f64() * 1000. / f64::from(FRAMES);
        assert!(target.pixels == expected);
        println!("separate={separate} {ms:.3} ms/frame");
    }
}
