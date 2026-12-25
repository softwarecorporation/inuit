//! A dashed ring uses ordinary path-mask pages, never backend-specific ink.
use super::{DrawRecord, Full, MaskSource, Rect, Scratch, op};
use core::f32::consts::FRAC_PI_2;
use inuit_core::math::{ceil, floor, sqrt};
use inuit_text::MaskPage;

/// Rust fallback for inuit-scene-dash. The first two distances count widths.
fn dash_alpha([mut position, mut length, width, radius, tangent, normal, rounded]: [f32; 7]) -> u8 {
    if radius > 0. {
        let z = tangent.min(normal) / tangent.max(normal);
        let q = z * z;
        let mut angle = z * (0.999866 - q * (0.3302995 - q * (0.180141 - q * (0.085133 - q * 0.0208351))));
        if tangent > normal {
            angle = FRAC_PI_2 - angle;
        }
        position += radius * angle / width;
    }
    if rounded == 0. {
        length -= 2.;
        if length <= 2. {
            return 255;
        }
    } else if length < 3. {
        return 255;
    }
    if length >= 8388608. {
        return 170;
    }
    let period = length / floor(length / 3.).max(1.);
    let shifted = position + period * 0.5 - 1.;
    let centre = shifted - floor(shifted / period) * period - period * 0.5;
    let distance = centre.abs() - 1.;
    ((0.5 - distance * width).clamp(0., 1.) * 255. + 0.5) as u8
}

/// Rust reference for a strip at a box-local origin, with clockwise widths and radii.
pub fn dash_strip(spec: [f32; 12], cols: usize, pixels: &mut [u8]) -> bool {
    if cols == 0 || pixels.is_empty() || pixels.len() % cols != 0 {
        return false;
    }
    let [ox, oy, w, h, top, right, bottom, left, tl, tr, br, bl] = spec;
    let rounded = [tl, tr, br, bl].iter().any(|&r| r > 0.);
    // Clockwise, starting where the top left arc meets the top edge.
    // Each corner takes the larger adjacent width for its dash spacing.
    let mut total = 0.;
    let edges =
        [(w, tl, tr, top, right), (h, tr, br, right, bottom), (w, br, bl, bottom, left), (h, bl, tl, left, top)].map(
            |(span, start, end, width, next)| {
                let offset = total;
                if width > 0. {
                    total += (span - start - end) / width;
                }
                let arc = total;
                let unit = width.max(next);
                if unit > 0. {
                    total += end * FRAC_PI_2 / unit;
                }
                (span, start, end, width, next, offset, arc, unit)
            },
        );
    let sample = |x: f32, y: f32| {
        let [t, r, b, l] = edges;
        let (edge, outgoing, along, depth) = match (x < w * 0.5, y < h * 0.5) {
            (false, true) => (t, r, x, y),
            (false, false) => (r, b, y, w - x),
            (true, false) => (b, l, w - x, h - y),
            (true, true) => (l, t, h - y, x),
        };
        let (span, _, end, width, next, _, arc, unit) = edge;
        let tangent = along - (span - end);
        let normal = end - depth;
        let (inset, stroke, args) = if end > 0. && tangent > 0. && normal > 0. {
            let stroke = if tangent > normal { next } else { width };
            (end - sqrt(tangent * tangent + normal * normal), stroke, [arc, total, unit, end, tangent, normal, 1.])
        } else {
            let (edge, along, depth) = if width <= 0. || (next > 0. && span - along - next < depth - width) {
                (outgoing, depth, span - along)
            } else {
                (edge, along, depth)
            };
            let (span, start, _, width, _, offset, _, _) = edge;
            if width <= 0. {
                return 0;
            }
            let args = if rounded {
                [offset + (along - start).max(0.) / width, total, width, 0., 0., 0., 1.]
            } else {
                [along / width, span / width, width, 0., 0., 0., 0.]
            };
            (depth, width, args)
        };
        let coverage = (0.5 + inset).min(0.5 + stroke - inset).min(stroke).clamp(0., 1.);
        if coverage <= 0. {
            return 0;
        }
        let alpha = dash_alpha(args);
        (f32::from(alpha) * coverage + 0.5) as u8
    };
    for (j, row) in pixels.chunks_exact_mut(cols).enumerate() {
        for (i, pixel) in row.iter_mut().enumerate() {
            *pixel = sample(ox + i as f32 + 0.5, oy + j as f32 + 0.5);
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint<'a>(
    rect: Rect,
    clip: [f32; 4],
    sides: [f32; 4],
    radii: [f32; 4],
    color: u32,
    masks: &mut impl MaskSource<'a>,
    scratch: &mut Scratch<'a>,
    push: &mut impl FnMut(DrawRecord) -> Result<(), Full>,
) -> Result<(), Full> {
    let [cx, cy, cw, ch] = clip;
    let Some(view) = rect.intersect(Rect::new(cx, cy, cw, ch)) else { return Ok(()) };
    // A stroke below half a mask level cannot contribute a byte of ink.
    // Do not let it consume the phase precision of its visible neighbours.
    let sides = sides.map(|d| if d < 0.5 / 255. { 0. } else { d });
    let [top, right, bottom, left] = sides;
    if !sides.iter().any(|&v| v > 0.) {
        return Ok(());
    }
    let [tl, tr, br, bl] = radii;

    // Partition on whole pixels before clipping. The two caps own the arcs;
    // the middle needs only the side strips. Never allocate the empty centre.
    let x0 = floor(view.x);
    let x1 = ceil(view.right());
    let y0 = floor(view.y);
    let y1 = ceil(view.bottom());
    let a = ceil(rect.y + top.max(tl).max(tr)).clamp(y0, y1);
    let b = floor(rect.bottom() - bottom.max(bl).max(br)).clamp(a, y1);
    let l = ceil(rect.x + left).clamp(x0, x1);
    let r = floor(rect.right() - right).clamp(l, x1);
    for (x, y, end_x, end_y) in [(x0, y0, x1, a), (x0, b, x1, y1), (x0, a, l, b), (r, a, x1, b)] {
        let (cols, rows) = ((end_x - x) as usize, (end_y - y) as usize);
        if cols == 0 || rows == 0 {
            continue;
        }
        if cols > u32::MAX as usize || rows > u32::MAX as usize {
            return Err(Full { needed: usize::MAX });
        }
        let pixels = scratch.alloc(cols.checked_mul(rows).ok_or(Full { needed: usize::MAX })?, 1)?;
        let spec = [x - rect.x, y - rect.y, rect.w, rect.h, top, right, bottom, left, tl, tr, br, bl];
        let filled = match inuit_inaug::fit() {
            Some(fit) => fit.dash_of(spec, cols, pixels),
            None => dash_strip(spec, cols, pixels),
        };
        if !filled {
            return Err(Full { needed: usize::MAX });
        }
        let extra = masks.install_path(MaskPage { width: cols as u32, height: rows as u32, pixels }, scratch)?;
        push(DrawRecord {
            op: op::BLIT,
            color,
            clip,
            rect: [x, y, cols as f32, rows as f32],
            detail: [0., 0., cols as f32, rows as f32],
            extra,
            border: 0.,
        })?;
    }
    Ok(())
}
