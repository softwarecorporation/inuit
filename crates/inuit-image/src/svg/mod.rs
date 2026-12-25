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

fn view_box(root: &Node) -> Result<Option<[f64; 4]>, ImageError> {
    if root.name != "svg" {
        return Err(ImageError::Damaged("expected an SVG root"));
    }
    let view = root.attr("viewBox").map(path::numbers).transpose()?;
    match view.as_deref() {
        Some(&[x, y, w, h]) if w > 0. && h > 0. => Ok(Some([x, y, w, h])),
        None => Ok(None),
        _ => Err(INVALID),
    }
}

fn fit_view(root: &Node, [x, y, w, h]: [f64; 4], [dw, dh]: Point) -> Matrix {
    let (sx, sy) = (dw / w, dh / h);
    let mut parts = root
        .attr("preserveAspectRatio")
        .unwrap_or_default()
        .split_ascii_whitespace();
    let (align, slice) = match (parts.next(), parts.next(), parts.next()) {
        (Some("none"), None | Some("meet" | "slice"), None) => {
            return Matrix::scale(sx, sy).times(Matrix::offset(-x, -y));
        }
        (Some(align), mode @ (None | Some("meet" | "slice")), None) => {
            (align, mode == Some("slice"))
        }
        _ => ("xMidYMid", false),
    };
    let fraction = |edge| match edge {
        "Min" => Some(0.),
        "Mid" => Some(0.5),
        "Max" => Some(1.),
        _ => None,
    };
    let (ax, ay, slice) = align
        .strip_prefix('x')
        .and_then(|s| s.split_once('Y'))
        .and_then(|(a, b)| Some((fraction(a)?, fraction(b)?, slice)))
        .unwrap_or((0.5, 0.5, false));
    let fit = if slice { sx.max(sy) } else { sx.min(sy) };
    Matrix::offset((dw - w * fit) * ax, (dh - h * fit) * ay)
        .times(Matrix::scale(fit, fit))
        .times(Matrix::offset(-x, -y))
}

pub(super) fn decode(
    bytes: &[u8],
    scale: f64,
    mut report: impl FnMut(&str),
) -> Result<Image, ImageError> {
    let root = xml::parse(bytes)?;
    let view = view_box(&root)?;
    let [_, _, w, h] = view.unwrap_or([0., 0., 300., 150.]);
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
    let matrix = view.map_or(Matrix::scale(scale, scale), |v| {
        fit_view(&root, v, [dw, dh])
    });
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
    scene.draw(
        &root,
        Style::default(),
        matrix,
        &mut image.pixels,
        0,
        true,
        None,
    )?;
    Ok(image)
}

// Paint::resolve looks up gradients under root-level defs. Collect nested
// definitions before dropping siblings, since other glyphs can share them.
fn collect_defs<'a>(node: &mut Node<'a>, defs: &mut Vec<Node<'a>>) -> Result<(), ImageError> {
    for child in node.children.extract_if(.., |child| child.name == "defs") {
        defs.try_reserve(1).map_err(|_| FULL)?;
        defs.push(child);
    }
    for child in &mut node.children {
        collect_defs(child, defs)?;
    }
    Ok(())
}

fn glyph_id<'a>(node: &'a Node<'_>) -> Option<&'a str> {
    node.attr("id")
        .and_then(|s| s.strip_prefix("glyph"))
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

fn has_glyph_ids(node: &Node) -> bool {
    glyph_id(node).is_some() || node.children.iter().any(has_glyph_ids)
}

// Keep the ancestor chain for inherited styles and transforms. Leave the
// document intact if there are no glyph IDs.
fn select(node: &mut Node, glyph: u16) -> bool {
    if glyph_id(node).is_some_and(|id| id.parse() == Ok(glyph)) {
        return true;
    }
    if let Some(index) = node
        .children
        .iter_mut()
        .position(|child| select(child, glyph))
    {
        node.children.swap(0, index);
        node.children.truncate(1);
        return true;
    }
    false
}

struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Bounds {
    fn empty() -> Self {
        Self {
            left: i32::MAX,
            top: i32::MAX,
            right: i32::MIN,
            bottom: i32::MIN,
        }
    }

    fn include(&mut self, [x, y]: Point) -> Result<(), ImageError> {
        if !(x.abs() <= i32::MAX as f64 && y.abs() <= i32::MAX as f64) {
            return Err(INVALID);
        }
        self.left = self.left.min(libm::floor(x) as i32);
        self.top = self.top.min(libm::floor(y) as i32);
        self.right = self.right.max(libm::ceil(x) as i32);
        self.bottom = self.bottom.max(libm::ceil(y) as i32);
        Ok(())
    }

    fn size(&self) -> Result<(usize, usize), ImageError> {
        if self.left >= self.right || self.top >= self.bottom {
            return Err(ImageError::Damaged("empty SVG glyph"));
        }
        let width = self.right.abs_diff(self.left) as usize;
        let height = self.bottom.abs_diff(self.top) as usize;
        if width > 65535 || height > 65535 || width * height > 67_108_864 {
            return Err(FULL);
        }
        Ok((width, height))
    }
}

pub(super) fn decode_glyph(
    bytes: &[u8],
    glyph: u16,
    units_per_em: u16,
    px: f64,
) -> Result<(Image, i32, i32), ImageError> {
    if units_per_em == 0 || !(px > 0. && px <= 65535.) {
        return Err(INVALID);
    }
    let mut root = xml::parse(bytes)?;
    let view = view_box(&root)?;
    // Definitions can contain the only glyph IDs in the document.
    let has_ids = has_glyph_ids(&root);
    let mut defs = Vec::new();
    collect_defs(&mut root, &mut defs)?;
    if has_ids && !select(&mut root, glyph) {
        return Err(ImageError::Damaged("missing SVG glyph"));
    }
    root.children.try_reserve(defs.len()).map_err(|_| FULL)?;
    root.children.append(&mut defs);
    let em = f64::from(units_per_em);
    let scale = px / em;
    let (matrix, viewport) = match view {
        Some(v) => (fit_view(&root, v, [px, px]), [v[2], v[3]]),
        None => (Matrix::scale(scale, scale), [em, em]),
    };
    // The em viewport sets scale, not a clip. Measure transformed fills and
    // widened strokes first so overhangs and descenders survive rasterization.
    let mut scene = Scene {
        root: &root,
        width: 0,
        viewport,
    };
    let mut bounds = Bounds::empty();
    scene.draw(
        &root,
        Style::default(),
        matrix,
        &mut [],
        0,
        true,
        Some(&mut bounds),
    )?;
    let (width, height) = bounds.size()?;
    scene.width = width;
    let mut pixels = blank(width * height * 4)?;
    let shifted = Matrix::offset(-f64::from(bounds.left), -f64::from(bounds.top)).times(matrix);
    scene.draw(&root, Style::default(), shifted, &mut pixels, 0, true, None)?;

    // Geometry can include transparent paint or subpixel edges with no ink.
    let mut ink = Bounds::empty();
    for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        if pixel[3] != 0 {
            let (x, y) = ((i % width) as i32, (i / width) as i32);
            ink.left = ink.left.min(x);
            ink.top = ink.top.min(y);
            ink.right = ink.right.max(x + 1);
            ink.bottom = ink.bottom.max(y + 1);
        }
    }
    let (w, h) = ink.size()?;
    for row in 0..h {
        let start = ((ink.top as usize + row) * width + ink.left as usize) * 4;
        pixels.copy_within(start..start + w * 4, row * w * 4);
    }
    pixels.truncate(w * h * 4);
    let image = Image {
        width: w as u32,
        height: h as u32,
        pixels,
    };
    Ok((image, bounds.left + ink.left, -(bounds.top + ink.top)))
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
        clear: bool,
        mut bounds: Option<&mut Bounds>,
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
        let isolate = alpha < 1. && !clear;
        let target = if isolate {
            if out.len() > 268_435_456 / (layers + 2) {
                return Err(FULL);
            }
            layer = blank(out.len())?;
            &mut layer[..]
        } else {
            &mut *out
        };
        if group {
            for (index, child) in node.children.iter().enumerate() {
                self.draw(
                    child,
                    style,
                    m,
                    target,
                    layers + usize::from(isolate),
                    index == 0 && (clear || isolate),
                    bounds.as_deref_mut(),
                )?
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
            let mut paint = |paths: &[path::Contour], even_odd, brush: &Paint, opacity| {
                if let Some(area) = bounds.as_deref_mut() {
                    for &point in paths.iter().flat_map(|p| &p.points) {
                        area.include(m.map(point))?;
                    }
                    Ok(())
                } else {
                    scan::fill(target, self.width, paths, m, even_odd, brush, opacity)
                }
            };
            if node.name != "line"
                && let Some(fill) = brush(style.fill)?
            {
                paint(&paths, style.even_odd, &fill, style.fill_alpha)?;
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
                paint(&outline, false, &stroke, style.stroke_alpha)?;
            }
        }
        if isolate {
            for (dst, src) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(layer.as_chunks::<4>().0)
            {
                scan::over(dst, src, alpha)
            }
        } else if alpha < 1. {
            // Straight RGBA over transparent black keeps its colour until alpha rounds to zero.
            for pixel in out.as_chunks_mut::<4>().0 {
                if pixel[3] == 0 {
                    continue;
                }
                let scaled = f64::from(pixel[3]) * alpha;
                if scaled < 0.5 {
                    *pixel = [0; 4];
                } else {
                    pixel[3] = (scaled + 0.5) as u8;
                }
            }
        }
        Ok(())
    }
}
