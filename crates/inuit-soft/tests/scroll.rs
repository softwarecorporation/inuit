use inuit_scene::{DrawRecord, op};
use inuit_soft::{ScrollCache, ScrollWork, Target, repaint_with_scratch, scratch_bytes};
use inuit_text::{MaskPage, RgbaPage};

const W: usize = 97;
const H: usize = 521;
const STRIDE: usize = W * 4 + 13;
const SCREEN: [f32; 4] = [0., 0., W as f32, H as f32];
const AREA: u64 = (W * H) as u64;

fn target(pixels: &mut [u8]) -> Target<'_> {
    Target { pixels, width: W as u32, height: H as u32, stride: STRIDE }
}

fn list([dx, dy]: [f32; 2]) -> Vec<DrawRecord> {
    let mut records = vec![DrawRecord::fill(SCREEN, SCREEN, 0xeef0f3ff)];
    for row in 0..24 {
        let y = row as f32 * 37. + dy;
        let mut button = DrawRecord::fill([dx + 5.25, y + 2.5, 84., 32.], SCREEN, 0xb00cca78 + (row << 16));
        button.detail = [4., 3., 8., 7.];
        button.border = 1.25;
        button.extra = 0x120044cc;
        records.push(button);
        records.push(DrawRecord {
            op: op::BLIT,
            detail: [0., 0., 8., 8.],
            ..DrawRecord::fill([dx + 18., y + 6., 8., 8.], SCREEN, 0x339922ff)
        });
    }
    records
}

fn check(
    cache: &mut ScrollCache<'_>,
    scene: &[DrawRecord],
    offset: [f32; 2],
    mask: &[u8],
    generation: u64,
) -> ScrollWork {
    let masks = [MaskPage { width: 8, height: 8, pixels: mask }];
    let pages: (&[MaskPage], &[RgbaPage]) = (&masks, &[]);
    let mut scratch = vec![0; scratch_bytes(scene)];
    let work = cache.repaint(scene, &pages, offset, generation, &mut scratch).unwrap();
    let mut fresh = vec![0x55; STRIDE * H];
    repaint_with_scratch(None, scene, &pages, &mut target(&mut fresh), &mut scratch).unwrap();
    if let Some(i) = fresh.iter().zip(cache.pixels()).position(|(a, b)| a != b) {
        panic!("{offset:?} {work:?}: byte {i}, expected {}, got {}", fresh[i], cache.pixels()[i]);
    }
    work
}

#[test]
fn changing_picture_bytes_repaint_only_the_bands_the_picture_touches() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = list([0., 0.]);
    history.push(history[0]);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let mut step = |dy: f32, green: u8, show: bool| {
        let offset = [0., dy];
        let mut records = list(offset);
        if show {
            records.push(DrawRecord {
                op: op::IMAGE,
                detail: [0., 0., 1., 1.],
                border: 6.,
                ..DrawRecord::fill([8., 110. + dy, 48., 48.], SCREEN, 0)
            });
        }
        let masks = [MaskPage { width: 8, height: 8, pixels: &[127; 64] }];
        let images = [RgbaPage { width: 1, height: 1, pixels: &[42, green, 128, 192] }];
        let pages: (&[MaskPage], &[RgbaPage]) = (&masks, &images);
        let work = cache.repaint(&records, &pages, offset, 1, &mut []).unwrap();
        let mut fresh = vec![0x55; STRIDE * H];
        repaint_with_scratch(None, &records, &pages, &mut target(&mut fresh), &mut []).unwrap();
        assert!(cache.pixels() == fresh, "{dy} {green} {work:?}");
        work
    };
    step(0., 0, true);
    assert_eq!(step(0., 255, true).repainted, 48 * 48);
    // The picture crosses the seam at content row 128. Only rows 256..521 can move.
    for (dy, green, show) in [(-9., 65, true), (0., 32, false), (-9., 120, true)] {
        assert_eq!(step(dy, green, show).copied, (521 - 256) * 97);
    }
}

#[test]
fn diagonal_scroll_reversal_and_fractional_motion() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = list([0., 0.]);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let mut step = |offset| check(&mut cache, &list(offset), offset, &[127; 64], 1);
    assert_eq!(step([0., 0.]).repainted, AREA);
    assert_eq!(step([0., 0.]), ScrollWork::default());
    for offset in [[-12., -250.], [0., 0.]] {
        let work = step(offset);
        assert_eq!(work.copied, (97 - 12) * (521 - 250));
        assert_eq!(work.copied + work.repainted, AREA);
    }
    assert_eq!(step([-12., -250.5]).copied, 0);
    assert_eq!(step([0., 0.]).copied, 0);
    assert_eq!(step([13., 0.]).copied, 84 * 521);
    assert_eq!(step([-84., 0.]).copied, 0);
}

#[test]
fn packed_bands_move_in_both_directions_across_an_edited_row() {
    fn packed(pixels: &mut [u8]) -> Target<'_> {
        Target { stride: W * 4, ..target(pixels) }
    }
    let mut pixels = vec![0; W * H * 4];
    let mut history = list([0., 0.]);
    let mut cache = ScrollCache::new(packed(&mut pixels), &mut history).unwrap();
    let pages: (&[MaskPage], &[RgbaPage]) = (&[], &[]);
    let mut fresh = vec![0; W * H * 4];
    // The edit is inside content rows [128, 256). At a 129-pixel shift
    // only 127 of those rows overlap the previous frame.
    for (y, painted) in [(0., H), (-5., 133), (0., 133), (-129., 256), (0., 256)] {
        let mut records = list([0., y]);
        if y != 0. { records[11].color = 0x112233ff; }
        let work = cache.repaint(&records, &pages, [0., y], 1, &mut []).unwrap();
        assert_eq!(work.copied, ((H - painted) * W) as u64);
        repaint_with_scratch(None, &records, &pages, &mut packed(&mut fresh), &mut []).unwrap();
        assert!(cache.pixels() == fresh);
    }
}

#[test]
fn rounded_row_clips_move_inside_a_fixed_viewport() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = vec![list([0., 0.])[0]; 74];
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let mut step = |offset: [f32; 2], radius, parent, phase| {
        let mut records = list(offset);
        records.push(DrawRecord::rounded_clip(SCREEN, [10.; 4], 0));
        for row in 0..24 {
            for draw in &mut records[1 + 2 * row..3 + 2 * row] {
                draw.op |= (row as u32 + 2) << 8;
            }
            let rect = [offset[0] + 7. + phase, offset[1] + (row * 37) as f32, 79., 31.];
            records.push(DrawRecord::rounded_clip(rect, [radius, 6., 11., 3.], parent));
        }
        check(&mut cache, &records, offset, &[127; 64], 1)
    };
    step([0., 0.], 8., 1, 0.);
    assert_eq!(step([0., -13.], 8., 1, 0.).copied, 97 * (521 - 20 - 13));
    assert_eq!(step([4., 0.], 8., 1, 0.).copied, (97 - 6 - 4) * (521 - 6 - 13));
    assert_eq!(step([0., -13.], 9., 1, 0.).copied, 0);
    assert_eq!(step([0., 0.], 9., 0, 0.).copied, 0);
    assert_eq!(step([0., -13.], 9., 0, 0.25).copied, 0);
    assert_eq!(step([0., 0.], 9., 0, 0.25).copied, 0);
    step([0., 0.], 8.5, 1, 0.5);
    for y in [-13., 0.] {
        assert_eq!(step([0., y], 8.5, 1, 0.5).copied, 97 * (521 - 20 - 13));
    }
    step([0., 0.], 8.25, 1, 0.5);
    assert_eq!(step([0., -13.], 8.25, 1, 0.5).copied, 0);
}

#[test]
fn nested_rounded_viewports_do_not_leave_stale_scroll_bands() {
    let mask = std::array::from_fn::<_, 64, _>(|i| i as u8 * 4);
    for scale in [1.25, 1.5] {
        let mut pixels = vec![0x55; STRIDE * H];
        let rows = list([0., 0.]);
        let mut history = vec![rows[0]; rows.len() + 2];
        let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
        let mut step = |scroll: f32, radius: Option<f32>| {
            let offset = [0., -scroll * scale];
            let mut records = rows.clone();
            for draw in &mut records[1..] {
                draw.rect[0] *= scale;
                draw.rect[1] = draw.rect[1] * scale + offset[1];
                if draw.op == op::RECT {
                    draw.rect[2] *= scale;
                    draw.rect[3] *= scale;
                    draw.border *= scale;
                    draw.detail = draw.detail.map(|r| r * scale);
                }
                if radius.is_some() {
                    draw.op |= 2 << 8;
                }
            }
            if let Some(r) = radius {
                records.push(DrawRecord::rounded_clip([6.25, 9.5, 83., 491.], [15. * scale; 4], 0));
                records.push(DrawRecord::rounded_clip([3.5, 16.25, 80., 495.], [r * scale; 4], 1));
            }
            check(&mut cache, &records, offset, &mask, 1)
        };
        step(0., None);
        assert!(step(4., None).copied > 0);
        assert_eq!(step(8., Some(6.)).repainted, AREA);
        assert_eq!(step(8., Some(24.)).repainted, AREA);
        // Straight rows are [47, 481) or [53, 475), minus the shift.
        let rows = if scale == 1.25 { 429 } else { 416 };
        for scroll in [4., 8.] {
            let work = step(scroll, Some(24.));
            assert_eq!(work.copied, rows * W as u64);
            assert_eq!(work.repainted, AREA - work.copied);
        }
        assert_eq!(step(7., Some(24.)).copied, 0);
        assert_eq!(step(4., Some(6.)).repainted, AREA);
        // With smaller inner corners the parent now limits both ends.
        let rows = if scale == 1.25 { 447 } else { 440 };
        assert_eq!(step(8., Some(6.)).copied, rows * W as u64);
        step(0., None);
        assert!(step(4., None).copied > 0);
    }
}

#[test]
fn horizontal_scroll_reuses_only_straight_columns_of_nested_clips() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = list([0., 0.]);
    history.extend([history[0]; 2]);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let mask = std::array::from_fn::<_, 64, _>(|i| i as u8 * 4);
    let mut step = |offset, right| {
        let mut records = list(offset);
        for draw in &mut records[1..] {
            draw.op |= 2 << 8;
        }
        records.push(DrawRecord::rounded_clip([3.25, 4., 90., 510.], [8., 8., 12., 12.], 0));
        records.push(DrawRecord::rounded_clip([12.5, 6., 80., 507.], [6., right, 4., 4.], 1));
        check(&mut cache, &records, offset, &mask, 1)
    };
    step([0., 0.], 6.);
    // The child limits the left edge to 19, the parent the right to 81.
    for x in [-5., 0.] {
        let work = step([x, 0.], 6.);
        assert_eq!(work.copied, 57 * H as u64);
        assert_eq!(work.repainted, 40 * H as u64);
    }
    // The inscribed rectangles intersect at [15, 89) × [8, 510).
    for offset in [[-1., -1.], [0., 0.]] {
        assert_eq!(step(offset, 6.).copied, 73 * 501);
    }
    assert_eq!(step([0., 0.], 5.).copied, 0);
    // Only the child has unequal top corners. Its inset rows are [8, 511).
    assert_eq!(step([3., 0.], 5.).copied, 62 * 503);
    assert_eq!(step([3., -4.], 5.).copied, 74 * 498);
    assert_eq!(step([68., -4.], 5.).copied, 0);
    step([0., 0.], 40.);
    assert_eq!(step([1., 1.], 40.).copied, 64 * 491);
}

#[test]
fn fixed_viewport_edges_in_row_gaps_allow_reuse() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = list([0., 0.]);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let mask = std::array::from_fn::<_, 64, _>(|i| i as u8 * 4);
    let mut step = |dy, height, mask: &[u8], generation| {
        let offset = [0., dy];
        let mut records = list(offset);
        for draw in &mut records[1..] {
            draw.clip = [21.25, 37.25, 60., height];
        }
        check(&mut cache, &records, offset, mask, generation)
    };
    step(0., 443.5, &mask, 1);
    for dy in [-1., 0.] {
        let work = step(dy, 443.5, &mask, 1);
        assert_eq!(work, ScrollWork { copied: 520 * 97, repainted: 97, bands_reused: 5 });
    }
    // Cut through the last visible button and its mask, inside content band 384..512.
    assert_eq!(step(-1., 416., &mask, 1).repainted, 129 * 97);
    assert_eq!(step(0., 416., &mask, 1).repainted, 129 * 97);
    assert_eq!(step(-1., 416., &[255; 64], 2).repainted, AREA);
}

#[test]
fn mask_origin_crossing_zero_and_fractional_clip_changes_are_not_hits() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = list([0., 0.]);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let mask = std::array::from_fn::<_, 64, _>(|i| i as u8 * 4);
    for step in 0..3 {
        let offset = [0., -(step as f32)];
        let mut records = list(offset);
        records[2].rect[1] = 0.75 + offset[1];
        records[17].clip[0] = if step == 2 { 35.75 } else { 35.25 };
        let work = check(&mut cache, &records, offset, &mask, 1);
        if step != 0 {
            assert!((1..520 * 97).contains(&work.copied));
        }
    }
}

#[test]
fn changing_one_row_without_motion_keeps_small_damage_and_resize_starts_cold() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = list([0., 0.]);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let mut records = list([0., 0.]);
    check(&mut cache, &records, [0., 0.], &[200; 64], 1);
    records[2].color = 0x000000ff;
    assert_eq!(check(&mut cache, &records, [0., 0.], &[200; 64], 1).repainted, 64);
    let mut cache = ScrollCache::new(Target { height: 8, ..target(&mut pixels) }, &mut history).unwrap();
    let pages: (&[MaskPage], &[RgbaPage]) = (&[], &[]);
    let rect = [0., 0., W as f32, 8.];
    let base = DrawRecord::fill(rect, rect, 0xff1122ff);
    assert_eq!(cache.repaint(&[base], &pages, [0., -1.], 1, &mut []).unwrap().repainted, W as u64 * 8);
    for row in cache.pixels().chunks_exact(STRIDE).take(8) {
        assert!(row[..4 * W].chunks_exact(4).all(|p| p == [0x22, 0x11, 0xff, 0xff]));
    }
}

#[test]
fn invalidate_only_the_bands_touched_by_an_edit_clip_or_cover() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = list([0., 0.]);
    history.push(history[0]);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let mut mask = [100; 64];
    check(&mut cache, &list([0., 0.]), [0., 0.], &mask, 1);
    for i in 1..=5 {
        let offset = [0., -12. * i as f32];
        let mut records = list(offset);
        if i == 1 {
            records[7].color = 0x43219888;
        } // crosses content row 128
        if i == 2 {
            records[17].clip = [30.5, 8., 22., 440.];
        }
        if i == 3 {
            records.push(DrawRecord::fill([0., 300., 97., 80.], SCREEN, 0x888888ff));
        }
        let work = check(&mut cache, &records, offset, &mask, 1);
        if i == 1 {
            assert_eq!(work.copied, (521 - 256) * 97);
        }
        if i < 5 {
            assert!((1..509 * 97).contains(&work.copied));
        } else {
            assert_eq!(work.copied, 509 * 97);
        }
    }
    mask.fill(255);
    let next = [0., -72.];
    assert_eq!(check(&mut cache, &list(next), next, &mask, 2).repainted, AREA);
    cache.invalidate();
    assert_eq!(check(&mut cache, &list(next), next, &mask, 2).repainted, AREA);
}

#[test]
fn groups_repair_damage_but_never_move_bands_or_skip_validation() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut scene = [
        DrawRecord::fill(SCREEN, SCREEN, 0x112233ff),
        DrawRecord { op: op::BEGIN, border: 0.8, extra: 2, ..DrawRecord::fill(SCREEN, [32., 0., 60., 200.], 1) },
        DrawRecord::fill([25., 63., 7., 8.], SCREEN, 0xff0080ff),
        DrawRecord::end(),
    ];
    let mut history = scene;
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let pages: (&[MaskPage], &[RgbaPage]) = (&[], &[]);
    let offset = [0., 0.];
    assert_eq!(check(&mut cache, &scene, offset, &[], 1).repainted, AREA);
    let saved = cache.pixels().to_vec();
    scene[2].color = 0x00ff00ff;
    let edit = check(&mut cache, &scene, [0., -1.], &[], 1);
    assert_eq!(edit, ScrollWork { repainted: 21 * 22, ..Default::default() });
    assert!(cache.pixels() != saved);
    assert_eq!(check(&mut cache, &scene, offset, &[], 1), ScrollWork::default());
    let saved = cache.pixels().to_vec();
    let needed = scratch_bytes(&scene);
    assert_eq!(cache.repaint(&scene, &pages, offset, 1, &mut vec![0; needed - 1]).unwrap_err().needed, needed);
    assert!(cache.pixels() == saved);
    assert_eq!(check(&mut cache, &scene, offset, &[], 1).repainted, AREA);
    // Signed zero compares equal to zero but is invalid in a reserved word.
    scene[1].detail[0] = -0.;
    assert_eq!(cache.repaint(&scene, &pages, offset, 1, &mut []).unwrap(), ScrollWork::default());
    assert!(cache.pixels() == saved);
    scene[1].detail[0] = 0.;
    assert_eq!(check(&mut cache, &scene, offset, &[], 1).repainted, AREA);
    assert_eq!(check(&mut cache, &scene, offset, &[], 2).repainted, AREA);

    let mut flat = [scene[0], DrawRecord::rounded_clip(SCREEN, [4.; 4], 0)];
    assert_eq!(check(&mut cache, &flat, offset, &[], 2).repainted, AREA);
    flat[1].border = -0.;
    assert_eq!(cache.repaint(&flat, &pages, offset, 2, &mut []).unwrap(), ScrollWork::default());
    flat[1].border = 0.;
    assert_eq!(check(&mut cache, &flat, offset, &[], 2).repainted, AREA);
}

#[test]
fn short_storage_and_failed_blur_do_not_publish_a_frame() {
    let mut pixels = vec![0x55; STRIDE * H];
    let mut history = list([0., 0.]);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut history).unwrap();
    let scene = list([0., 0.]);
    check(&mut cache, &scene, [0., 0.], &[100; 64], 1);
    let saved = cache.pixels().to_vec();
    let group = [
        DrawRecord { op: op::BEGIN, border: 1., extra: 2, ..DrawRecord::fill(SCREEN, SCREEN, 1) },
        scene[1],
        DrawRecord::end(),
    ];
    let pages: (&[MaskPage], &[RgbaPage]) = (&[], &[]);
    assert_eq!(cache.repaint(&group, &pages, [0., -1.], 1, &mut []).unwrap_err().needed, scratch_bytes(&group));
    assert!(cache.pixels() == saved);
    assert_eq!(check(&mut cache, &scene, [0., 0.], &[100; 64], 1).repainted, AREA);
    assert_eq!(check(&mut cache, &group, [0., -2.], &[], 1).repainted, AREA);
    let mut cache = ScrollCache::new(target(&mut pixels), &mut []).unwrap();
    for offset in [[0., 0.], [0., -12.]] {
        assert_eq!(check(&mut cache, &list(offset), offset, &[100; 64], 1).repainted, AREA);
    }
    assert!(ScrollCache::new(target(&mut pixels[..100]), &mut []).is_none());
    assert!(ScrollCache::new(Target { stride: usize::MAX, ..target(&mut pixels) }, &mut []).is_none());
}
