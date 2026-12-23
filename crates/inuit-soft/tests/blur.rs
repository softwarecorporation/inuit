use inuit_core::scratch::Full;
use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint_with_scratch, repaint_with_scratch, scratch_bytes};
use inuit_text::{MaskPage, RgbaPage};

const W: usize = 133;
const H: usize = 85;
const SCREEN: [f32; 4] = [0., 0., W as f32, H as f32];
const PAGES: (&[MaskPage<'_>], &[RgbaPage<'_>]) = (&[], &[]);

fn begin(radius: u32, opacity: f32) -> DrawRecord {
    DrawRecord { op: op::BEGIN, extra: radius, border: opacity, ..DrawRecord::fill(SCREEN, SCREEN, 1) }
}

fn target(pixels: &mut [u8]) -> Target<'_> {
    Target { pixels, stride: W * 4, width: W as u32, height: H as u32 }
}

#[test]
fn repair_at_a_tile_corner_reads_clean_pixels_outside_the_damage() {
    let frame = |color| {
        [
            begin(2, 1.),
            DrawRecord::fill(SCREEN, SCREEN, 0xff49_1fff),
            DrawRecord::fill([63., 63., 3., 3.], SCREEN, color),
            DrawRecord::end(),
        ]
    };
    let old = frame(0x00ff_00ff);
    let new = frame(0x0000_ffff);
    let mut scratch = vec![99; scratch_bytes(&new)];
    let mut pixels = vec![0; W * H * 4];
    paint_with_scratch(&old, &PAGES, &mut target(&mut pixels), &mut scratch).unwrap();
    let area = repaint_with_scratch(Some(&old), &new, &PAGES, &mut target(&mut pixels), &mut scratch).unwrap();
    // Three pixels, one antialias margin and six pixels of influence each side.
    assert_eq!(area, 17 * 17);
    let mut fresh = vec![0; W * H * 4];
    paint_with_scratch(&new, &PAGES, &mut target(&mut fresh), &mut scratch).unwrap();
    assert!(pixels == fresh);

    // Average each channel independently, including transparent edges.
    let mut bgr = vec![[31u32, 73, 255]; W * H];
    for y in 63..66 {
        bgr[y * W + 63..y * W + 66].fill([255, 0, 0]);
    }
    for _ in 0..3 {
        for horizontal in [true, false] {
            let source = bgr.clone();
            for (i, value) in bgr.iter_mut().enumerate() {
                let (x, y) = (i % W, i / W);
                for (c, channel) in value.iter_mut().enumerate() {
                    let sum: u32 = if horizontal {
                        (x.saturating_sub(2)..=(x + 2).min(W - 1)).map(|j| source[y * W + j][c]).sum()
                    } else {
                        (y.saturating_sub(2)..=(y + 2).min(H - 1)).map(|j| source[j * W + x][c]).sum()
                    };
                    *channel = (sum + 2) / 5;
                }
            }
        }
    }
    for (i, expected) in bgr.into_iter().enumerate() {
        assert_eq!(pixels[4 * i..4 * i + 3], expected.map(|v| v as u8), "at {}, {}", i % W, i / W);
    }
}

#[test]
fn opacity_on_both_sides_of_blur_preserves_spill_and_clips_only_the_result() {
    let blur = DrawRecord { clip: [32., 0., 60., H as f32], ..begin(1, 1.) };
    let records = [
        begin(0, 0.5),
        blur,
        begin(0, 0.5),
        DrawRecord::fill([0., 0., 32., H as f32], SCREEN, 0xff00_00ff),
        DrawRecord::end(),
        DrawRecord::end(),
        DrawRecord::end(),
    ];
    let mut scratch = vec![0; scratch_bytes(&records)];
    let mut pixels = vec![0; W * H * 4];
    paint_with_scratch(&records, &PAGES, &mut target(&mut pixels), &mut scratch).unwrap();
    let at = |x: usize| &pixels[4 * (40 * W + x)..4 * (40 * W + x + 1)];
    assert_eq!(at(31), &[0; 4]);
    // Three radius-one horizontal averages of a 128-to-zero step give 47.
    assert_eq!(at(32), &[0, 0, 24, 255]);
    assert_eq!(at(35), &[0; 4]);
    scratch.resize(scratch.len() + 4096, 99);
    let mut wide = vec![0; W * H * 4];
    paint_with_scratch(&records, &PAGES, &mut target(&mut wide), &mut scratch).unwrap();
    assert!(wide == pixels);
}

#[test]
fn siblings_share_the_largest_tile_and_short_scratch_never_changes_output() {
    let white = DrawRecord::fill(SCREEN, SCREEN, 0xffff_ffff);
    let records = [white, begin(1, 1.), white, DrawRecord::end(), begin(64, 1.), white, DrawRecord::end()];
    assert_eq!(scratch_bytes(&[begin(0, 0.5), white, DrawRecord::end()]), 0);
    let needed = scratch_bytes(&records);
    assert_eq!(needed, 4 * 448 * 449);
    let mut scratch = vec![0; needed - 1];
    let mut pixels = vec![13; W * H * 4];
    let mut output = target(&mut pixels);
    assert_eq!(paint_with_scratch(&records, &PAGES, &mut output, &mut scratch), Err(Full { needed }));
    assert_eq!(repaint_with_scratch(None, &records, &PAGES, &mut output, &mut scratch), Err(Full { needed }));
    assert!(output.pixels.iter().all(|&v| v == 13));
    scratch.push(0);
    paint_with_scratch(&records, &PAGES, &mut output, &mut scratch).unwrap();
    assert!(output.pixels.iter().all(|&v| v == 255));
}
