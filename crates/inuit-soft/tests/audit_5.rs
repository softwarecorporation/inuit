//! Audit finding 5: mask coordinates must be checked before narrowing to a page index.

use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint};
use inuit_text::MaskPage;

#[test]
fn a_mask_origin_beyond_the_page_leaves_the_target_untouched() {
    let mut pixels = [17; 8];
    let mut target = Target { pixels: &mut pixels, stride: 8, width: 2, height: 1 };
    let mask = MaskPage { width: 1, height: 1, pixels: &[255] };
    let draw = DrawRecord {
        op: op::BLIT,
        detail: [2_147_483_648.0, 0., 1., 1.],
        ..DrawRecord::fill([1., 0., 1., 1.], [0., 0., 2., 1.], 0xffff_ffff)
    };
    paint(&[draw], &[mask], &[], &mut target);
    assert_eq!(pixels, [17; 8]);
}
