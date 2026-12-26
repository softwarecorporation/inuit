use inuit_scene::{DrawRecord, mesh::sample, op};
use inuit_soft::{Target, paint, scratch_bytes};

const BOX: [f32; 4] = [0., 0., 8., 8.];
const RED: u32 = 0xff0000ff;
const BLUE: u32 = 0x0000ffff;

fn mesh(count: u8) -> DrawRecord {
    DrawRecord {
        op: op::MESH,
        detail: [1., 1., 16., f32::from(count)],
        extra: 1,
        ..DrawRecord::fill(BOX, BOX, 0)
    }
}

fn face(id: u32, color: u32, [ax, ay, az, bx, by, bz, cx, cy, cz]: [f32; 9]) -> DrawRecord {
    DrawRecord {
        op: op::TRIANGLE,
        detail: [cz, f32::from_bits(id), 0., 0.],
        extra: 1,
        ..DrawRecord::fill([ax, ay, az, bx], [by, bz, cx, cy], color)
    }
}

fn render(records: &[DrawRecord]) -> [u32; 64] {
    let mut pixels = [0; 256];
    let mut target = Target {
        pixels: &mut pixels,
        width: 8,
        height: 8,
        stride: 32,
    };
    paint(records, &[], &[], &mut target);
    core::array::from_fn(|i| u32::from_le_bytes(pixels.as_chunks::<4>().0[i]).rotate_left(8))
}

#[test]
fn crossing_faces_win_on_opposite_sides_in_either_order() {
    // Same projected triangle, opposite winding and depth slopes.
    let a = face(7, RED, [-1., -1., 1., 4., -4., 4., 0., 2., 2.]);
    let b = face(9, BLUE, [1., -1., 1., -4., -4., 4., 0., 2., 2.]);
    let draw = mesh(2);
    let fill = DrawRecord::fill(BOX, BOX, 0xffffffff);
    let records = [fill, draw, a, b];
    assert_eq!(scratch_bytes(&records), 0);
    let pixels = render(&records);
    assert_eq!(pixels, render(&[fill, draw, b, a]));
    assert_eq!(pixels[18], RED);
    assert_eq!(pixels[21], BLUE);
    assert_eq!(pixels[63], fill.color);
    assert_eq!(sample(&draw, &[a, b], 2.5, 2.5), Some((7, RED)));
    assert_eq!(sample(&draw, &[a, b], 5.5, 2.5), Some((9, BLUE)));
    assert_eq!(sample(&draw, &[a, b], 4., 4.), Some((7, RED)));
    assert_eq!(sample(&draw, &[b, a], 4., 4.), Some((9, BLUE)));
}

#[test]
fn moving_only_a_vertex_repaints_the_retained_mesh() {
    let mut records = [
        mesh(1),
        face(1, RED, [-1., -1., 1., 1., -1., 1., 0., 1., 1.]),
    ];
    let old = records;
    records[1].clip[3] = -0.5;
    let mut pixels = [0; 256];
    let mut target = Target {
        pixels: &mut pixels,
        width: 8,
        height: 8,
        stride: 32,
    };
    paint(&old, &[], &[], &mut target);
    let at = (4 * 8 + 4) * 4;
    assert_eq!(target.pixels[at + 2], 255);
    let pages: (&[inuit_text::MaskPage<'_>], &[inuit_text::RgbaPage<'_>]) = (&[], &[]);
    inuit_soft::repaint(Some(&old), &records, &pages, &mut target);
    assert_eq!(target.pixels[at + 2], 0);
}

#[test]
fn face_crossing_the_eye_is_clipped_at_inclusive_depth_planes() {
    // On z = 2 + x the centre ray hits near, and two pixels right hits far.
    let table = [face(
        1,
        RED,
        [-16., -16., -14., 16., -16., 18., 0., 16., 2.],
    )];
    let draw = DrawRecord {
        detail: [1., 2., 4., 1.],
        ..mesh(1)
    };
    assert_eq!(sample(&draw, &table, 3., 4.), None);
    assert_eq!(sample(&draw, &table, 4., 4.), Some((1, RED)));
    assert_eq!(sample(&draw, &table, 6., 4.), Some((1, RED)));
    assert_eq!(sample(&draw, &table, 7., 4.), None);
}

#[test]
fn flat_faces_keep_the_exact_depth_of_their_vertices() {
    let draw = DrawRecord {
        rect: [0., 0., 13., 11.],
        detail: [0.7, 0.1, 0.2, 1.],
        ..mesh(1)
    };
    // In a reconstructed intersection, t times dz can round onto the plane.
    for (z, visible) in [(0.1f32.next_down(), false), (0.1, true), (0.2, true), (0.2f32.next_up(), false)] {
        let table = [face(1, RED, [-0.1, -0.1, z, 0.1, -0.1, z, 0., 0.1, z])];
        assert_eq!(sample(&draw, &table, 6.5, 5.5).is_some(), visible, "z={z}");
        if !visible {
            assert_eq!(sample(&draw, &table, 3.5, 2.5), None, "z={z}");
        }
    }
}

#[test]
fn focal_factor_uses_the_short_axis_and_respects_the_rounded_half_open_box() {
    let table = [face(3, BLUE, [-2., -2., 2., 2., -2., 2., 0., 2., 2.])];
    let mut draw = DrawRecord {
        rect: [2., 1., 8., 4.],
        ..mesh(1)
    };
    assert_eq!(sample(&draw, &table, 3., 1.), None);
    draw.detail[0] = 2.;
    assert_eq!(sample(&draw, &table, 3., 1.), Some((3, BLUE)));
    assert_eq!(sample(&draw, &table, 6., 5.), None);
    draw.border = 2.;
    assert_eq!(sample(&draw, &table, 3., 1.), None);
}

#[test]
fn sparse_bounds_preserve_the_last_face_and_near_plane_crossings() {
    let mut records = [face(2, BLUE, [-2., -2., 20., 2., -2., 20., 0., 2., 20.]); 65];
    records[0] = mesh(64);
    records[1] = face(1, RED, [-4., -4., -1., 6., -4., 5., 0., 6., 5.]);
    records[64] = face(64, BLUE, [-0.5, -0.5, 1., 0.5, -0.5, 1., 0., 0.5, 1.]);
    let pixels = render(&records);
    assert!(pixels.contains(&BLUE) && pixels.contains(&RED));
    for (i, color) in pixels.into_iter().enumerate() {
        let x = (i % 8) as f32 + 0.5;
        let y = (i / 8) as f32 + 0.5;
        assert_eq!(
            color,
            sample(&records[0], &records[1..], x, y).map_or(0, |hit| hit.1)
        );
    }
}

#[test]
fn mapped_mesh_tests_both_clips_locally_then_resumes_painter_order() {
    let begin = DrawRecord {
        op: op::BEGIN,
        border: 1.,
        detail: [-2., 0., 0., 0.],
        ..DrawRecord::fill([1., 0., 0., 1.], BOX, 2)
    };
    let draw = DrawRecord {
        op: op::MESH | (1 << 8),
        color: 1,
        clip: [0., 0., 4., 8.],
        ..mesh(1)
    };
    let clip = DrawRecord::rounded_clip(BOX, [4.; 4], 0);
    let triangle = face(1, RED, [-8., -8., 2., 8., -8., 2., 0., 8., 2.]);
    let overlay = DrawRecord::fill([5., 0., 1., 1.], BOX, BLUE);
    let pixels = render(&[begin, draw, DrawRecord::end(), overlay, clip, triangle]);
    assert_eq!(&pixels[2..7], &[0, 0, RED, BLUE, 0]);
}
