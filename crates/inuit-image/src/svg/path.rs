//! SVG geometry stays in user units. Only the subdivision tolerance uses the scale.

use super::{INVALID, Node, Point};
use crate::ImageError;
use alloc::vec::Vec;
use core::f64::consts::{FRAC_PI_2, TAU};

const LIMIT: ImageError = ImageError::NotSupported("SVG geometry too large");

#[derive(Default)]
pub(super) struct Contour {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
}

fn push<T>(out: &mut Vec<T>, value: T) -> Result<(), ImageError> {
    out.try_reserve(1).map_err(|_| LIMIT)?;
    out.push(value);
    Ok(())
}

struct Input<'a>(&'a str);

impl Input<'_> {
    fn peek(&self) -> Option<u8> {
        self.0.bytes().next()
    }

    fn take(&mut self) {
        self.0 = &self.0[1..]; // Only called for an ASCII byte.
    }

    fn separator(&mut self) -> Result<(), ImageError> {
        self.0 = self.0.trim_start();
        if let Some(rest) = self.0.strip_prefix(',') {
            self.0 = rest.trim_start();
            if !matches!(self.peek(), Some(b'0'..=b'9' | b'+' | b'-' | b'.')) {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn digits(&mut self) {
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.take();
        }
    }

    fn number(&mut self) -> Result<f64, ImageError> {
        let start = self.0;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.take();
        }
        // Short integers are exact. Longer runs may wrap, so parse those
        // from the original text along with fractions and exponents.
        let unsigned = self.0;
        let mut integer = 0u32;
        while let Some(d @ b'0'..=b'9') = self.peek() {
            integer = integer.wrapping_mul(10).wrapping_add((d - b'0') as u32);
            self.take();
        }
        if (1..=9).contains(&(unsigned.len() - self.0.len()))
            && !matches!(self.peek(), Some(b'.' | b'e' | b'E'))
        {
            self.separator()?;
            let value = f64::from(integer);
            return Ok(if start.starts_with('-') { -value } else { value });
        }
        if self.peek() == Some(b'.') {
            self.take();
            self.digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.take();
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.take();
            }
            self.digits();
        }
        let value = start[..start.len() - self.0.len()]
            .parse::<f64>()
            .map_err(|_| INVALID)?;
        self.separator()?;
        if !value.is_finite() {
            return Err(INVALID);
        }
        Ok(value)
    }

    // Arc flags can touch one another and the following coordinate.
    fn flag(&mut self) -> Result<bool, ImageError> {
        let flag = match self.peek() {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(INVALID),
        };
        self.take();
        self.separator()?;
        Ok(flag)
    }

    fn point(&mut self, origin: Point) -> Result<Point, ImageError> {
        finite([origin[0] + self.number()?, origin[1] + self.number()?])
    }
}

pub(super) fn numbers<'a>(s: &str, values: &'a mut [f64]) -> Result<&'a [f64], ImageError> {
    let mut input = Input(s.trim_start());
    let mut count = 0;
    while !input.0.is_empty() {
        *values.get_mut(count).ok_or(INVALID)? = input.number()?;
        count += 1;
    }
    Ok(&values[..count])
}

fn finite(p: Point) -> Result<Point, ImageError> {
    if p[0].is_finite() && p[1].is_finite() {
        Ok(p)
    } else {
        Err(INVALID)
    }
}

struct Path {
    scale: f64,
    count: usize,
    contours: Vec<Contour>,
    current: Contour,
}

impl Path {
    fn new(scale: f64) -> Self {
        Self {
            scale: scale.abs(),
            count: 0,
            contours: Vec::new(),
            current: Contour::default(),
        }
    }

    fn add(&mut self, point: Point) -> Result<(), ImageError> {
        if self.count >= 262_144 {
            return Err(LIMIT);
        }
        self.count += 1;
        push(&mut self.current.points, finite(point)?)
    }

    fn finish(&mut self, closed: bool) -> Result<(), ImageError> {
        let mut contour = core::mem::take(&mut self.current);
        if contour.points.len() >= 2 {
            contour.closed = closed;
            push(&mut self.contours, contour)?;
        }
        Ok(())
    }

    // Linear interpolation error is at most max |p''| / (8 n²). Aim for
    // 1/32 pixel, with a separate ceiling on the work for any one curve.
    fn sample(
        &mut self,
        bound: f64,
        end: Point,
        at: impl Fn(f64) -> Point,
    ) -> Result<(), ImageError> {
        if !bound.is_finite() {
            return Err(INVALID);
        }
        let n = (libm::ceil(2. * libm::sqrt(bound * self.scale)) as usize).clamp(1, 4096);
        for i in 1..n {
            self.add(at(i as f64 / n as f64))?;
        }
        self.add(end)
    }

    fn bezier(&mut self, a: Point, b: Point, c: Point, d: Point) -> Result<(), ImageError> {
        let second = |p: Point, q: Point, r: Point| {
            libm::hypot(p[0] - 2.0 * q[0] + r[0], p[1] - 2.0 * q[1] + r[1])
        };
        let bound = 6.0 * second(a, b, c).max(second(b, c, d));
        self.sample(bound, d, |t| {
            let u = 1.0 - t;
            let coord = |i: usize| {
                u * u * u * a[i]
                    + 3.0 * u * u * t * b[i]
                    + 3.0 * u * t * t * c[i]
                    + t * t * t * d[i]
            };
            [coord(0), coord(1)]
        })
    }

    fn arc(
        &mut self,
        a: Point,
        b: Point,
        radii: Point,
        rotation: f64,
        large: bool,
        sweep: bool,
    ) -> Result<(), ImageError> {
        if a == b {
            return Ok(());
        }
        let [mut rx, mut ry] = radii.map(f64::abs);
        if rx == 0.0 || ry == 0.0 {
            return self.add(b);
        }

        // SVG endpoint-to-center conversion. In the ellipse's unit circle
        // the midpoint-to-center vector is perpendicular to the half chord.
        let (sin, cos) = libm::sincos((rotation % 360.0).to_radians());
        let dx = (a[0] - b[0]) * 0.5;
        let dy = (a[1] - b[1]) * 0.5;
        let x = (cos * dx + sin * dy) / rx;
        let y = (cos * dy - sin * dx) / ry;
        let len = libm::hypot(x, y);
        if !len.is_finite() || len == 0.0 {
            return Err(INVALID);
        }
        // Expand undersized radii just enough to span the endpoints.
        rx *= len.max(1.0);
        ry *= len.max(1.0);
        let half = len.min(1.0);
        let height = libm::sqrt(1.0 - half * half);
        let side = if large == sweep { -height } else { height };
        let cx = side * (y / len);
        let cy = -side * (x / len);
        let start = libm::atan2(y / len * half - cy, x / len * half - cx);
        let short = 2.0 * libm::atan2(half, height);
        let angle = if large { TAU - short } else { short } * if sweep { 1.0 } else { -1.0 };
        self.sample(angle * angle * rx.max(ry), b, |t| {
            let (s, c) = libm::sincos(start + angle * t);
            let u = rx * (cx + c);
            let v = ry * (cy + s);
            [a[0] - dx + cos * u - sin * v, a[1] - dy + sin * u + cos * v]
        })
    }
}

fn path(data: &str, scale: f64) -> Result<Vec<Contour>, ImageError> {
    let mut input = Input(data.trim_start());
    let mut out = Path::new(scale);
    let mut command = b' ';
    let mut p = [0.0; 2];
    let mut start = p;
    let mut cubic = None;
    let mut quadratic = None;
    let mut moved = false;
    while let Some(byte) = input.peek() {
        if byte.is_ascii_alphabetic() {
            command = byte;
            input.take();
            input.0 = input.0.trim_start();
        }
        let origin = if command.is_ascii_lowercase() {
            p
        } else {
            [0.0; 2]
        };
        let op = command.to_ascii_uppercase();
        let reflect = |q: Point| [2.0 * p[0] - q[0], 2.0 * p[1] - q[1]];
        let last_c = cubic.take();
        let last_q = quadratic.take();
        match op {
            b'M' => {
                out.finish(false)?;
                p = input.point(origin)?;
                start = p;
                moved = true;
                // M…Z draws a zero-length segment, unlike a bare move.
                if matches!(input.peek(), Some(b'Z' | b'z')) {
                    out.add(p)?;
                    out.add(p)?;
                }
                command = if command == b'm' { b'l' } else { b'L' };
                continue;
            }
            _ if !moved => return Err(INVALID),
            b'Z' => {
                out.finish(true)?;
                p = start;
                command = b' ';
                continue;
            }
            _ => {}
        }
        if out.current.points.is_empty() {
            out.add(p)?;
        }
        match op {
            b'L' | b'H' | b'V' => {
                p = match op {
                    b'H' => [origin[0] + input.number()?, p[1]],
                    b'V' => [p[0], origin[1] + input.number()?],
                    _ => input.point(origin)?,
                };
                out.add(p)?;
            }
            b'C' | b'S' => {
                let b = if op == b'C' {
                    input.point(origin)?
                } else {
                    last_c.map_or(p, reflect)
                };
                let c = input.point(origin)?;
                let end = input.point(origin)?;
                out.bezier(p, b, c, end)?;
                cubic = Some(c);
                p = end;
            }
            b'Q' | b'T' => {
                let q = if op == b'Q' {
                    input.point(origin)?
                } else {
                    last_q.map_or(p, reflect)
                };
                let end = input.point(origin)?;
                let control = |a: Point| [(a[0] + 2.0 * q[0]) / 3.0, (a[1] + 2.0 * q[1]) / 3.0];
                out.bezier(p, control(p), control(end), end)?;
                quadratic = Some(q);
                p = end;
            }
            b'A' => {
                let radii = input.point([0.0; 2])?;
                let rotation = input.number()?;
                let large = input.flag()?;
                let sweep = input.flag()?;
                let end = input.point(origin)?;
                out.arc(p, end, radii, rotation, large, sweep)?;
                p = end;
            }
            _ => return Err(INVALID),
        }
    }
    out.finish(false)?;
    Ok(out.contours)
}

// An ellipse is a rounded rectangle with both radii at their maximum.
fn rounded(out: &mut Path, [x, y]: Point, [w, h]: Point, radii: Point) -> Result<(), ImageError> {
    if w <= 0.0 || h <= 0.0 {
        return Ok(());
    }
    let rx = radii[0].min(w * 0.5);
    let ry = radii[1].min(h * 0.5);
    if rx <= 0.0 || ry <= 0.0 {
        for point in [[x, y], [x + w, y], [x + w, y + h], [x, y + h]] {
            out.add(point)?;
        }
    } else {
        let left = x + rx;
        let right = x + (w - rx);
        let top = y + ry;
        let bottom = y + (h - ry);
        let corners = [
            ([right, bottom], [x + w, bottom], [right, y + h]),
            ([left, bottom], [left, y + h], [x, bottom]),
            ([left, top], [x, top], [left, y]),
            ([right, top], [right, y], [x + w, top]),
        ];
        for (i, ([cx, cy], start, end)) in corners.into_iter().enumerate() {
            if out.current.points.last() != Some(&start) {
                out.add(start)?;
            }
            out.sample(FRAC_PI_2 * FRAC_PI_2 * rx.max(ry), end, |t| {
                let (s, c) = libm::sincos((i as f64 + t) * FRAC_PI_2);
                [cx + rx * c, cy + ry * s]
            })?;
        }
        if out.current.points.first() == out.current.points.last() {
            out.current.points.pop();
        }
    }
    out.finish(true)
}

pub(super) fn normalized_diagonal([w, h]: Point) -> f64 {
    // Normalize before squaring, even for very large viewBoxes.
    let ratio = w.min(h) / w.max(h);
    w.max(h) * libm::sqrt((1. + ratio * ratio) / 2.)
}

// Dividing first moves 7% of 6.25 above an exact scan sample. Even
// multiplying first can do that for .07% of 625. Use integer factors when
// they round-trip to both inputs and the product and divisor fit exactly.
pub(super) fn percentage(percent: f64, base: f64) -> Result<f64, ImageError> {
    if !percent.is_finite() {
        return Err(INVALID);
    }
    if percent == 100. {
        return Ok(base);
    }
    let mut product = 1.;
    let mut divisor = 100.;
    for value in [percent, base] {
        let mut scale = 1.;
        loop {
            let integer = libm::round(value * scale);
            // 10^22 is the largest exact power of ten in binary64.
            if divisor > 1e22 || (product * integer).abs() > (1u64 << 53) as f64 {
                // A finite quotient can have an overflowing numerator.
                let raw = percent * base;
                let result = if raw.is_finite() {
                    raw / 100.
                } else {
                    percent * (base / 100.)
                };
                return result.is_finite().then_some(result).ok_or(INVALID);
            }
            if integer / scale == value {
                product *= integer;
                break;
            }
            scale *= 10.;
            divisor *= 10.;
        }
    }
    Ok(product / divisor)
}

pub(super) fn shape(node: &Node<'_>, scale: f64, [w, h]: Point) -> Result<Vec<Contour>, ImageError> {
    let mut out = Path::new(scale);
    let length = |name: &str| {
        let s = node.attr(name).unwrap_or("0").trim();
        if let Some(number) = s.strip_suffix('%') {
            let base = match name {
                "x" | "x1" | "x2" | "cx" | "width" | "rx" => w,
                "y" | "y1" | "y2" | "cy" | "height" | "ry" => h,
                "r" => normalized_diagonal([w, h]),
                _ => return Err(INVALID),
            };
            return percentage(number.parse().map_err(|_| INVALID)?, base);
        }
        let mut input = Input(s.strip_suffix("px").unwrap_or(s));
        let value = input.number()?;
        if input.0.is_empty() {
            Ok(value)
        } else {
            Err(INVALID)
        }
    };
    match node.name {
        "path" => return path(node.attr("d").unwrap_or(""), scale),
        "line" => {
            out.add([length("x1")?, length("y1")?])?;
            out.add([length("x2")?, length("y2")?])?;
            out.finish(false)?;
        }
        "polygon" | "polyline" => {
            let mut input = Input(node.attr("points").unwrap_or("").trim_start());
            while !input.0.is_empty() {
                out.add(input.point([0.0; 2])?)?;
            }
            out.finish(node.name == "polygon")?;
        }
        "rect" | "circle" | "ellipse" => {
            let radii = if node.name == "circle" {
                [length("r")?; 2]
            } else {
                let rx = length("rx")?;
                let ry = length("ry")?;
                match (node.attr("rx"), node.attr("ry")) {
                    (None, _) => [ry; 2],
                    (_, None) => [rx; 2],
                    _ => [rx, ry],
                }
            };
            if node.name == "rect" {
                let origin = [length("x")?, length("y")?];
                let size = [length("width")?, length("height")?];
                rounded(&mut out, origin, size, radii)?;
            } else {
                let origin = [length("cx")? - radii[0], length("cy")? - radii[1]];
                rounded(&mut out, origin, radii.map(|r| 2.0 * r), radii)?;
            }
        }
        _ => return Err(ImageError::NotSupported("unknown SVG shape")),
    }
    Ok(out.contours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentage_limits_apply_to_the_result() {
        assert_eq!(percentage(100., f64::MAX), Ok(f64::MAX));
        assert_eq!(percentage(f64::MAX, 100.), Ok(f64::MAX));
        assert_eq!(percentage(50., 1e308), Ok(5e307));
        assert_eq!(percentage(1e-320, 100.), Ok(1e-320));
        assert_eq!(percentage(200., f64::MAX), Err(INVALID));
    }

    #[test]
    fn compact_coordinates_and_numbers() {
        assert_eq!(
            numbers(" -1e-2+.5.4, 2E+1 ", &mut [0.; 4]).unwrap(),
            [-0.01, 0.5, 0.4, 20.0]
        );
        let mut values = [0.; 4];
        let parsed = numbers("-0+999999999-4294967297 12.5", &mut values).unwrap();
        assert_eq!(parsed[0].to_bits(), (-0.0_f64).to_bits());
        assert_eq!(parsed[1..], [999999999., -4294967297., 12.5]);
        for invalid in ["+", "-", "1e+", "2,,3", "3,"] {
            assert!(numbers(invalid, &mut values).is_err());
        }
        let contours = path("m2 3 4 5h-2V6Zl1 2", 1.0).unwrap();
        assert!(contours[0].closed);
        assert_eq!(contours[0].points, [[2., 3.], [6., 8.], [4., 8.], [4., 6.]]);
        assert!(!contours[1].closed);
        assert_eq!(contours[1].points, [[2., 3.], [3., 5.]]);
    }

    #[test]
    fn smooth_commands_reflect_only_matching_controls() {
        let smooth = path("M0 0q2 4 4 0t4 0s2 4 4 0s2 4 4 0T20 0", 1.0).unwrap();
        let full = path(
            "M0 0Q2 4 4 0 6 -4 8 0C8 0 10 4 12 0 14 -4 14 4 16 0Q16 0 20 0",
            1.0,
        )
        .unwrap();
        assert_eq!(smooth[0].points, full[0].points);
    }

    #[test]
    fn rotated_arc_expands_radii_and_honours_sweep() {
        for (flag, y) in [("01", -10.0), ("00", 10.0)] {
            let data = format!("M0 0a2 1 90 {flag}10 0");
            let contours = path(&data, 1.0).unwrap();
            let points = &contours[0].points;
            assert!(points.iter().any(|p| (p[1] - y).abs() < 0.13));
            assert_eq!(points.last(), Some(&[10., 0.]));
            assert!(path(&data, 4.0).unwrap()[0].points.len() > points.len());
        }
    }

    #[test]
    fn rounded_corners_are_clamped_and_closed_without_a_duplicate() {
        let mut out = Path::new(1.0);
        rounded(&mut out, [1., 2.], [8., 4.], [8., 8.]).unwrap();
        let ellipse = &out.contours[0];
        assert!(ellipse.closed);
        for point in [[9., 4.], [5., 6.], [1., 4.], [5., 2.]] {
            assert!(ellipse.points.contains(&point));
        }
        assert_ne!(ellipse.points.first(), ellipse.points.last());
    }

    #[test]
    fn malformed_input_is_rejected_and_subdivision_is_bounded() {
        for data in [
            "L0 0",
            "M1,",
            "M1 2z3",
            "M1 2A2 2 0 21 3 4",
            "M1e999 2",
            "M2 3é",
        ] {
            assert!(path(data, 1.0).is_err());
        }
        assert_eq!(path("M0 0Q1 2 3 4", 1e30).unwrap()[0].points.len(), 4097);
    }
}
