use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint};

#[test]
fn stretching_x_preserves_one_device_pixel_of_coverage_on_both_axes() {
    let viewport = [0., 0., 64., 32.];
    let begin = DrawRecord {
        op: op::BEGIN,
        border: 1.,
        detail: [5.125, 0., 0., 0.],
        ..DrawRecord::fill([0.5, 0., 0., 1.], viewport, 2)
    };
    let draw = |w| DrawRecord::fill([10.25, 8.25, w, 16.], viewport, 0xffffffff);
    let render = |records: &[DrawRecord]| {
        let mut pixels = vec![0; 64 * 32 * 4];
        paint(
            records,
            &[],
            &[],
            &mut Target {
                pixels: &mut pixels,
                width: 64,
                height: 32,
                stride: 256,
            },
        );
        pixels
    };
    let stretched = render(&[begin, draw(20.), DrawRecord::end()]);
    let direct = render(&[draw(40.)]);
    let original = render(&[draw(20.)]);
    for (x, y) in [(10, 16), (18, 8), (50, 16), (18, 24)] {
        let i = (y * 64 + x) * 4;
        assert_eq!(stretched[i], direct[i]);
        if x < 30 && y < 24 {
            assert_eq!(stretched[i], original[i]);
            assert_eq!(stretched[i], 191);
        }
    }
}
