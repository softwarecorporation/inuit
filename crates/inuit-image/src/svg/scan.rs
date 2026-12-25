//! Integrate horizontal coverage along eight scanlines per pixel row. Crossing
//! all subpaths together makes holes independent of their order in the file.
use super::{FULL, INVALID, ImageError, Matrix, Paint, path::Contour};
use alloc::vec::Vec;
use inuit_inaug::SvgEdge;

pub(super) fn over(dst: &mut [u8], src: &[u8], coverage: f64) {
    let alpha = coverage * src[3] as f64;
    if alpha <= 0. {
        return;
    }
    let back = dst[3] as f64 * (1. - alpha / 255.);
    let total = alpha + back;
    if total < 0.5 {
        return;
    }
    for i in 0..3 {
        dst[i] = ((src[i] as f64 * alpha + dst[i] as f64 * back) / total + 0.5) as u8
    }
    dst[3] = (total + 0.5) as u8;
}

pub(super) fn fill(
    out: &mut [u8],
    width: usize,
    paths: &[Contour],
    matrix: Matrix,
    even_odd: bool,
    paint: &Paint,
    alpha: f64,
) -> Result<(), ImageError> {
    let height = out.len() / 4 / width;
    let mut edges = Vec::new();
    let mut top = height;
    let mut bottom = 0;
    for contour in paths {
        let Some(&last) = contour.points.last() else {
            continue;
        };
        let mut from = matrix.map(last);
        edges.try_reserve(contour.points.len()).map_err(|_| FULL)?;
        for &p in &contour.points {
            let to = matrix.map(p);
            if !to.iter().all(|v| v.abs() <= 1e15) {
                return Err(INVALID);
            }
            let ([x, y], [end, high], wind) = if from[1] < to[1] {
                (from, to, 1)
            } else {
                (to, from, -1)
            };
            from = to;
            if y == high || high <= 0. || y >= height as f64 {
                continue;
            }
            top = top.min(y as usize);
            bottom = bottom.max(libm::ceil(high) as usize);
            edges.push(SvgEdge(x, y, end, high, wind, 0));
        }
    }
    if edges.is_empty() {
        return Ok(());
    }
    let mut hits = Vec::new();
    hits.try_reserve_exact(edges.len()).map_err(|_| FULL)?;
    let mut coverage = Vec::new();
    coverage.try_reserve_exact(width).map_err(|_| FULL)?;
    coverage.resize(width, 0.);
    let uniform = paint.uniform_row();
    let columns = alpha == 1. && bottom.min(height) > top + 1 && paint.opaque_columns();
    let mut spans = [0; 4];
    let rows = top..bottom.min(height);
    let mut sweep = inuit_inaug::SvgSweep::new(&mut edges, rows.len());
    for row in rows {
        let mut left = width;
        let mut right = 0;
        let mut single = columns;
        let candidates = sweep.row(row);
        for sample in 0..8 {
            let at = row as f64 + (sample as f64 + 0.5) / 8.;
            hits.clear();
            for &SvgEdge(x, y, end, high, wind, _) in candidates {
                if y <= at && at < high {
                    let cross = x + (end - x) * ((at - y) / (high - y));
                    hits.push((cross.clamp(0., width as f64), wind));
                }
            }
            hits.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            single &= hits.len() == 2;
            let mut winding = 0;
            let mut start = 0.;
            for &(end, wind) in &hits {
                let inside = if even_odd {
                    winding & 1 != 0
                } else {
                    winding != 0
                };
                if inside {
                    let first = start as usize;
                    let last = libm::ceil(end) as usize;
                    left = left.min(first);
                    right = right.max(last);
                    for (i, c) in coverage[first..last].iter_mut().enumerate() {
                        let x = (first + i) as f64;
                        *c += end.min(x + 1.) - x.max(start);
                    }
                }
                winding += wind;
                start = end;
            }
        }
        if !single || right <= left + 1 {
            spans[1] = 0;
        } else if inuit_inaug::svg_columns(&coverage, left, right, &mut spans) {
            let [_, _, start, end] = spans;
            let at = (row * width + start) * 4;
            let from = at - width * 4;
            out.copy_within(from..from + (end - start) * 4, at);
            coverage[start..end].fill(0.);
            if start == left && end == right {
                continue;
            }
        }
        let row_colour = match paint {
            Paint::Solid(c) => Some(*c),
            _ if uniform && right > left + 1 => Some(paint.sample([0.5, row as f64 + 0.5], true)),
            _ => None,
        };
        if let Some(colour) = row_colour
            && alpha == 1.
            && right > left + 1
            && inuit_inaug::svg_row(
                &mut out[(row * width + left) * 4..(row * width + right) * 4],
                &mut coverage[left..right],
                colour,
            )
        {
            continue;
        }
        for (col, value) in coverage.iter_mut().enumerate().take(right).skip(left) {
            let at = (row * width + col) * 4;
            let amount = core::mem::take(value);
            if amount > 0. {
                let colour = row_colour
                    .unwrap_or_else(|| paint.sample([col as f64 + 0.5, row as f64 + 0.5], false));
                over(&mut out[at..at + 4], &colour, alpha * amount / 8.);
            }
        }
    }
    Ok(())
}
