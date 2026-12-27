//! SVG picture and OpenType glyph placement, in double precision.

#[derive(Clone, Copy)]
pub enum SvgFit {
    Meet,
    Slice,
    Stretch,
}

/// Resolve distinct lowercase presentation properties in a flat inline style.
pub fn svg_properties<'a, const N: usize>(style: &'a str, names: [&str; N]) -> [Option<&'a str>; N] {
    const { assert!(N <= 64) };
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-properties"]
            fn properties(text: *const u8, size: usize, keys: *const [usize; 2], count: usize,
                          important: *const u8, out: *mut [usize; 2]);
        }
        let keys = names.map(|s| [s.as_ptr() as usize, s.len()]);
        let mut spans = [[0; 2]; N];
        // SAFETY: each borrowed key has one output pair. The input and keyword live through the call.
        unsafe { properties(style.as_ptr(), style.len(), keys.as_ptr(), N, b"important".as_ptr(), spans.as_mut_ptr()) };
        return spans.map(|[start, end]| style.get(start..end).filter(|value| !value.is_empty()));
    }
    let mut result = [None; N];
    let mut priority = [false; N];
    for (key, value) in style.split(';').filter_map(|item| item.split_once(':')) {
        let Some(i) = names.iter().position(|name| key.trim_ascii().eq_ignore_ascii_case(name)) else { continue };
        let value = value.trim_ascii();
        if let Some((body, suffix)) = value.rsplit_once('!')
            && suffix.trim_ascii().eq_ignore_ascii_case("important")
        {
            let body = body.trim_ascii_end();
            if !body.is_empty() {
                result[i] = Some(body);
                priority[i] = true;
            }
        } else if !priority[i] && !value.is_empty() {
            result[i] = Some(value);
        }
    }
    result
}

pub fn svg_visible(value: &str, parent: bool) -> bool {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-visible"]
            fn visible(text: *const u8, size: usize, parent: usize, words: *const u8) -> usize;
        }
        let words = b"hiddencollapsevisibleinitial";
        // SAFETY: the call borrows the input bytes and the four complete keywords.
        return unsafe { visible(value.as_ptr(), value.len(), parent as usize, words.as_ptr()) != 0 };
    }
    if value.eq_ignore_ascii_case("hidden") || value.eq_ignore_ascii_case("collapse") {
        false
    } else {
        parent || value.eq_ignore_ascii_case("visible") || value.eq_ignore_ascii_case("initial")
    }
}

/// Resolve stop, gradient, defs and root colors in declaration order.
pub fn svg_color(values: [&str; 4]) -> &str {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-color"]
            fn resolve(values: *const [usize; 2], words: *const u8) -> usize;
        }
        let spans = values.map(|s| [s.as_ptr() as usize, s.len()]);
        let words = b"inheritunsetinitialcurrentcolor";
        // SAFETY: all four spans and the keyword table live through the call.
        let index = unsafe { resolve(spans.as_ptr(), words.as_ptr()) };
        return values.get(index).copied().unwrap_or("black");
    }
    values
        .into_iter()
        .find(|s| {
            !s.is_empty() && !s.eq_ignore_ascii_case("inherit") && !s.eq_ignore_ascii_case("unset")
        })
        .filter(|s| !s.eq_ignore_ascii_case("initial") && !s.eq_ignore_ascii_case("currentColor"))
        .unwrap_or("black")
}

/// Each row holds the gradient kind and a mask of declared fields, nearest first.
/// Missing fields read from the original gradient, which supplies the defaults.
pub fn svg_inherit(chain: &[[u8; 2]]) -> [u8; 8] {
    let mut sources = [0; 8];
    if chain.len() < 2 {
        return sources;
    }
    let chain = &chain[..chain.len().min(64)];
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-inherit"]
            fn inherit(chain: *const [u8; 2], count: usize, sources: *mut u8);
        }
        // SAFETY: the chain contains count pairs and each output bit indexes one byte.
        unsafe { inherit(chain.as_ptr(), chain.len(), sources.as_mut_ptr()) };
        return sources;
    }
    for (field, source) in sources.iter_mut().enumerate() {
        if let Some(index) = chain.iter().position(|&[kind, mask]| {
            (field < 4 || kind == chain[0][0]) && mask & (1 << field) != 0
        }) {
            *source = index as u8;
        }
    }
    sources
}

/// Resolve a nonzero cycle in place. Negative spans mark viewport distances;
/// positive spans use the author's scale. Zero signals underflow.
pub fn svg_dash_cycle(lengths: &mut [f64], scale: f64) -> f64 {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-dash-cycle"]
            fn cycle(lengths: *mut f64, count: usize, bits: u64) -> u64;
        }
        // SAFETY: the call reads and replaces only the count borrowed words.
        return f64::from_bits(unsafe { cycle(lengths.as_mut_ptr(), lengths.len(), scale.to_bits()) });
    }
    let mut period = 0.;
    for span in lengths.iter_mut() {
        if *span < 0. {
            *span = -*span;
        } else if *span > 0. {
            *span *= scale;
            if *span == 0. {
                return 0.;
            }
        }
        period += *span;
    }
    if lengths.len() % 2 == 1 { period *= 2.; }
    period
}

/// First slot (including the opposite lap of an odd list) and distance
/// left in it, given a phase reduced to one full cycle.
pub fn svg_dash_phase(lengths: &[f64], mut phase: f64) -> (usize, f64) {
    if lengths.is_empty() {
        return (0, 0.);
    }
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-dash-phase"]
            fn locate(lengths: *const f64, count: usize, bits: u64, out: *mut f64) -> usize;
        }
        let mut remaining = 0.;
        // SAFETY: the nonempty input is indexed modulo its length. One word is written.
        let slot = unsafe { locate(lengths.as_ptr(), lengths.len(), phase.to_bits(), &mut remaining) };
        return (slot, remaining);
    }
    let count = lengths.len();
    for i in 0..count + (count & 1) * count {
        let span = lengths[i % count];
        if phase == 0. || phase < span {
            return (i, span - phase);
        }
        phase -= span;
    }
    (0, lengths[0])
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

/// Gradient to screen coordinates, given two endpoints or [cx, cy, radius, 0].
pub fn svg_gradient(parent: [f64; 6], geometry: [f64; 4], radial: bool) -> [f64; 6] {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-gradient"]
            fn gradient(parent: *const f64, geometry: *const f64, radial: usize, out: *mut f64);
        }
        let mut out = [0.; 6];
        // SAFETY: the call reads six and four doubles and writes six separate doubles.
        unsafe { gradient(parent.as_ptr(), geometry.as_ptr(), radial as usize, out.as_mut_ptr()) };
        return out;
    }
    let [x, y, u, v] = geometry;
    let axis = if radial {
        [u, 0., 0., u, x, y]
    } else {
        [u - x, v - y, -(v - y), u - x, x, y]
    };
    svg_compose(parent, axis)
}

/// Fold a gradient position into a repeating or reflected unit interval.
pub fn svg_spread(t: f64, reflect: bool) -> f64 {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-spread"]
            fn spread(bits: u64, reflect: usize) -> u64;
        }
        // SAFETY: only scalar values cross this boundary.
        return f64::from_bits(unsafe { spread(t.to_bits(), reflect as usize) });
    }
    if t.abs() >= (1u64 << 53) as f64 || !t.is_finite() {
        return 0.;
    }
    let interval = t.abs() as u64;
    let part = t.abs() - interval as f64;
    let reverse = if reflect { interval % 2 == 1 } else { t < 0. && part != 0. };
    if reverse { 1. - part } else { part }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct SvgStop {
    pub offset: f64,
    pub rgba: [u8; 4],
}

/// Copy one alpha byte per complete RGBA pixel until either slice ends.
pub fn svg_mask(rgba: &[u8], pixels: &mut [u8]) {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-mask"]
            fn mask(rgba: *const u8, pixels: *mut u8, count: usize);
        }
        let count = pixels.len().min(rgba.len() / 4);
        // SAFETY: count bounds both the four-byte reads and the one-byte writes.
        unsafe { mask(rgba.as_ptr(), pixels.as_mut_ptr(), count) };
        return;
    }
    for (alpha, pixel) in pixels.iter_mut().zip(rgba.chunks_exact(4)) {
        *alpha = pixel[3];
    }
}

/// Half-open bounds of nonzero alpha in complete RGBA rows, or zeros for no ink.
pub fn svg_ink(pixels: &[u8], width: usize) -> [usize; 4] {
    if width == 0 || width > pixels.len() / 4 { return [0; 4]; }
    let height = pixels.len() / 4 / width;
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-ink"]
            fn ink(pixels: *const u8, width: usize, height: usize, out: *mut usize);
        }
        let mut bounds = [0; 4];
        // SAFETY: width and height cover only complete rows. The output holds four words.
        unsafe { ink(pixels.as_ptr(), width, height, bounds.as_mut_ptr()) };
        return bounds;
    }
    let mut bounds = [width, height, 0, 0];
    for (y, row) in pixels.chunks_exact(width * 4).enumerate() {
        for (x, pixel) in row.chunks_exact(4).enumerate() {
            if pixel[3] != 0 {
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].min(y);
                bounds[2] = bounds[2].max(x + 1);
                bounds[3] = y + 1;
            }
        }
    }
    if bounds[3] == 0 { [0; 4] } else { bounds }
}

/// Sample sorted stops at a position already folded by the spread method.
#[inline]
pub fn svg_stop(stops: &[SvgStop], t: f64, uniform_row: bool) -> [u8; 4] {
    if stops.is_empty() { return [0; 4]; }
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if uniform_row && crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-stop"]
            fn sample(stops: *const SvgStop, count: usize, position: u64) -> u64;
        }
        // SAFETY: the nonempty C-layout slice has a 16-byte stride. The reader
        // accesses only the double and four colour bytes, never the padding.
        return (unsafe { sample(stops.as_ptr(), stops.len(), t.to_bits()) } as u32).to_le_bytes();
    }
    let _ = uniform_row;
    let i = stops.partition_point(|stop| stop.offset <= t);
    if i == 0 { return stops[0].rgba; }
    let lo = stops[i - 1];
    let Some(hi) = stops.get(i) else { return lo.rgba; };
    let u = (t - lo.offset) / (hi.offset - lo.offset);
    core::array::from_fn(|k| {
        (lo.rgba[k] as f64 + (hi.rgba[k] as f64 - lo.rgba[k] as f64) * u + 0.5) as u8
    })
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct SvgEdge(pub f64, pub f64, pub f64, pub f64, pub i32, pub u32);

/// Sweep a path in increasing row order, borrowing its edge storage.
pub struct SvgSweep<'a> {
    edges: &'a mut [SvgEdge],
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    window: Option<[usize; 3]>,
}

impl<'a> SvgSweep<'a> {
    pub fn new(edges: &'a mut [SvgEdge], rows: usize) -> Self {
        #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
        let window = {
            unsafe extern "C" {
                #[link_name = "inuit-svg-sparse"]
                fn sparse(edges: *const SvgEdge, count: usize, rows: usize) -> u64;
            }
            // SAFETY: the slice lends exactly count initialized five-word records.
            let sweep = crate::asked() != 1 && unsafe { sparse(edges.as_ptr(), edges.len(), rows) != 0 };
            sweep.then(|| {
                edges.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
                [0; 3]
            })
        };
        let _ = rows;
        Self {
            #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
            window,
            edges,
        }
    }

    pub fn row(&mut self, row: usize) -> &[SvgEdge] {
        let edges = &mut *self.edges;
        #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
        if let Some(window) = &mut self.window {
            unsafe extern "C" {
                #[link_name = "inuit-svg-edges"]
                fn select(edges: *mut SvgEdge, count: usize, first: u64, last: u64, window: *mut usize);
            }
            let first = row as f64 + 0.0625;
            let last = row as f64 + 0.9375;
            // SAFETY: the two exclusive buffers hold five-word edges and three
            // cursor words. Only this sweep advances the cursor for this slice.
            unsafe {
                select(edges.as_mut_ptr(), edges.len(), first.to_bits(), last.to_bits(), window.as_mut_ptr());
            }
            return &edges[window[0]..window[1]];
        }
        let _ = row;
        edges
    }
}

/// For eight single-interval passes, update the opaque span in words 0..2
/// and write its overlap with the preceding row in words 2..4.
pub fn svg_columns(coverage: &[f64], left: usize, right: usize, spans: &mut [usize; 4]) -> bool {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if right <= coverage.len() && left <= right && crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-columns"]
            fn columns(coverage: *const f64, left: usize, right: usize, spans: *mut usize);
        }
        // SAFETY: the range is within coverage and spans has four exclusive words.
        unsafe { columns(coverage.as_ptr(), left, right, spans.as_mut_ptr()) };
        return spans[2] < spans[3];
    }
    let _ = (coverage, left, right, spans);
    false
}

/// Paint an opaque row and consume its eight-sample coverage, or leave both
/// slices untouched when the caller should use the ordinary pixel loop.
pub fn svg_row(pixels: &mut [u8], coverage: &mut [f64], rgba: [u8; 4]) -> bool {
    #[cfg(all(inauguration_svg, target_pointer_width = "64"))]
    if rgba[3] == 255 && pixels.len() / 4 >= coverage.len() && crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-svg-row"]
            fn row(pixels: *mut u8, coverage: *mut f64, count: usize, rgba: u64);
        }
        // SAFETY: the two exclusive slices hold four bytes and one double per pixel.
        unsafe {
            row(
                pixels.as_mut_ptr(), coverage.as_mut_ptr(), coverage.len(),
                u32::from_le_bytes(rgba).into(),
            );
        }
        return true;
    }
    let _ = (pixels, coverage, rgba);
    false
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
