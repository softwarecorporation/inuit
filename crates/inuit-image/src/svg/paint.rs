use super::{FULL, INVALID, ImageError, Matrix, Node, Point, Scene, length, path::Contour};
use alloc::vec::Vec;
use inuit_inaug::{SvgStop, svg_stop};

type Rgba = [u8; 4];

pub(super) fn properties<'a, const N: usize>(node: &'a Node, names: [&str; N]) -> [Option<&'a str>; N] {
    let Some(style) = node.attr("style") else {
        return names.map(|name| node.attr(name).map(str::trim));
    };
    let values = inuit_inaug::svg_properties(style, names);
    core::array::from_fn(|i| values[i].or_else(|| node.attr(names[i])).map(str::trim))
}

fn coordinate(s: &str, base: f64) -> Result<f64, ImageError> {
    match s.trim().strip_suffix('%') {
        Some(n) => Ok(length(n)? * base / 100.),
        None => length(s),
    }
}
pub(super) fn opacity(s: &str) -> Result<f64, ImageError> {
    Ok(coordinate(s, 1.)?.clamp(0., 1.))
}

fn colour(s: &str) -> Result<Rgba, ImageError> {
    let mut rgba = [255; 4];
    if let Some(hex) = s.strip_prefix('#') {
        if let Some(reader) = inuit_inaug::color() {
            return reader.from_hex_of(s).map(u32::to_be_bytes).ok_or(INVALID);
        }
        let step = match hex.len() {
            3 | 4 => 1,
            6 | 8 => 2,
            _ => return Err(INVALID),
        };
        for (dst, chunk) in rgba.iter_mut().zip(hex.as_bytes().chunks_exact(step)) {
            let digit = |c: u8| (c as char).to_digit(16).map(|v| v as u8).ok_or(INVALID);
            *dst = digit(chunk[0])? * 16 + digit(chunk[step - 1])?;
        }
        return Ok(rgba);
    }
    if let Some(rgb) = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("rgba("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let mut parts = rgb.split(',');
        for c in &mut rgba[..3] {
            *c = (coordinate(parts.next().ok_or(INVALID)?, 255.)? + 0.5) as u8
        }
        if let Some(a) = parts.next() {
            rgba[3] = (opacity(a)? * 255. + 0.5) as u8
        }
        return Ok(rgba);
    }
    const NAMES: &[(&str, u32)] = &[
        ("black", 0),
        ("white", 0xffffff),
        ("red", 0xff0000),
        ("blue", 0xff),
        ("green", 0x008000),
        ("yellow", 0xffff00),
        ("lime", 0x00ff00),
        ("aqua", 0xffff),
        ("cyan", 0xffff),
        ("magenta", 0xff00ff),
        ("fuchsia", 0xff00ff),
        ("gray", 0x808080),
        ("grey", 0x808080),
        ("silver", 0xc0c0c0),
        ("maroon", 0x800000),
        ("olive", 0x808000),
        ("navy", 0x80),
        ("purple", 0x800080),
        ("teal", 0x8080),
        ("orange", 0xffa500),
    ];
    if s == "transparent" {
        return Ok([0; 4]);
    }
    let (_, rgb) = NAMES
        .iter()
        .find(|(name, _)| s.eq_ignore_ascii_case(name))
        .ok_or(ImageError::NotSupported("SVG colour"))?;
    Ok([(rgb >> 16) as u8, (rgb >> 8) as u8, *rgb as u8, 255])
}

pub(super) enum Spread {
    Pad,
    Repeat,
    Reflect,
}

pub(super) enum Paint {
    Solid(Rgba),
    Gradient {
        inverse: Matrix,
        radial: bool,
        spread: Spread,
        stops: Vec<SvgStop>,
    },
}
fn gradient_sources<'a>(scene: &'a Scene, id: &str) -> Option<[&'a Node<'a>; 8]> {
    let lookup = |id: &str| {
        scene
            .root
            .children
            .iter()
            .filter(|n| n.name == "defs")
            .flat_map(|n| &n.children)
            .find(|n| {
                matches!(n.name, "linearGradient" | "radialGradient") && n.attr("id") == Some(id)
            })
    };
    let first = lookup(id)?;
    let reference = |node: &'a Node<'a>| {
        node.attr("href")
            .or_else(|| node.attr("xlink:href"))
            .and_then(|s| s.trim().strip_prefix('#'))
            .filter(|id| !id.is_empty())
    };
    if reference(first).is_none() {
        return Some([first; 8]);
    }
    let mut chain = [first; 64];
    let mut fields = [[0; 2]; 64];
    let mut count = 0;
    let mut node = first;
    loop {
        chain[count] = node;
        let radial = node.name == "radialGradient";
        let axis: &[&str] = if radial {
            &["cx", "cy", "r"]
        } else {
            &["x1", "y1", "x2", "y2"]
        };
        let mut mask = u8::from(node.children.iter().any(|n| n.name == "stop"));
        for (i, name) in ["gradientUnits", "gradientTransform", "spreadMethod"]
            .iter()
            .chain(axis)
            .enumerate()
        {
            mask |= u8::from(node.attr(name).is_some()) << (i + 1);
        }
        fields[count] = [u8::from(radial), mask];
        count += 1;
        if count == chain.len() {
            break;
        }
        let Some(next) = reference(node).and_then(lookup) else {
            break;
        };
        if chain[..count].iter().any(|&n| core::ptr::eq(n, next)) {
            break;
        }
        node = next;
    }
    Some(inuit_inaug::svg_inherit(&fields[..count]).map(|i| chain[i as usize]))
}

impl Paint {
    pub(super) fn resolve(
        s: &str,
        scene: &Scene,
        matrix: Matrix,
        paths: &[Contour],
    ) -> Result<Option<Self>, ImageError> {
        if s == "none" {
            return Ok(None);
        }
        let Some(id) = s.strip_prefix("url(#").and_then(|v| v.strip_suffix(')')) else {
            let rgba = colour(s)?;
            return Ok((rgba[3] != 0).then_some(Self::Solid(rgba)));
        };
        let Some([gradient, space, transform, spread, x, y, end, bottom]) =
            gradient_sources(scene, id)
        else {
            return Ok(None);
        };
        let mut stops = Vec::new();
        stops
            .try_reserve_exact(gradient.children.len())
            .map_err(|_| FULL)?;
        let mut offset: f64 = 0.;
        let mut ancestors = None;
        for stop in gradient.children.iter().filter(|n| n.name == "stop") {
            offset = offset.max(opacity(stop.attr("offset").unwrap_or("0"))?);
            let [ink, color, alpha] = properties(stop, ["stop-color", "color", "stop-opacity"]);
            let mut ink = ink.unwrap_or("black");
            if ink.eq_ignore_ascii_case("currentColor") {
                let [parent, defs, root] = *ancestors.get_or_insert_with(|| {
                    let defs = scene.root.children.iter().find(|n| {
                        n.name == "defs" && n.children.iter().any(|g| core::ptr::eq(g, gradient))
                    });
                    [
                        properties(gradient, ["color"])[0].unwrap_or_default(),
                        defs.and_then(|n| properties(n, ["color"])[0]).unwrap_or_default(),
                        properties(scene.root, ["color"])[0].unwrap_or_default(),
                    ]
                });
                ink = inuit_inaug::svg_color([
                    color.unwrap_or_default(),
                    parent,
                    defs,
                    root,
                ]);
            }
            let mut c = colour(ink)?;
            c[3] =
                (c[3] as f64 * opacity(alpha.unwrap_or("1"))? + 0.5) as u8;
            stops.push(SvgStop { offset, rgba: c });
        }
        let Some(&last) = stops.last() else {
            return Ok(None);
        };
        if last.rgba[3] == 0 && stops.iter().all(|stop| stop.rgba[3] == 0) {
            return Ok(None);
        }
        let (units, [w, h]) = if space.attr("gradientUnits") == Some("userSpaceOnUse") {
            (matrix, scene.viewport)
        } else {
            let mut points = paths.iter().flat_map(|p| &p.points);
            let Some(&[mut x, mut y]) = points.next() else {
                return Ok(None);
            };
            let (mut right, mut bottom) = (x, y);
            for &[u, v] in points {
                x = x.min(u);
                y = y.min(v);
                right = right.max(u);
                bottom = bottom.max(v)
            }
            if right == x || bottom == y {
                return Ok(None);
            }
            let bounds = Matrix([right - x, 0., 0., bottom - y, x, y]);
            (matrix.times(bounds), [1., 1.])
        };
        let get =
            |node: &Node, key, default, base| coordinate(node.attr(key).unwrap_or(default), base);
        let radial = x.name == "radialGradient";
        let geometry = if radial {
            let r = get(end, "r", "50%", libm::sqrt((w * w + h * h) / 2.))?;
            [get(x, "cx", "50%", w)?, get(y, "cy", "50%", h)?, r, 0.]
        } else {
            [
                get(x, "x1", "0", w)?,
                get(y, "y1", "0", h)?,
                get(end, "x2", "100%", w)?,
                get(bottom, "y2", "0", h)?,
            ]
        };
        let parent = units.transform(transform.attr("gradientTransform").unwrap_or(""))?;
        let map = Matrix(inuit_inaug::svg_gradient(parent.0, geometry, radial));
        Ok(Some(match map.inverse() {
            Some(inverse) => Self::Gradient {
                inverse,
                radial,
                spread: match spread.attr("spreadMethod").map(str::trim) {
                    Some("repeat") => Spread::Repeat,
                    Some("reflect") => Spread::Reflect,
                    _ => Spread::Pad,
                },
                stops,
            },
            None => Self::Solid(last.rgba),
        }))
    }

    pub(super) fn uniform_row(&self) -> bool {
        matches!(self, Self::Gradient { inverse, radial: false, .. } if inverse.0[0] == 0.)
    }

    pub(super) fn opaque_columns(&self) -> bool {
        matches!(self, Self::Gradient { inverse, radial: false, stops, .. }
            if inverse.0[2] == 0. && stops.iter().all(|stop| stop.rgba[3] == 255))
    }

    pub(super) fn sample(&self, p: Point, uniform_row: bool) -> Rgba {
        match self {
            Self::Solid(c) => *c,
            Self::Gradient {
                inverse,
                radial,
                spread,
                stops,
            } => {
                let [x, y] = inverse.map(p);
                let t = if *radial {
                    libm::sqrt(x * x + y * y)
                } else {
                    x
                };
                let t = match spread {
                    Spread::Pad => t,
                    Spread::Repeat => inuit_inaug::svg_spread(t, false),
                    Spread::Reflect => inuit_inaug::svg_spread(t, true),
                };
                svg_stop(stops, t, uniform_row)
            }
        }
    }
}
