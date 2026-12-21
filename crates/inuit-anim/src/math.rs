//! Only the ranges needed by the spring, without a system maths library.

use core::f64::consts::{FRAC_PI_2, LN_2};

pub fn sqrt(x: f64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    // Halving the biased exponent gives Newton's method a close first guess.
    let mut y = f64::from_bits((x.to_bits() >> 1) + (1023 << 51));
    for _ in 0..5 {
        y = (y + x / y) * 0.5;
    }
    y
}

/// exp(-x) for nonnegative x. The fast root can decay long before the slow one.
pub fn decay(x: f64) -> f64 {
    if x >= 708.0 {
        return 0.0;
    }
    // Strip off a power of two so the series sees at most half of ln(2).
    let n = (x / LN_2 + 0.5) as u64;
    let r = n as f64 * LN_2 - x;
    let mut sum = 1.0;
    for i in (1..=13).rev() {
        sum = 1.0 + r * sum / i as f64;
    }
    f64::from_bits((1023 - n) << 52) * sum
}

pub fn sin_cos(angle: f64) -> (f64, f64) {
    // Reduce to the nearest quadrant. Both series then need only |x| <= pi/4.
    let quadrant = (angle / FRAC_PI_2 + 0.5) as u32;
    let x = angle - quadrant as f64 * FRAC_PI_2;
    let mut sin = 1.0;
    let mut cos = 1.0;
    for i in (1..=8).rev() {
        let n = 2 * i;
        sin = 1.0 - x * x * sin / (n * (n + 1)) as f64;
        cos = 1.0 - x * x * cos / (n * (n - 1)) as f64;
    }
    let sin = x * sin;
    match quadrant % 4 {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}
