//! Offset in local coordinates. Only the flatness of round edges depends on scale.

use super::{Point, path::Contour};
use crate::ImageError;
use alloc::vec::Vec;
use core::f64::consts::PI;

const TOO_LARGE: ImageError = ImageError::NotSupported("an SVG stroke too large");
const MAX_POINTS: usize = 1 << 20;

pub(super) fn outline(
    paths: &[Contour],
    width: f64,
    cap: &str,
    join: &str,
    limit: f64,
    scale: f64,
) -> Result<Vec<Contour>, ImageError> {
    if !width.is_finite() || !scale.is_finite() || !limit.is_finite() {
        return Err(TOO_LARGE);
    }
    if width <= 0.0 {
        return Ok(Vec::new());
    }
    let radius = width * 0.5;
    let mut stroke = Stroke {
        radius,
        cap,
        join,
        limit,
        steps_per_radian: 2. * libm::sqrt(radius * scale.abs()),
        remaining: MAX_POINTS,
        points: Vec::new(),
        contours: Vec::new(),
    };
    for path in paths {
        let Some(&first) = path.points.first() else {
            continue;
        };
        // Trace the right side in each direction. Closed paths need two
        // oppositely wound rings; open paths connect across both caps.
        if !stroke.side(path.points.iter().copied(), path.closed)? {
            if matches!(cap, "round" | "square") {
                stroke.end(first, [0.0, -1.0])?;
                stroke.end(first, [0.0, 1.0])?;
                stroke.finish()?;
            }
            continue;
        }
        if path.closed {
            stroke.finish()?;
        }
        stroke.side(path.points.iter().rev().copied(), path.closed)?;
        stroke.finish()?;
    }
    Ok(stroke.contours)
}

struct Stroke<'a> {
    radius: f64,
    cap: &'a str,
    join: &'a str,
    limit: f64,
    steps_per_radian: f64,
    remaining: usize,
    points: Vec<Point>,
    contours: Vec<Contour>,
}

impl Stroke<'_> {
    fn finish(&mut self) -> Result<(), ImageError> {
        self.contours.try_reserve(1).map_err(|_| TOO_LARGE)?;
        self.contours.push(Contour {
            points: core::mem::take(&mut self.points),
            closed: true,
        });
        Ok(())
    }

    fn offset(&mut self, p: Point, n: Point) -> Result<(), ImageError> {
        let x = p[0] + self.radius * n[0];
        let y = p[1] + self.radius * n[1];
        if !x.is_finite() || !y.is_finite() || self.remaining == 0 {
            return Err(TOO_LARGE);
        }
        self.remaining -= 1;
        self.points.try_reserve(1).map_err(|_| TOO_LARGE)?;
        self.points.push([x, y]);
        Ok(())
    }

    // False means the whole subpath has zero length.
    fn side(
        &mut self,
        mut points: impl Iterator<Item = Point>,
        closed: bool,
    ) -> Result<bool, ImageError> {
        let Some(start) = points.next() else {
            return Ok(false);
        };
        let mut p = start;
        let mut first = None;
        let mut previous = None;
        for q in points.chain(closed.then_some(start)) {
            if p == q {
                continue;
            }
            let dx = q[0] - p[0];
            let dy = q[1] - p[1];
            let length = libm::hypot(dx, dy);
            if !length.is_finite() || length == 0.0 {
                return Err(TOO_LARGE);
            }
            let normal = [dy / length, -dx / length];
            if let Some(before) = previous {
                self.corner(p, before, normal)?;
            } else {
                first = Some(normal);
            }
            previous = Some(normal);
            p = q;
        }
        let (Some(a), Some(b)) = (previous, first) else {
            return Ok(false);
        };
        if closed {
            self.corner(start, a, b)?;
        } else {
            self.end(p, a)?;
        }
        Ok(true)
    }

    fn end(&mut self, p: Point, [x, y]: Point) -> Result<(), ImageError> {
        if self.cap == "square" {
            self.offset(p, [x - y, y + x])?;
            return self.offset(p, [-x - y, -y + x]);
        }
        self.offset(p, [x, y])?;
        if self.cap == "round" {
            self.arc(p, [x, y], PI)?;
        }
        self.offset(p, [-x, -y])
    }

    fn corner(&mut self, p: Point, a: Point, b: Point) -> Result<(), ImageError> {
        let cross = a[0] * b[1] - a[1] * b[0];
        let dot = a[0] * b[0] + a[1] * b[1];
        if cross == 0.0 && dot > 0.0 {
            return Ok(());
        }
        if cross > 0.0 && self.join == "miter" {
            // The bisector has length 2 cos(turn / 2). Projecting the
            // miter onto either normal must give one stroke radius.
            let x = a[0] + b[0];
            let y = a[1] + b[1];
            let length = libm::hypot(x, y);
            let ratio = 2.0 / length;
            if ratio <= self.limit {
                return self.offset(p, [x / length * ratio, y / length * ratio]);
            }
        }
        self.offset(p, a)?;
        if cross < 0.0 {
            // Keep both segment rectangles on the inside. Intersecting
            // their offset lines can punch holes when a segment is short.
            self.offset(p, [0.0, 0.0])?;
        } else if self.join == "round" {
            self.arc(p, a, libm::atan2(cross.abs(), dot))?;
        }
        self.offset(p, b)
    }

    fn arc(&mut self, p: Point, [x, y]: Point, angle: f64) -> Result<(), ImageError> {
        // Chord error <= radius * step² / 8. Aim for 1/32 pixel, with an
        // even step count to include the tip of a semicircle exactly.
        let halves = libm::ceil(angle * self.steps_per_radian * 0.5) as usize;
        let steps = 2 * halves.clamp(1, 512);
        for i in 1..steps {
            let (sin, cos) = libm::sincos(angle * i as f64 / steps as f64);
            self.offset(p, [x * cos - y * sin, x * sin + y * cos])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covers(paths: &[Contour], [x, y]: Point) -> bool {
        let mut winding = 0;
        for path in paths {
            assert!(path.closed);
            let mut a = *path.points.last().unwrap();
            for &b in &path.points {
                if (a[1] > y) != (b[1] > y) && a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) > x
                {
                    winding += if b[1] > a[1] { 1 } else { -1 };
                }
                a = b;
            }
        }
        winding != 0
    }

    #[test]
    fn caps_extend_along_the_tangent_at_both_ends() {
        let line = [Contour {
            points: vec![[0., 0.], [0., 0.], [0., 6.]],
            closed: false,
        }];
        for cap in ["butt", "square", "round"] {
            let paths = outline(&line, 2., cap, "miter", 4., 8.).unwrap();
            assert_eq!(paths.len(), 1);
            assert!(covers(&paths, [0.8, 3.]));
            for y in [-0.8, 6.8] {
                assert_eq!(covers(&paths, [0., y]), cap != "butt");
                assert_eq!(covers(&paths, [0.8, y]), cap == "square");
            }
        }
    }

    #[test]
    fn closed_stroke_has_a_hole_and_long_miters_fall_back_to_bevels() {
        let rect = [Contour {
            points: vec![[0., 0.], [6., 0.], [6., 6.], [0., 6.], [0., 0.]],
            closed: true,
        }];
        for (join, limit, near, far) in [
            ("miter", 1.42, true, true),
            ("miter", 1.41, false, false),
            ("round", 4., true, false),
            ("bevel", 4., false, false),
        ] {
            let paths = outline(&rect, 2., "square", join, limit, 8.).unwrap();
            assert_eq!(paths.len(), 2);
            assert!(!covers(&paths, [3., 3.]));
            assert!(covers(&paths, [0.8, 0.8]));
            assert_eq!(covers(&paths, [-0.6, -0.6]), near);
            assert_eq!(covers(&paths, [-0.9, -0.9]), far);
        }
    }

    #[test]
    fn zero_length_round_strokes_refine_without_rescaling() {
        let dot = [Contour {
            points: vec![[0., 0.], [0., 0.]],
            closed: false,
        }];
        assert!(
            outline(&dot, 2., "butt", "round", 4., 1.)
                .unwrap()
                .is_empty()
        );
        let small = outline(&dot, 2., "round", "round", 4., 1.).unwrap();
        let large = outline(&dot, 2., "round", "round", 4., 20.).unwrap();
        assert!(large[0].points.len() > small[0].points.len());
        for paths in [small, large] {
            assert!(covers(&paths, [0.9, 0.]));
            assert!(!covers(&paths, [1.1, 0.]));
        }
    }
}
