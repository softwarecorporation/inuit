//! The viewport tests of `inaug/scene/viewport.in`. A null effects pointer requests
//! an exact intersection instead of expanding the box for focus and shadow.

/// A grapheme in visual order, including spaces. Coordinates are relative to
/// the paragraph. A ligature shares its glyphs between several cells.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub start: usize,
    pub end: usize,
    pub glyph_end: usize,
    pub span: usize,
    pub level: u8,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

pub struct Viewport {
    mixed_pen: unsafe extern "C" fn(*const Cell, *const Cell, *const Cell, usize, usize, usize) -> usize,
    field_rows: unsafe extern "C" fn(*const u8, usize, usize, usize, usize, *mut usize),
    cell_at: unsafe extern "C" fn(*const u8, usize, usize, *const f32) -> usize,
    scroll_interior:
        unsafe extern "C" fn(*const f32, *const f32, isize, isize, *mut isize) -> usize,
    project_faces: unsafe extern "C" fn(*const f32, *const f32, *const f32, usize, *mut f32),
    clip_row: unsafe extern "C" fn(*const usize, *const usize, usize, *mut usize) -> usize,
    clip_radii: unsafe extern "C" fn(usize, *const f32, usize, *mut f32) -> usize,
    picture_columns: unsafe extern "C" fn(*const f32, usize, usize, *mut f32),
    rounded: unsafe extern "C" fn(*const usize, *const usize, usize, usize) -> usize,
    offscreen: unsafe extern "C" fn(*const usize, *const usize, *const usize) -> usize,
    visible: unsafe extern "C" fn(*const usize, *const usize, *const usize, *mut usize) -> usize,
    outside: extern "C" fn(usize, usize, usize, usize, usize) -> usize,
}

#[cfg(inauguration_viewport)]
pub fn viewport() -> Option<&'static Viewport> {
    unsafe extern "C" {
        #[link_name = "inuit-scene-mixed-pen"]
        fn mixed_pen(cell: *const Cell, first: *const Cell, last: *const Cell, ltr: usize, level: usize, left: usize) -> usize;
        #[link_name = "inuit-scene-field-rows"]
        fn field_rows(tops: *const u8, count: usize, stride: usize, target: usize, terminal: usize, span: *mut usize);
        #[link_name = "inuit-scene-cell-at"]
        fn cell_at(edges: *const u8, count: usize, stride: usize, query: *const f32) -> usize;
        #[link_name = "inuit-scene-scroll-interior"]
        fn scroll_interior(
            rect: *const f32,
            radii: *const f32,
            dx: isize,
            dy: isize,
            edges: *mut isize,
        ) -> usize;
        #[link_name = "inuit-scene-project-faces"]
        fn project_faces(rect: *const f32, lens: *const f32, vertices: *const f32, count: usize, edges: *mut f32);
        #[link_name = "inuit-scene-clip-row"]
        fn clip_row(rect: *const usize, radii: *const usize, py: usize, span: *mut usize) -> usize;
        #[link_name = "inuit-scene-clip-radii"]
        fn clip_radii(clip: usize, corners: *const f32, fallback: usize, out: *mut f32) -> usize;
        #[link_name = "inuit-scene-picture-columns"]
        fn picture_columns(axis: *const f32, first: usize, count: usize, out: *mut f32);
        #[link_name = "inuit-scene-rounded"]
        fn rounded(rect: *const usize, radii: *const usize, px: usize, py: usize) -> usize;
        #[link_name = "inuit-scene-offscreen"]
        fn offscreen(rect: *const usize, view: *const usize, effects: *const usize) -> usize;
        #[link_name = "inuit-scene-visible"]
        fn visible(
            rect: *const usize,
            view: *const usize,
            effects: *const usize,
            out: *mut usize,
        ) -> usize;
        #[link_name = "inuit-scene-outside"]
        safe fn outside(
            start: usize,
            size: usize,
            pad: usize,
            origin: usize,
            extent: usize,
        ) -> usize;
    }
    static VIEWPORT: Viewport = Viewport {
        mixed_pen,
        field_rows,
        cell_at,
        scroll_interior,
        project_faces,
        clip_row,
        clip_radii,
        picture_columns,
        rounded,
        offscreen,
        visible,
        outside,
    };
    crate::given(&VIEWPORT)
}

#[cfg(not(inauguration_viewport))]
pub fn viewport() -> Option<&'static Viewport> {
    None
}

fn bits(value: f32) -> usize {
    value.to_bits() as usize
}

/// Half-open pixel ranges for an already clipped reader box.
#[doc(hidden)]
#[inline]
pub fn reader_pixels(edges: [f32; 4], viewport: [u32; 2]) -> Option<[u32; 4]> {
    #[cfg(inauguration_viewport)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-reader-pixels"]
            fn pixels(edges: *mut u32, width: usize, height: usize);
        }
        let mut words = edges.map(f32::to_bits);
        // SAFETY: the four borrowed edges are replaced in place with pixel indices.
        unsafe { pixels(words.as_mut_ptr(), viewport[0] as usize, viewport[1] as usize); }
        return Some(words);
    }
    let _ = (edges, viewport);
    None
}

impl Viewport {
    pub fn mixed_pen(&self, cells: &[Cell], byte: usize) -> f32 {
        let Some(first) = cells.first() else { return 0. };
        let ltr = first.level == 0;
        let mut cell = core::ptr::null();
        let (mut lo, mut hi) = (0, cells.len());
        if let Some(i) = cells.iter().position(|c| c.start <= byte && byte < c.end) {
            cell = &cells[i];
            let tail = &cells[i + 1..];
            match cells[i].level {
                2 if i == 0 || cells[i - 1].level != 2 => {
                    lo = i;
                    hi = i + 1 + tail.iter().position(|c| c.level != 2).unwrap_or(tail.len());
                }
                1 if ltr => {
                    hi = i + 1 + tail.iter().position(|c| c.level == 0).unwrap_or(tail.len());
                    if cells[hi - 1].start == cells[i].start {
                        lo = cells[..i].iter().rposition(|c| c.level == 0).map_or(0, |j| j + 1);
                    }
                }
                _ => (),
            }
        }
        // SAFETY: both boundaries are live cells. A null target denotes the end pen.
        let bits = unsafe { (self.mixed_pen)(cell, &cells[lo], &cells[hi - 1], ltr as usize,
            core::mem::offset_of!(Cell, level), core::mem::offset_of!(Cell, left)) };
        f32::from_bits(bits as u32)
    }

    /// Span covering all rows tied for the nearest insertion point.
    pub fn field_rows<'a>(&self, cells: &'a [Cell], top: f32, terminal: f32) -> &'a [Cell] {
        let tops = cells.as_ptr().cast::<u8>().wrapping_add(core::mem::offset_of!(Cell, top));
        let mut span = [0; 2];
        // SAFETY: each repr(C) cell lends one f32 at top. The two returned
        // indices occupy separate native words, even for an empty slice.
        unsafe { (self.field_rows)(tops, cells.len(), size_of::<Cell>(), bits(top), bits(terminal), span.as_mut_ptr()) };
        cells.get(span[0]..span[1]).unwrap_or(cells)
    }

    /// First visual cell containing the point, including left and top edges only.
    pub fn cell_at(&self, cells: &[Cell], (ox, oy): (f32, f32), [x, y]: [f32; 2]) -> Option<usize> {
        let query = [ox, oy, x, y];
        let edges = cells.as_ptr().cast::<u8>().wrapping_add(core::mem::offset_of!(Cell, left));
        // SAFETY: repr(C) places four consecutive f32s at left. The callee
        // reads only those edges per cell and the four f32s of the query.
        let index = unsafe { (self.cell_at)(edges, cells.len(), size_of::<Cell>(), query.as_ptr()) };
        (index < cells.len()).then_some(index)
    }

    /// Intersect left, top, right and bottom with one fixed scroll clip.
    pub fn scroll_interior(
        &self,
        rect: [f32; 4],
        radii: [f32; 4],
        [dx, dy]: [i32; 2],
        bounds: [i32; 4],
    ) -> Option<[i32; 4]> {
        let mut edges = bounds.map(|n| n as isize);
        // SAFETY: each input lends four f32s and edges lends four writable words.
        let hit = unsafe {
            (self.scroll_interior)(
                rect.as_ptr(),
                radii.as_ptr(),
                dx as isize,
                dy as isize,
                edges.as_mut_ptr(),
            )
        };
        (hit == 1).then(|| edges.map(|n| n as i32))
    }

    /// Conservative left, top, right and bottom edges for each triangle.
    /// A near-plane crossing or overflow keeps the entire viewport eligible.
    pub fn project_faces(&self, rect: [f32; 4], lens: [f32; 3], vertices: &[[f32; 9]], edges: &mut [[f32; 4]]) {
        assert_eq!(vertices.len(), edges.len());
        edges.fill([f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY]);
        // SAFETY: each output has four floats and a corresponding nine-float input.
        unsafe {
            (self.project_faces)(rect.as_ptr(), lens.as_ptr(), vertices.as_ptr().cast(), edges.len(), edges.as_mut_ptr().cast())
        };
    }

    /// Source positions for consecutive device columns, given destination
    /// left and width followed by source left and width.
    pub fn picture_columns(&self, axis: [f32; 4], first: usize, out: &mut [f32]) {
        // SAFETY: axis lends four floats and out lends exactly count writable floats.
        unsafe { (self.picture_columns)(axis.as_ptr(), first, out.len(), out.as_mut_ptr()) };
    }

    /// Narrow a half-open range of device columns. None requests point sampling.
    pub fn clip_row(
        &self,
        rect: [f32; 4],
        radii: [f32; 4],
        y: f32,
        span: &mut [usize; 2],
    ) -> Option<bool> {
        if span[0] >= span[1] {
            return Some(false);
        }
        if span[1] > 1 << 23 {
            return None;
        }
        // SAFETY: the inputs lend four words each and span lends two writable words.
        let status = unsafe {
            (self.clip_row)(
                rect.map(bits).as_ptr(),
                radii.map(bits).as_ptr(),
                bits(y),
                span.as_mut_ptr(),
            )
        };
        match status {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    /// Resolve a node's rounded clip radii when clipping is enabled and any corner is positive.
    pub fn clip_radii(
        &self,
        clip: bool,
        corners: Option<[f32; 4]>,
        corner_radius: f32,
    ) -> Option<[f32; 4]> {
        let mut out = [0.0; 4];
        // SAFETY: corners is null or lends four floats, and out lends four writable floats.
        let hit = unsafe {
            (self.clip_radii)(
                usize::from(clip),
                corners.as_ref().map_or(core::ptr::null(), |c| c.as_ptr()),
                bits(corner_radius),
                out.as_mut_ptr(),
            )
        };
        (hit == 1).then_some(out)
    }

    pub fn rounded(&self, rect: [f32; 4], radii: [f32; 4], px: f32, py: f32) -> bool {
        // SAFETY: both arrays lend four readable words until the call returns.
        unsafe {
            (self.rounded)(
                rect.map(bits).as_ptr(),
                radii.map(bits).as_ptr(),
                bits(px),
                bits(py),
            ) == 1
        }
    }

    pub fn offscreen(&self, rect: [f32; 4], view: [f32; 4], effects: [f32; 4]) -> bool {
        // SAFETY: each argument lends four readable words for this call.
        unsafe {
            (self.offscreen)(
                rect.map(bits).as_ptr(),
                view.map(bits).as_ptr(),
                effects.map(bits).as_ptr(),
            ) == 1
        }
    }

    pub fn visible(
        &self,
        rect: [f32; 4],
        view: [f32; 4],
        effects: Option<[f32; 4]>,
    ) -> Option<[f32; 4]> {
        let effects = effects.map(|e| e.map(bits));
        let mut out = [0; 4];
        // SAFETY: the inputs and output each lend four words, except for absent effects.
        let hit = unsafe {
            (self.visible)(
                rect.map(bits).as_ptr(),
                view.map(bits).as_ptr(),
                effects.as_ref().map_or(core::ptr::null(), |e| e.as_ptr()),
                out.as_mut_ptr(),
            )
        };
        (hit == 1).then(|| out.map(|word| f32::from_bits(word as u32)))
    }

    pub fn outside(&self, start: f32, size: f32, pad: f32, origin: f32, extent: f32) -> bool {
        (self.outside)(
            bits(start),
            bits(size),
            bits(pad),
            bits(origin),
            bits(extent),
        ) == 1
    }
}
