//! SVG coordinates stay local until scan conversion. In particular, a stroke
//! is widened before applying a non-uniform scale, just like its fill.
mod paint;
mod path;
mod scan;
mod stroke;
mod xml;

use crate::{Image, ImageError};
use alloc::vec::Vec;
use paint::{Paint, opacity, property};
use xml::Node;

const INVALID: ImageError = ImageError::Damaged("invalid SVG geometry");
const FULL: ImageError = ImageError::NotSupported("SVG too large for picture memory");
type Point = [f64; 2];

#[derive(Clone, Copy)]
struct Matrix([f64; 6]);

impl Matrix {
    fn offset(x: f64, y: f64) -> Self {
        Self([1., 0., 0., 1., x, y])
    }
    fn scale(x: f64, y: f64) -> Self {
        Self([x, 0., 0., y, 0., 0.])
    }
    fn map(self, [x, y]: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }
    fn times(self, other: Self) -> Self {
        let [a, b, c, d, _, _] = self.0;
        let [i, j, k, l, x, y] = other.0;
        let [e, f] = self.map([x, y]);
        Self([
            a * i + c * j,
            b * i + d * j,
            a * k + c * l,
            b * k + d * l,
            e,
            f,
        ])
    }
    fn inverse(self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        if det == 0. || !det.is_finite() {
            return None;
        }
        Some(Self([
            d / det,
            -b / det,
            -c / det,
            a / det,
            (c * f - d * e) / det,
            (b * e - a * f) / det,
        ]))
    }
    fn transform(mut self, mut s: &str) -> Result<Self, ImageError> {
        while !s.trim().is_empty() {
            let (name, args) = s.split_once('(').ok_or(INVALID)?;
            let (args, rest) = args.split_once(')').ok_or(INVALID)?;
            let args = path::numbers(args)?;
            let m = match (name.trim(), args.as_slice()) {
                ("matrix", [a, b, c, d, e, f]) => Self([*a, *b, *c, *d, *e, *f]),
                ("translate", [x]) => Self::offset(*x, 0.),
                ("translate", [x, y]) => Self::offset(*x, *y),
                ("scale", [x]) => Self::scale(*x, *x),
                ("scale", [x, y]) => Self::scale(*x, *y),
                ("rotate", [angle] | [angle, _, _]) => {
                    let x = args.get(1).copied().unwrap_or(0.);
                    let y = args.get(2).copied().unwrap_or(0.);
                    let (sin, cos) = libm::sincos(angle.to_radians());
                    Self::offset(x, y)
                        .times(Self([cos, sin, -sin, cos, 0., 0.]))
                        .times(Self::offset(-x, -y))
                }
                _ => return Err(INVALID),
            };
            self = self.times(m);
            s = rest.trim_start().trim_start_matches(',');
        }
        Ok(self)
    }
}

fn length(value: &str) -> Result<f64, ImageError> {
    let s = value.trim();
    s.strip_suffix("px")
        .unwrap_or(s)
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or(INVALID)
}

fn blank(size: usize) -> Result<Vec<u8>, ImageError> {
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(size).map_err(|_| FULL)?;
    pixels.resize(size, 0);
    Ok(pixels)
}

pub(super) fn decode(
    bytes: &[u8],
    scale: f64,
    mut report: impl FnMut(&str),
) -> Result<Image, ImageError> {
    let root = xml::parse(bytes)?;
    if root.name != "svg" {
        return Err(ImageError::Damaged("expected an SVG root"));
    }
    let view = root.attr("viewBox").map(path::numbers).transpose()?;
    let (x, y, w, h) = match view.as_deref() {
        Some(&[x, y, w, h]) if w > 0. && h > 0. => (x, y, w, h),
        None => (0., 0., 300., 150.),
        _ => return Err(INVALID),
    };
    let dimension = |name, default| -> Result<u32, ImageError> {
        let size = root.attr(name).map(length).transpose()?.unwrap_or(default) * scale;
        if !(size > 0. && size <= 65535.) {
            return Err(INVALID);
        }
        Ok(libm::round(size).max(1.) as u32)
    };
    let width = dimension("width", w)?;
    let height = dimension("height", h)?;
    let count = width as usize * height as usize;
    if count > 67_108_864 {
        return Err(FULL);
    }
    let (dw, dh) = (width as f64, height as f64);
    let matrix = if view.is_none() {
        Matrix::scale(scale, scale)
    } else {
        let (sx, sy) = (dw / w, dh / h);
        let fit = sx.min(sy);
        let (sx, sy) = if root.attr("preserveAspectRatio") == Some("none") {
            (sx, sy)
        } else {
            (fit, fit)
        };
        Matrix::offset((dw - w * sx) / 2., (dh - h * sy) / 2.)
            .times(Matrix::scale(sx, sy))
            .times(Matrix::offset(-x, -y))
    };
    fn check(node: &Node, report: &mut impl FnMut(&str)) {
        match node.name {
            "svg" | "g" | "defs" | "linearGradient" | "radialGradient" | "stop" | "path"
            | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => {}
            other => report(other),
        }
        for child in &node.children {
            check(child, report)
        }
    }
    check(&root, &mut report);
    let mut image = Image {
        width,
        height,
        pixels: blank(count * 4)?,
    };
    let scene = Scene {
        root: &root,
        width: width as usize,
        viewport: if view.is_some() {
            [w, h]
        } else {
            [dw / scale, dh / scale]
        },
    };
    scene.draw(&root, Style::default(), matrix, &mut image.pixels, 0)?;
    Ok(image)
}

#[derive(Clone, Copy)]
struct Style<'a> {
    fill: &'a str,
    stroke: &'a str,
    colour: &'a str,
    even_odd: bool,
    fill_alpha: f64,
    stroke_alpha: f64,
    width: f64,
    cap: &'a str,
    join: &'a str,
    limit: f64,
}
impl Default for Style<'_> {
    fn default() -> Self {
        Self {
            fill: "black",
            stroke: "none",
            colour: "black",
            even_odd: false,
            fill_alpha: 1.,
            stroke_alpha: 1.,
            width: 1.,
            cap: "butt",
            join: "miter",
            limit: 4.,
        }
    }
}
impl<'a> Style<'a> {
    fn inherit(mut self, node: &'a Node) -> Result<Self, ImageError> {
        let get = |name| property(node, name).filter(|v| *v != "inherit");
        self.fill = get("fill").unwrap_or(self.fill);
        self.stroke = get("stroke").unwrap_or(self.stroke);
        self.colour = get("color").unwrap_or(self.colour);
        if let Some(rule) = get("fill-rule") {
            self.even_odd = rule == "evenodd"
        }
        self.fill_alpha = get("fill-opacity")
            .map(opacity)
            .transpose()?
            .unwrap_or(self.fill_alpha);
        self.stroke_alpha = get("stroke-opacity")
            .map(opacity)
            .transpose()?
            .unwrap_or(self.stroke_alpha);
        self.width = get("stroke-width")
            .map(length)
            .transpose()?
            .unwrap_or(self.width);
        self.limit = get("stroke-miterlimit")
            .map(length)
            .transpose()?
            .unwrap_or(self.limit);
        self.join = get("stroke-linejoin").unwrap_or(self.join);
        self.cap = get("stroke-linecap").unwrap_or(self.cap);
        Ok(self)
    }
}

struct Scene<'a> {
    root: &'a Node<'a>,
    width: usize,
    viewport: Point,
}
impl<'a> Scene<'a> {
    fn draw(
        &self,
        node: &'a Node,
        style: Style<'a>,
        matrix: Matrix,
        out: &mut [u8],
        layers: usize,
    ) -> Result<(), ImageError> {
        let group = core::ptr::eq(node, self.root) || node.name == "g";
        if !group
            && !matches!(
                node.name,
                "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
            )
        {
            return Ok(());
        }
        if property(node, "display") == Some("none") {
            return Ok(());
        }
        let alpha = property(node, "opacity")
            .map(opacity)
            .transpose()?
            .unwrap_or(1.);
        if alpha == 0. {
            return Ok(());
        }
        let m = matrix.transform(node.attr("transform").unwrap_or(""))?;
        if m.inverse().is_none() {
            return Ok(());
        }
        let style = style.inherit(node)?;
        // Apply opacity once to the union, even when siblings or a fill and its stroke overlap.
        let mut layer = Vec::new();
        let target = if alpha < 1. {
            if out.len() > 268_435_456 / (layers + 2) {
                return Err(FULL);
            }
            layer = blank(out.len())?;
            &mut layer[..]
        } else {
            &mut *out
        };
        if group {
            for child in &node.children {
                self.draw(child, style, m, target, layers + usize::from(alpha < 1.))?
            }
        } else {
            let [a, b, c, d, _, _] = m.0;
            let scale = libm::sqrt(a * a + b * b + c * c + d * d);
            let paths = path::shape(node, scale)?;
            let brush = |value| {
                Paint::resolve(
                    if value == "currentColor" {
                        style.colour
                    } else {
                        value
                    },
                    self,
                    m,
                    &paths,
                )
            };
            if node.name != "line"
                && let Some(fill) = brush(style.fill)?
            {
                scan::fill(
                    target,
                    self.width,
                    &paths,
                    m,
                    style.even_odd,
                    &fill,
                    style.fill_alpha,
                )?;
            }
            if style.width > 0.
                && let Some(stroke) = brush(style.stroke)?
            {
                let outline = stroke::outline(
                    &paths,
                    style.width,
                    style.cap,
                    style.join,
                    style.limit,
                    scale,
                )?;
                scan::fill(
                    target,
                    self.width,
                    &outline,
                    m,
                    false,
                    &stroke,
                    style.stroke_alpha,
                )?;
            }
        }
        if alpha < 1. {
            for (dst, src) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(layer.as_chunks::<4>().0)
            {
                scan::over(dst, src, alpha)
            }
        }
        Ok(())
    }
}
