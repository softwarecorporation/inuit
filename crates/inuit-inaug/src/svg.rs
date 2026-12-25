//! SVG picture and OpenType glyph placement, in double precision.

#[derive(Clone, Copy)]
pub enum SvgFit {
    Meet,
    Slice,
    Stretch,
}

/// Compose a local SVG transform with its parent, in column order.
pub fn svg_compose(parent: [f64; 6], local: [f64; 6]) -> [f64; 6] {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-compose"]
            fn compose(parent: *const f64, local: *const f64, out: *mut f64);
        }
        let mut out = [0.; 6];
        // SAFETY: the two inputs and the separate output each hold six aligned words.
        unsafe { compose(parent.as_ptr(), local.as_ptr(), out.as_mut_ptr()) };
        return out;
    }
    let [a, b, c, d, e, f] = parent;
    let [i, j, k, l, x, y] = local;
    [
        a * i + c * j, b * i + d * j,
        a * k + c * l, b * k + d * l,
        a * x + c * y + e, b * x + d * y + f,
    ]
}

/// Return the two scales and translations from a viewBox to a viewport.
/// Alignment is a fraction of the spare (or cropped) space on each axis.
pub fn svg_view(
    [x, y, w, h]: [f64; 4],
    [dw, dh]: [f64; 2],
    [ax, ay]: [f64; 2],
    fit: SvgFit,
) -> [f64; 4] {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-view"]
            fn view(input: *const f64, mode: usize, out: *mut f64);
        }
        let input = [x, y, w, h, dw, dh, ax, ay];
        let mut out = [0.; 4];
        // SAFETY: the call reads eight aligned words and writes four disjoint words.
        unsafe { view(input.as_ptr(), fit as usize, out.as_mut_ptr()) };
        return out;
    }
    let (sx, sy) = (dw / w, dh / h);
    let scale = match fit {
        SvgFit::Stretch => return [sx, sy, 0. - x * sx, 0. - y * sy],
        SvgFit::Meet => sx.min(sy),
        SvgFit::Slice => sx.max(sy),
    };
    [
        scale,
        scale,
        (dw - w * scale) * ax - x * scale,
        (dh - h * scale) * ay - y * scale,
    ]
}
