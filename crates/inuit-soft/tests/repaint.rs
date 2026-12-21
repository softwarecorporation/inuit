use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint, repaint};
use inuit_text::{MaskPage, RgbaPage};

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
