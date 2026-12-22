// The totals after the first scan: rigid length including gaps, auto length,
// fraction weight, natural length of a fraction and number of auto tracks.
pub fn cases(mut check: impl FnMut([f32; 5], Option<f32>, Option<f32>, bool)) {
    check([f32::INFINITY, 7.75, 0., 0., 1.], None, Some(1.), true);
    check([0.25, 0., 2.75, 9.5, 0.], Some(f32::MAX), None, false);
    check([13., 30.25, 0., 0., 2.], Some(16.25), None, true);
    for gap in [0., 0.625, 1.1] {
        for totals in [
            [0.; 5],
            [0., 7.75, 0., 0., 1.],
            [gap + 12.25 + 12.25, 0., 0., 0., 0.],
            [gap, 30.25, 0., 0., 2.],
            [3. * gap + 12.25, 7.75, 2.75, 9.5, 1.],
            [2. * gap, 22.5, 2.75, 9.5, 1.],
        ] {
            for (fixed, limit) in [
                (None, None), (None, Some(0.)), (None, Some(15.125)), (None, Some(89.)),
                (Some(4.), None), (Some(63.75), Some(2.)),
            ] {
                for wrap in [false, true] {
                    check(totals, fixed, limit, wrap);
                }
            }
        }
    }
}
