// Current size, track weight, child request and resulting size.
pub fn singles(mut check: impl FnMut(f32, f32, f32, f32)) {
    check(8., 0., 12., 8.);
    check(8., -1., 5., 8.);
    check(8., 0.5, 5., 8.);
    // Adding the rounded shortfall ends one float below the request.
    check(0.3, -1., 1.4, f32::from_bits(1.4f32.to_bits() - 1));
    check(0.3, 2., 1.4, 1.4);
    check(0., f32::MAX, f32::MAX, f32::MAX);
    check(0., f32::from_bits(1), f32::from_bits(1), f32::from_bits(1));
    for weight in [-1., 1.] {
        check(1., weight, f32::NAN, 1.);
        check(1., weight, f32::INFINITY, f32::INFINITY);
        check(f32::INFINITY, weight, f32::INFINITY, f32::INFINITY);
    }
}

// Child size, gap count, gap length and occupied length in the span.
pub fn contributions(mut check: impl FnMut([f32; 4], bool, usize, f32)) {
    let span = [42.5, 3., 1.25, 8.75];
    check(span, true, 2, 30.);
    check(span, false, 2, 15.);
    check(span, false, 0, 0.);
    check([1., 0., 8., 0.], true, 0, 1.);
    check([1., 2., 0.125, 0.25], false, 3, 0.5 / 3.);
    check([2., 3., 1., 0.], true, 0, 0.);
    check([9., 2., 1., 8.], false, 2, 0.);
    check([f32::MAX, 2., f32::MAX, 0.], true, 0, 0.);
    check([f32::INFINITY, 1., 1., f32::INFINITY], false, 1, 0.);
}

// The totals after the first scan: rigid length including gaps, auto length,
// fraction weight, natural length of a fraction and number of auto tracks.
pub fn cases(mut check: impl FnMut([f32; 5], Option<f32>, Option<f32>, f32, bool)) {
    check([f32::INFINITY, 7.75, 0., 0., 1.], None, Some(1.), 0., true);
    check([0.25, 0., 2.75, 9.5, 0.], Some(f32::MAX), None, 0., false);
    check([13., 30.25, 0., 0., 2.], Some(16.25), None, 50., true);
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
                for minimum in [-4., 0., 15.125, 32., 100.] {
                    for wrap in [false, true] {
                        check(totals, fixed, limit, minimum, wrap);
                    }
                }
            }
        }
    }
}
