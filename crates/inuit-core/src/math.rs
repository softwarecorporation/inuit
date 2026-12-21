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
    if value < 0.0 {
        -floor(-value + 0.5)
    } else {
        floor(value + 0.5)
    }
}

/// The square root of `value`, for `value` of zero or more.
///
/// This is three steps of Newton's method after a first estimate taken from the
/// bits of the float, so it needs no mathematics library.
pub fn sqrt(value: f32) -> f32 {
    if !(value > 0.0) {
        return 0.0;
    }
    let bits = value.to_bits();
    let first = f32::from_bits((bits >> 1).wrapping_add(0x1fbd_1df5));
    let step = |guess: f32| (guess + value / guess) * 0.5;
    let one = step(first);
    let two = step(one);
    step(two)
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
    fn sqrt_matches_the_hardware_result_to_within_one_part_in_a_million() {
        for value in [0.0, 0.25, 2.0, 9.0, 0.5, 1e-4, 12345.0] {
            let mine = sqrt(value);
            let theirs = f32::sqrt(value);
            assert!((mine - theirs).abs() <= theirs * 1e-6, "{value}: {mine} against {theirs}");
        }
        assert_eq!(sqrt(-1.0), 0.0);
    }
}
