//! Draw a path as one ordinary BLIT. The mask and temporary edges belong to
//! the caller. Command coordinates and stroke radii are in quarter pixels.
use super::{DrawRecord, Full, MaskSource, Rect, Scratch, op, round};
pub use inuit_inaug::PathCommand as Command;
use inuit_text::MaskPage;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    NonZero,
    EvenOdd,
    /// Round joins and caps. Radius must be in 1..=16384 quarter pixels.
    Stroke {
        radius: u16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i64)]
pub enum Error {
    Invalid = 1,
    EdgesFull = 2,
    PixelsFull = 3,
    WorkLimit = 4,
}

pub(super) fn image_paint(node: &super::Node<'_>, scale: f32) -> Paint {
    let mut fill = Paint::NonZero;
    let mut stroke = None;
    for class in node.classes.iter().filter_map(|c| c.str()) {
        if let Some(width) = class.strip_prefix("[stroke-width:").and_then(|s| s.strip_suffix("px]"))
            .and_then(|s| s.parse::<f32>().ok())
        {
            let radius = inuit_inaug::path_radius(width, scale).unwrap_or_else(|| {
                let r = round(width * scale * 2.);
                if (1.0..=16384.0).contains(&r) { r as u16 } else { 0 }
            });
            if radius != 0 {
                stroke = Some(Paint::Stroke { radius });
            }
        } else if class == "[fill-rule:evenodd]" {
            fill = Paint::EvenOdd;
        } else if class == "[fill-rule:nonzero]" {
            fill = Paint::NonZero;
        }
    }
    stroke.unwrap_or(fill)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Coverage<'a> {
    size: [i32; 2],
    paint: Paint,
    commands: &'a [Command],
}

pub(super) fn image<'a, 's>(
    commands: &'s [Command],
    paint: Paint,
    rect: Rect,
    color: u32,
    masks: &mut impl MaskSource<'a>,
    scratch: &mut Scratch<'a>,
    recent: &mut [Option<(Coverage<'s>, u32)>; 2],
) -> Result<DrawRecord, Full> {
    // No path coordinate can reach beyond 4096 device pixels. A larger
    // layout box therefore needs no coverage beyond that point.
    let [w, h] = [rect.w, rect.h]
        .map(|n| inuit_inaug::path_extent(n).unwrap_or_else(|| round(n).clamp(1., 4096.) as i32));
    // Page numbers live only for this emission. Position, clip and ink
    // belong to the individual draw, not to the coverage it samples.
    let key = Coverage { size: [w, h], paint, commands };
    let window = [0, 0, w, h];
    let placed = [round(rect.x), round(rect.y), w as f32, h as f32];
    if let Some(&(_, page)) = recent.iter().flatten().find(|(held, _)| *held == key) {
        return Ok(DrawRecord { rect: placed, ..blit(window, page, color) });
    }
    let capacity = inuit_inaug::path_edge_room(commands).unwrap_or_else(|| {
        commands.iter().map(|cmd| match cmd.words()[0] {
            2 | 3 => 16,
            _ => 1, // A move reserves the implicit closing edge.
        }).sum()
    });
    let edges = scratch.filled(capacity, [0i64; 4])?;
    let pixels = scratch.alloc((w * h) as usize, 1)?;
    let (mut draw, page) = rasterize(commands, paint, window, 0, color, edges, pixels)
        .map_err(|_| Full { needed: usize::MAX })?;
    draw.extra = masks.install_path(page, scratch)?;
    *recent = [Some((key, draw.extra)), recent[0]];
    draw.rect = placed;
    Ok(draw)
}

/// Rasterize only `window` (left, top, width, height in whole device pixels).
/// Install the returned page at `page` for the lifetime of the record. Use a
/// fresh page identity when changing the mask in a retained frame.
///
/// Start each contour with a move. Fills close it implicitly; strokes require
/// an explicit close for the final segment. Allow one edge per line or closing
/// segment and 16 per curve. On error pixels are untouched; edges are scratch.
pub fn rasterize<'a>(
    commands: &[Command],
    paint: Paint,
    window: [i32; 4],
    page: u32,
    color: u32,
    edges: &mut [[i64; 4]],
    pixels: &'a mut [u8],
) -> Result<(DrawRecord, MaskPage<'a>), Error> {
    let [x, y, w, h] = window.map(i64::from);
    let mode = match paint {
        Paint::NonZero => 0,
        Paint::EvenOdd => -1,
        Paint::Stroke { radius: 0 } => return Err(Error::Invalid),
        Paint::Stroke { radius } => i64::from(radius),
    };
    let spec = [x, y, w, h, mode];
    match inuit_inaug::path_mask(commands, spec, edges, pixels) {
        None => reference(commands, spec, edges, pixels)?,
        Some(0) => (),
        Some(2) => return Err(Error::EdgesFull),
        Some(3) => return Err(Error::PixelsFull),
        Some(4) => return Err(Error::WorkLimit),
        _ => return Err(Error::Invalid),
    }
    let pixels = pixels.get(..(w * h) as usize).ok_or(Error::PixelsFull)?;
    Ok((
        blit(window, page, color),
        MaskPage {
            width: w as u32,
            height: h as u32,
            pixels,
        },
    ))
}

fn blit(window: [i32; 4], page: u32, color: u32) -> DrawRecord {
    let rect = window.map(|n| n as f32);
    DrawRecord {
        op: op::BLIT,
        color,
        rect,
        clip: rect,
        detail: [0., 0., rect[2], rect[3]],
        extra: page,
        border: 0.,
    }
}

// Rust fallback and differential reference. Evaluate Béziers with de Casteljau
// in exact integer numerators, rounding only the final quarter-pixel position.
fn curve(degree: i64, a: i64, b: i64, c: i64, d: i64, t: i64) -> i64 {
    let mix = |x, y| (16 - t) * x + t * y;
    let first = mix(mix(a, b), mix(b, c));
    let (numerator, shift) = if degree == 2 {
        (first, 8)
    } else {
        (mix(first, mix(mix(b, c), mix(c, d))), 12)
    };
    // At a half step, advance only from an odd quarter to the even one.
    let half = 1 << (shift - 1);
    (numerator + half - 1 + ((numerator >> shift) & 1)) >> shift
}

fn reference(
    commands: &[Command],
    [left, top, w, h, mode]: [i64; 5],
    edges: &mut [[i64; 4]],
    pixels: &mut [u8],
) -> Result<(), Error> {
    if left < -4096
        || top < -4096
        || w < 0
        || h < 0
        || left + w > 4096
        || top + h > 4096
        || mode > 16384
    {
        return Err(Error::Invalid);
    }
    if commands.len() > 4096 {
        return Err(Error::WorkLimit);
    }
    let out = pixels
        .get_mut(..(w * h) as usize)
        .ok_or(Error::PixelsFull)?;
    let mut n = 0;
    let mut charged = 0;
    let mut add = |[x, y]: [i64; 2], [u, v]: [i64; 2], cost: usize| {
        charged += cost;
        if charged > edges.len() {
            return Err(Error::EdgesFull);
        }
        *edges.get_mut(n).ok_or(Error::EdgesFull)? = [x, y, u, v];
        n += 1;
        Ok::<_, Error>(())
    };
    let mut first = None;
    let mut pen = [0, 0];
    for cmd in commands {
        let [verb, x, y, u, v, s, t] = cmd.words();
        if [x, y, u, v, s, t]
            .iter()
            .any(|p| !(-16384..=16384).contains(p))
        {
            return Err(Error::Invalid);
        }
        if verb == 0 {
            if mode <= 0
                && let Some(start) = first
                && start != pen
            {
                add(pen, start, 1)?;
            }
            pen = [x, y];
            first = Some(pen);
            continue;
        }
        let start = first.ok_or(Error::Invalid)?;
        match verb {
            1 => {
                add(pen, [x, y], 1)?;
                pen = [x, y];
            }
            2 | 3 => {
                let [a, b] = pen;
                let end = if verb == 2 { [u, v] } else { [s, t] };
                let [ex, ey] = end;
                let on_chord = |px: i64, py: i64| {
                    (px - a) * (ey - b) == (py - b) * (ex - a)
                        && (px - a) * (px - ex) + (py - b) * (py - ey) <= 0
                };
                // Charge a full curve, but sample only the exact chord.
                if on_chord(x, y) && (verb == 2 || on_chord(u, v)) {
                    add(pen, end, 16)?;
                    pen = end;
                    continue;
                }
                for step in 1..=16 {
                    let next = [curve(verb, a, x, u, s, step), curve(verb, b, y, v, t, step)];
                    add(pen, next, 1)?;
                    pen = next;
                }
            }
            _ => {
                if pen != start {
                    add(pen, start, 1)?;
                }
                first = None;
            }
        }
    }
    if mode <= 0
        && let Some(start) = first
        && pen != start
    {
        add(pen, start, 1)?;
    }
    if out.len() as u64 * (charged as u64 + 1) > 1 << 24 {
        return Err(Error::WorkLimit);
    }
    if out.is_empty() {
        return Ok(());
    }
    let edges = edges.get_mut(..n).ok_or(Error::EdgesFull)?;
    for (row, line) in out.chunks_exact_mut(w as usize).enumerate() {
        let y = 4 * (top + row as i64) + 1;
        // Both sample heights share one active prefix. Edge order does not
        // affect winding sums or the union of round strokes.
        let low = if mode > 0 { y - mode } else { y + 1 };
        let high = y + 2 + mode.max(0);
        let mut active = 0;
        for i in 0..n {
            let &[_, b, _, d] = edges.get(i).ok_or(Error::EdgesFull)?;
            if b.max(d) >= low && b.min(d) <= high {
                if active != i {
                    edges.swap(active, i);
                }
                active += 1;
            }
        }
        let edges = edges.get(..active).ok_or(Error::EdgesFull)?;
        for (col, pixel) in line.iter_mut().enumerate() {
            let x = 4 * (left + col as i64) + 1;
            let hits = [(0, 0), (2, 0), (0, 2), (2, 2)]
                .into_iter()
                .filter(|&(dx, dy)| hit(edges, x + dx, y + dy, mode))
                .count();
            *pixel = ((hits * 255 + 2) / 4) as u8;
        }
    }
    Ok(())
}

fn hit(edges: &[[i64; 4]], x: i64, y: i64, mode: i64) -> bool {
    let mut winding = 0;
    for &[a, b, c, d] in edges {
        let (dx, dy) = (c - a, d - b);
        let cross = dx * (y - b) - dy * (x - a);
        if mode > 0 {
            let dot = dx * (x - a) + dy * (y - b);
            let len = dx * dx + dy * dy;
            let near = |u, v| (x - u) * (x - u) + (y - v) * (y - v) <= mode * mode;
            if (dot <= 0 && near(a, b))
                || (dot >= len && near(c, d))
                || (dot > 0 && dot < len && cross * cross <= mode * mode * len)
            {
                return true;
            }
        } else if b <= y && y < d && cross > 0 {
            winding += 1;
        } else if d <= y && y < b && cross < 0 {
            winding -= 1;
        }
    }
    if mode == -1 {
        winding & 1 != 0
    } else {
        winding != 0
    }
}
