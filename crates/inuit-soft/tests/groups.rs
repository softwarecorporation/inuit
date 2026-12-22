use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint, repaint};
use inuit_text::{MaskPage, RgbaPage};

const SCREEN: [f32; 4] = [0., 0., 35., 11.];
const STRIDE: usize = 35 * 4 + 3;

fn begin() -> DrawRecord {
    DrawRecord { op: op::BEGIN, border: 0.5, ..DrawRecord::fill(SCREEN, SCREEN, 1) }
}

fn end() -> DrawRecord {
    DrawRecord { op: op::END, ..DrawRecord::fill([0.; 4], [0.; 4], 0) }
}

fn target(pixels: &mut [u8]) -> Target<'_> {
    Target { pixels, stride: STRIDE, width: 35, height: 11 }
}

#[test]
fn a_solid_child_does_not_hide_the_background_below_the_group() {
    let blue = DrawRecord::fill(SCREEN, SCREEN, 0x0000_ffff);
    let red = DrawRecord::fill(SCREEN, SCREEN, 0xff00_00ff);
    let mut records = [blue, begin(), red, end()];
    let mut starts = [0, 1, 2];
    assert_eq!(inuit_scene::compact(&mut records, &mut starts), 4);
    assert_eq!(starts, [0, 1, 2]);
    let mut pixels = [0; STRIDE * 11];
    paint(&records, &[], &[], &mut target(&mut pixels));
    assert_eq!(&pixels[..4], &[127, 0, 128, 255]);
}

#[test]
fn overlapping_children_fade_once_across_tiles_and_partial_rows() {
    let blue = DrawRecord::fill(SCREEN, SCREEN, 0x0000_ffff);
    let red = DrawRecord::fill([0., 0., 25., 11.], SCREEN, 0xff00_00ff);
    let green = DrawRecord::fill([13., 0., 22., 11.], SCREEN, 0x00ff_00ff);
    let mut pixels = [42; STRIDE * 11];
    paint(&[blue, begin(), red, green, end()], &[], &[], &mut target(&mut pixels));
    for row in pixels.chunks_exact(STRIDE) {
        for (x, pixel) in row.chunks_exact(4).enumerate() {
            let expected = if x < 13 { [127, 0, 128, 255] } else { [127, 128, 0, 255] };
            assert_eq!(pixel, expected);
        }
        assert_eq!(&row[140..], &[42; 3]);
    }
}

#[test]
fn nested_groups_preserve_partial_alpha_and_apply_inherited_clips() {
    let outer = DrawRecord { op: op::BEGIN | (1 << 8), ..begin() };
    let inner = DrawRecord { clip: [0., 0., 30.25, 11.], ..begin() };
    let red = DrawRecord::fill(SCREEN, SCREEN, 0xff00_0080);
    let clip = DrawRecord::rounded_clip(SCREEN, [5.; 4], 0);
    let mut pixels = [64; STRIDE * 11];
    let records = [outer, inner, red, end(), end(), clip];
    paint(&records, &[], &[], &mut target(&mut pixels));
    let pages: (&[MaskPage<'_>], &[RgbaPage<'_>]) = (&[], &[]);
    for bytes in [1024, 1032, 1401, 4096] {
        let mut wide = [64; STRIDE * 11];
        let mut work = vec![42; bytes + 2];
        inuit_soft::paint_with_scratch(&records, &pages, &mut target(&mut wide), &mut work[1..=bytes]).unwrap();
        assert_eq!(wide, pixels);
        assert_eq!((work[0], work[bytes + 1]), (42, 42));
    }
    let at = |x: usize, y: usize| &pixels[y * STRIDE + x * 4..y * STRIDE + x * 4 + 4];
    // Red and alpha are both 128, then 64, then 32 over the existing pixels.
    assert_eq!(at(29, 9), &[56, 56, 88, 255]);
    assert_eq!(at(30, 9), &[64; 4]);
    assert_eq!(at(0, 0), &[64; 4]);
}

#[test]
fn moving_end_repairs_unchanged_draws_that_enter_the_group() {
    let mark = DrawRecord::fill([1., 1., 1., 1.], SCREEN, 0xffff_ffff);
    let red = DrawRecord::fill([23., 7., 5., 3.], SCREEN, 0xff00_00ff);
    let old = [begin(), mark, end(), red, mark];
    let new = [begin(), mark, mark, red, end()];
    let pages: (&[MaskPage<'_>], &[RgbaPage<'_>]) = (&[], &[]);
    let mut pixels = [0; STRIDE * 11];
    paint(&old, &[], &[], &mut target(&mut pixels));
    repaint(Some(&old), &new, &pages, &mut target(&mut pixels));
    let mut fresh = [0; STRIDE * 11];
    paint(&new, &[], &[], &mut target(&mut fresh));
    assert_eq!(pixels, fresh);
}
