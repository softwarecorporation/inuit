use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint, paint_from, repaint};
use inuit_text::{MaskPage, RgbaPage};

#[test]
fn removing_a_mark_rebuilds_even_an_almost_opaque_background_from_zero() {
    let screen = [0., 0., 12., 5.];
    let fill = DrawRecord::fill(screen, screen, 0x1234_56ff);
    let mark = DrawRecord::fill([9., 0., 3., 2.], screen, 0xffff_ffff);
    let pages: (&[MaskPage], &[RgbaPage]) = (&[], &[]);
    for background in [
        fill,
        DrawRecord { color: 0x1234_56fe, ..fill },
        DrawRecord { rect: [0., 0., 11.75, 5.], ..fill },
        DrawRecord { clip: [0., 0., 11.5, 5.], ..fill },
        DrawRecord { detail: [2.; 4], ..fill },
        DrawRecord { border: 1., ..fill },
    ] {
        let old = [background, mark];
        let mut bytes = [0xa5; 51 * 5];
        for row in bytes.chunks_exact_mut(51) { row[..48].fill(0); }
        let mut fresh = bytes;
        let mut target = Target { pixels: &mut bytes, stride: 51, width: 12, height: 5 };
        paint_from(&old, &pages, &mut target);
        assert_eq!(repaint(Some(&old), &[background], &pages, &mut target), 4 * 3);
        paint_from(&[background], &pages, &mut Target { pixels: &mut fresh, stride: 51, width: 12, height: 5 });
        assert_eq!(bytes, fresh, "{background:?}");
    }
}

#[test]
fn movement_removal_overlap_and_new_image_bytes_match_full_replay() {
    let clip = [0.25, 1.5, 77.75, 36.25];
    let background = DrawRecord::fill([0., 0., 80., 40.], clip, 0xabcdefff);
    let mut tile = DrawRecord::fill([2.25, 8.75, 18., 16.], clip, 0xff002288);
    tile.detail = [0., 2., 3., 4.];
    tile.border = 1.25;
    tile.extra = 0xff00ffff;
    let overlay = DrawRecord::fill([15., 4., 37., 20.], clip, 0x11223380);
    let picture =
        DrawRecord { op: op::IMAGE, detail: [0., 0., 1., 1.], ..DrawRecord::fill([9., 7., 11., 12.], clip, 0) };
    let stride = 80 * 4 + 7;
    let mut pixels = vec![0xaa; stride * 40];
    let mut old = None::<Vec<DrawRecord>>;
    for (step, x) in [2.25, 33.5, 33.5, -6., 42., 67., 67.].into_iter().enumerate() {
        tile.rect[0] = x;
        let mut records = vec![background, tile, picture, overlay];
        if step == 4 {
            records.swap(1, 3);
        }
        if step >= 5 {
            records.remove(1);
        }
        let rgba = [200, 10 * step as u8, 55, 180];
        let images = [RgbaPage { width: 1, height: 1, pixels: &rgba }];
        let masks: &[MaskPage] = &[];
        let area = repaint(
            old.as_deref(),
            &records,
            &(masks, &images[..]),
            &mut Target { pixels: &mut pixels, stride, width: 80, height: 40 },
        );
        if step > 0 {
            assert!((1..3200).contains(&area));
        }
        let mut expected = vec![0xaa; stride * 40];
        for row in expected.chunks_exact_mut(stride) {
            row[..320].fill(0);
        }
        paint(&records, masks, &images, &mut Target { pixels: &mut expected, stride, width: 80, height: 40 });
        assert!(pixels == expected, "step {step}");
        old = Some(records);
    }
}

#[test]
fn a_repaint_changes_no_pixel_outside_the_damage() {
    // An opaque box of 100 by 40 with corners of radius 10. On row 5, white
    // marks at x=25 and x=75 do not change, and the mark between them does.
    let screen = [0.0, 0.0, 100.0, 40.0];
    let background = DrawRecord { detail: [10.0; 4], ..DrawRecord::fill(screen, screen, 0x0000_00ff) };
    let mark = |x: f32, width: f32, color: u32| DrawRecord { rect: [x, 5.0, width, 1.0], detail: [0.0; 4], color, ..background };
    let frame = |color| [background, mark(25.0, 1.0, 0xffff_ffff), mark(75.0, 1.0, 0xffff_ffff), mark(41.0, 18.0, color)];
    let (old, new) = (frame(0xff00_00ff), frame(0x00ff_00ff));
    let pages: (&[MaskPage<'_>], &[RgbaPage<'_>]) = (&[], &[]);
    let mut pixels = vec![0; 400 * 40];
    let mut target = Target { pixels: &mut pixels, stride: 400, width: 100, height: 40 };
    paint_from(&old, &pages, &mut target);
    // The damage holds the mark that changed, with the margin of a rectangle.
    assert_eq!(repaint(Some(&old), &new, &pages, &mut target), 20 * 3);
    let mut fresh = vec![0; 400 * 40];
    paint_from(&new, &pages, &mut Target { pixels: &mut fresh, stride: 400, width: 100, height: 40 });
    assert_eq!(pixels, fresh, "a target painted again must equal one painted fresh");
}

#[test]
fn effect_table_damage_depends_on_colour_bits_not_float_equality() {
    let screen = [0.0, 0.0, 16.0, 8.0];
    let frame = |x, from| {
        let draw = DrawRecord { op: op::EFFECT, ..DrawRecord::fill([x, 2.0, 4.0, 2.0], screen, 0) };
        [draw, DrawRecord::linear_gradient([0.0, 0.0, 4.0, 0.0], from, 0xffff_ffff)]
    };
    // White encodes a NaN. Transparent black and dark red encode positive and negative zero.
    let old = frame(2.0, 0);
    let moved = frame(3.0, 0);
    let changed = frame(3.0, 0x8000_0000);
    let pages: (&[MaskPage<'_>], &[RgbaPage<'_>]) = (&[], &[]);
    let mut pixels = [0; 16 * 8 * 4];
    let mut target = Target { pixels: &mut pixels, stride: 64, width: 16, height: 8 };
    paint_from(&old, &pages, &mut target);
    assert_eq!(repaint(Some(&old), &old, &pages, &mut target), 0);
    assert_eq!(repaint(Some(&old), &moved, &pages, &mut target), 7 * 4);
    assert_eq!(repaint(Some(&moved), &changed, &pages, &mut target), 16 * 8);
    let mut fresh = [0; 16 * 8 * 4];
    paint_from(&changed, &pages, &mut Target { pixels: &mut fresh, stride: 64, width: 16, height: 8 });
    assert_eq!(pixels, fresh);
}

#[test]
fn unknown_clip_shape_prevents_drawing_and_damage_clear() {
    let screen = [0., 0., 8., 8.];
    let records = [
        DrawRecord::fill(screen, screen, 0xffff_ffff),
        DrawRecord { color: 99, ..DrawRecord::rounded_clip(screen, [4.; 4], 0) },
    ];
    let pages: (&[MaskPage<'_>], &[RgbaPage<'_>]) = (&[], &[]);
    let mut pixels = [42; 8 * 8 * 4];
    let mut target = Target { pixels: &mut pixels, stride: 32, width: 8, height: 8 };
    paint_from(&records, &pages, &mut target);
    assert_eq!(target.pixels, &[42; 8 * 8 * 4]);
    assert_eq!(repaint(None, &records, &pages, &mut target), 0);
    assert_eq!(pixels, [42; 8 * 8 * 4]);
}

#[test]
fn only_damage_inside_a_transform_needs_the_whole_viewport() {
    let screen = [0., 0., 64., 32.];
    let alpha = DrawRecord { op: op::BEGIN, border: 0.6, ..DrawRecord::fill(screen, screen, 1) };
    let map = DrawRecord { color: 2, rect: [1., 0., 0., 1.], detail: [-20., 0., 0., 0.], ..alpha };
    let ink = DrawRecord::fill([8., 6., 5., 7.], screen, 0x112233ff);
    let end = DrawRecord::end();
    let check = |old: &[DrawRecord], new: &[DrawRecord], full: bool| {
        let mut pixels = [0; 64 * 32 * 4];
        let mut target = Target { width: 64, height: 32, stride: 256, pixels: &mut pixels };
        let mut rgba = [255, 0, 0, 255];
        paint(old, &[], &[RgbaPage { width: 1, height: 1, pixels: &rgba }], &mut target);
        rgba[1] = 255;
        let images = [RgbaPage { width: 1, height: 1, pixels: &rgba }];
        let pages: (&[MaskPage], &[RgbaPage]) = (&[], &images);
        let mut fresh = [0; 64 * 32 * 4];
        paint_from(new, &pages, &mut Target { width: 64, height: 32, stride: 256, pixels: &mut fresh });
        assert!(target.pixels != fresh);
        assert_eq!(repaint(Some(old), new, &pages, &mut target), if full { 64 * 32 } else { 7 * 9 });
        assert!(target.pixels == fresh);
    };
    for (outer, inner) in [(alpha, map), (map, alpha)] {
        let old = [outer, inner, ink, end, ink, end];
        let mut edited = old;
        edited[4].color = 0xff2233ff;
        check(&old, &edited, outer == map);
        let mut moved = old;
        moved.swap(3, 4);
        check(&old, &moved, true);
        let picture = DrawRecord { op: op::IMAGE, color: 0, detail: [0., 0., 1., 1.], ..ink };
        let scene = [outer, inner, picture, end, end];
        check(&scene, &scene, true);
    }
}
