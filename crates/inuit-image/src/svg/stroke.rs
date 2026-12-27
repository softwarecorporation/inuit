//! Offset in local coordinates. Only the flatness of round edges depends on scale.

use super::path::{self, Contour};
use super::{INVALID, Node, Point, Style, length};
use crate::ImageError;
use alloc::vec::Vec;
use core::f64::consts::PI;

const TOO_LARGE: ImageError = ImageError::NotSupported("an SVG stroke too large");
const MAX_POINTS: usize = 1 << 20;

fn dash_length(value: &str, viewport: Point, diagonal: &mut Option<f64>) -> Result<f64, ImageError> {
    if let Some(number) = value.strip_suffix('%') {
        let percent = number.parse().map_err(|_| INVALID)?;
        let base = *diagonal.get_or_insert_with(|| path::normalized_diagonal(viewport));
        let span = path::percentage(percent, base)?;
        if span == 0. && percent != 0. {
            return Err(TOO_LARGE);
        }
        return Ok(span);
    }
    let number = value.strip_suffix("px").unwrap_or(value);
    if number.ends_with('%') || number.ends_with(|c: char| c.is_ascii_alphabetic()) {
        return Err(ImageError::NotSupported(
            "SVG dash units other than numbers, px or percentages",
        ));
    }
    length(value)
}

pub(super) struct Pattern {
    lengths: Vec<f64>,
    start: (usize, f64),
}

impl Pattern {
    pub(super) fn parse(
        node: &Node, style: &Style, viewport: Point, paths: &mut [Contour],
    ) -> Result<Option<Self>, ImageError> {
        let (text, offset) = (style.dashes, style.dash_offset);
        if text.eq_ignore_ascii_case("none") {
            return Ok(None);
        }
        let path_length = node.attr("pathLength");
        let mut diagonal = None;
        let mut lengths = Vec::new();
        let mut period = 0.;
        let mut percentages = false;
        for group in text.split(',') {
            if group.trim().is_empty() {
                return Err(INVALID);
            }
            for token in group.split_ascii_whitespace() {
                let span = dash_length(token, viewport, &mut diagonal)?;
                if span < 0. {
                    return Err(INVALID);
                }
                if lengths.len() == 262_144 {
                    return Err(TOO_LARGE);
                }
                lengths.try_reserve(1).map_err(|_| TOO_LARGE)?;
                // Spans cannot be negative. Mark resolved percentages in place
                // until the cycle is in local units, without a second buffer.
                let relative = path_length.is_some() && token.ends_with('%') && span != 0.;
                lengths.push(if relative { -span } else { span });
                percentages |= relative;
                period += span;
            }
        }
        if period == 0. {
            return Ok(None);
        }
        if node.name == "rect" {
            // Rounded rectangles are sampled from the right, but SVG
            // measures dashes from the left end of the top edge.
            for path in paths.iter_mut() {
                if let Some((start, _)) = path.points.iter().enumerate().min_by(|(_, a), (_, b)| {
                    a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0]))
                }) {
                    path.points.rotate_left(start);
                }
            }
        }
        let mut offset_value = dash_length(offset, viewport, &mut diagonal)?;
        percentages |= offset.ends_with('%') && offset_value != 0.;
        let mut calibration = path_length.map(|v| Self::measure(paths, v)).transpose()?;
        // SVG 2 §9.6.1 exempts percentages. Mixed cycles need one common
        // unit before offset reduction; numeric cycles retain author phase.
        if percentages && let Some((measured, author)) = calibration.take() {
            let factor = if measured == 0. { 1. } else { measured / author.abs() };
            if !offset.ends_with('%') && offset_value != 0. {
                offset_value *= factor;
                if !offset_value.is_finite() || offset_value == 0. {
                    return Err(TOO_LARGE);
                }
            }
            period = inuit_inaug::svg_dash_cycle(&mut lengths, factor);
        } else if lengths.len() % 2 == 1 {
            period *= 2.;
        }
        if !period.is_finite() || period <= 0. {
            return Err(TOO_LARGE);
        }
        let mut phase = libm::fmod(offset_value, period);
        if phase < 0. {
            phase += period;
        }
        let start = inuit_inaug::svg_dash_phase(&lengths, phase);
        let mut pattern = Self { lengths, start };
        if let Some((measured, author)) = calibration {
            pattern.calibrate(measured, author)?;
        }
        Ok(Some(pattern))
    }

    fn measure(paths: &[Contour], value: &str) -> Result<(f64, f64), ImageError> {
        let author = value.trim().parse::<f64>().map_err(|_| INVALID)?;
        if !author.is_finite() || author < 0. {
            return Err(INVALID);
        }
        // Measure the same local edges as dashed(), including Z but never M.
        let mut measured = 0.;
        for path in paths {
            let Some((&start, rest)) = path.points.split_first() else {
                continue;
            };
            let mut a = start;
            for b in rest.iter().copied().chain(path.closed.then_some(start)) {
                measured += libm::hypot(b[0] - a[0], b[1] - a[1]);
                a = b;
            }
        }
        if !measured.is_finite() {
            return Err(TOO_LARGE);
        }
        Ok((measured, author))
    }

    fn calibrate(&mut self, measured: f64, author: f64) -> Result<(), ImageError> {
        if measured == 0. {
            return Ok(());
        }
        // A full progress ring must close with a join. Subtracting every
        // chord from their rounded sum can otherwise leave a tiny gap.
        if self.start.0 % 2 == 0 && self.start.1 > 0. && self.start.1 >= author {
            self.start.1 = f64::INFINITY;
            return Ok(());
        }
        // Phase is already reduced in author units. SVG 2 makes positive
        // distances infinite at pathLength=0, while zero caps stay at zero.
        let factor = if author == 0. { f64::INFINITY } else { measured / author };
        for span in self.lengths.iter_mut().chain([&mut self.start.1]) {
            if *span > 0. {
                *span *= factor;
                if *span == 0. || (!span.is_finite() && author != 0.) {
                    return Err(TOO_LARGE);
                }
            }
        }
        Ok(())
    }
}

pub(super) fn outline(
    paths: &[Contour],
    width: f64,
    cap: &str,
    join: &str,
    limit: f64,
    scale: f64,
    pattern: Option<&Pattern>,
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
    let mut transitions = MAX_POINTS;
    for path in paths {
        if let Some(pattern) = pattern {
            stroke.dashed(path, pattern, &mut transitions)?;
        } else {
            stroke.trace(&path.points, path.closed)?;
        }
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
    fn dashed(
        &mut self,
        path: &Contour,
        pattern: &Pattern,
        budget: &mut usize,
    ) -> Result<(), ImageError> {
        let Some((&start, rest)) = path.points.split_first() else {
            return Ok(());
        };
        let (mut slot, mut left) = pattern.start;
        let mut run = Vec::new();
        let mut head = Vec::new();
        let mut first = true;
        let mut a = start;
        let mut normal = [0., -1.];
        for b in rest.iter().copied().chain(path.closed.then_some(start)) {
            if a == b {
                continue;
            }
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let distance = libm::hypot(dx, dy);
            if !distance.is_finite() || distance == 0. {
                return Err(TOO_LARGE);
            }
            normal = [dy / distance, -dx / distance];
            let mut at = 0.;
            let mut p = a;
            while at < distance {
                let end = left >= distance - at;
                let next = if end { distance } else { at + left };
                if left > 0. && next == at {
                    return Err(TOO_LARGE);
                }
                let q = if end {
                    b
                } else {
                    let t = next / distance;
                    [a[0] + dx * t, a[1] + dy * t]
                };
                if slot % 2 == 0 && left == 0. && run.is_empty() {
                    // Zero-length painted entries still have oriented caps.
                    self.dot(p, normal)?;
                } else if slot % 2 == 0 && next != at {
                    run.try_reserve(2).map_err(|_| TOO_LARGE)?;
                    if run.is_empty() {
                        run.push(p);
                    }
                    run.push(q);
                }
                if end {
                    left -= distance - at;
                    break;
                }
                // Charge gaps and zero lengths too, even when a butt cap
                // emits no outline points. Never restart the budget at M.
                *budget = budget.checked_sub(1).ok_or(TOO_LARGE)?;
                if first && path.closed {
                    head = core::mem::take(&mut run);
                } else if !run.is_empty() {
                    self.trace(&run, false)?;
                    run.clear();
                }
                first = false;
                slot += 1;
                left = pattern.lengths[slot % pattern.lengths.len()];
                at = next;
                p = q;
            }
            a = b;
        }
        if first && slot % 2 == 0 {
            return self.trace(&path.points, path.closed);
        }
        if !path.closed && slot % 2 == 1 && left == 0. {
            // The next painted interval begins exactly at the endpoint.
            self.dot(a, normal)?;
        }
        // Join across Z only when paint reaches the seam from both sides.
        run.try_reserve(head.len()).map_err(|_| TOO_LARGE)?;
        run.extend(head);
        self.trace(&run, false)
    }

    fn dot(&mut self, p: Point, [x, y]: Point) -> Result<(), ImageError> {
        if matches!(self.cap, "round" | "square") {
            self.end(p, [x, y])?;
            self.end(p, [-x, -y])?;
            self.finish()?;
        }
        Ok(())
    }

    // Trace the right side in each direction. Closed paths need two
    // oppositely wound rings; open paths connect across both caps.
    fn trace(&mut self, points: &[Point], closed: bool) -> Result<(), ImageError> {
        let Some(&first) = points.first() else {
            return Ok(());
        };
        if !self.side(points.iter().copied(), closed)? {
            return self.dot(first, [0., -1.]);
        }
        if closed {
            self.finish()?;
        }
        self.side(points.iter().rev().copied(), closed)?;
        self.finish()
    }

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
            let paths = outline(&line, 2., cap, "miter", 4., 8., None).unwrap();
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
            let paths = outline(&rect, 2., "square", join, limit, 8., None).unwrap();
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
            outline(&dot, 2., "butt", "round", 4., 1., None)
                .unwrap()
                .is_empty()
        );
        let small = outline(&dot, 2., "round", "round", 4., 1., None).unwrap();
        let large = outline(&dot, 2., "round", "round", 4., 20., None).unwrap();
        assert!(large[0].points.len() > small[0].points.len());
        for paths in [small, large] {
            assert!(covers(&paths, [0.9, 0.]));
            assert!(!covers(&paths, [1.1, 0.]));
        }
    }
}
