//! A rectangle in device pixels.

/// `x` and `y` are the top left corner. `w` and `h` are the width and height.
///
/// A point is inside when `x <= px < x + w` and `y <= py < y + h`, so two boxes
/// that share an edge cover every pixel exactly once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// The rectangle at the origin with no size.
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    /// A rectangle from its top left corner and its size.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// The edge on the right.
    pub fn right(self) -> f32 {
        self.x + self.w
    }

    /// The edge at the bottom.
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    /// True when the rectangle has no area.
    pub fn is_empty(self) -> bool {
        !(self.w > 0.0 && self.h > 0.0)
    }

    /// True when the point is inside the rectangle.
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    /// The part the two rectangles share, or `None` when they do not meet.
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right > x && bottom > y {
            Some(Self { x, y, w: right - x, h: bottom - y })
        } else {
            None
        }
    }

    /// The rectangle moved to `x` and `y`.
    pub fn moved_to(self, x: f32, y: f32) -> Self {
        Self { x, y, ..self }
    }

    /// The rectangle grown by `dx` and `dy` on every side.
    pub fn inflated(self, dx: f32, dy: f32) -> Self {
        Self { x: self.x - dx, y: self.y - dy, w: self.w + 2.0 * dx, h: self.h + 2.0 * dy }
    }
}

/// Clamps `value` between `low` and `high`.
pub fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// The largest whole number that is not greater than `value`.
///
/// The core does not call `floor`, because on a target with no C library that
/// call needs a function from the C mathematics library.
pub fn floor(value: f32) -> f32 {
    // At 2^23 the spacing between consecutive f32 values reaches one.
    if value.abs() >= 8_388_608.0 {
        return value;
    }
    let whole = value as i32 as f32;
    if whole > value {
        whole - 1.0
    } else {
        whole
    }
}

/// The smallest whole number that is not less than `value`.
pub fn ceil(value: f32) -> f32 {
    -floor(-value)
}

/// The nearest whole number to `value`. Halfway cases go away from zero.
pub fn round(value: f32) -> f32 {
    let magnitude = value.abs();
    let whole = floor(magnitude);
    let nearest = if magnitude - whole >= 0.5 { whole + 1.0 } else { whole };
    if value < 0.0 { -nearest } else { nearest }
}

/// The square root of `value`, for `value` of zero or more.
pub fn sqrt(value: f32) -> f32 {
    if value > 0.0 {
        // Scalar f32_sqrt is unstable in no_std. LLVM folds this one live
        // lane into f32.sqrt, or keeps four lanes for vectorized loops.
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            use core::arch::wasm32::{f32x4_extract_lane, f32x4_splat, f32x4_sqrt};
            f32x4_extract_lane::<0>(f32x4_sqrt(f32x4_splat(value)))
        }
        #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
        libm::sqrtf(value)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_on_the_right_and_bottom_edges_are_outside() {
        let rect = Rect::new(10.0, 20.0, 5.0, 5.0);
        assert!(rect.contains(10.0, 20.0));
        assert!(!rect.contains(15.0, 20.0));
        assert!(!rect.contains(10.0, 25.0));
    }

    #[test]
    fn floor_and_round_work_below_zero() {
        assert_eq!(floor(3.7), 3.0);
        assert_eq!(floor(-3.0), -3.0);
        assert_eq!(floor(-3.2), -4.0);
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -3.0);
    }

    #[test]
    fn sqrt_rounds_like_hardware_at_border_and_exponent_boundaries() {
        assert_eq!(sqrt(f32::from_bits(0x427b014a)).to_bits(), 0x40fd7d7f);
        for exponent in 0..=254 {
            for fraction in [0, 1, 0x3fffff, 0x7fffff] {
                let value = f32::from_bits(exponent << 23 | fraction);
                assert_eq!(sqrt(value).to_bits(), value.sqrt().to_bits(), "{value}");
            }
        }
        assert_eq!(sqrt(f32::INFINITY), f32::INFINITY);
        assert_eq!(sqrt(-1.0), 0.0);
    }
}
