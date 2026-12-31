//! The binding of `inaug/layout/layout.in` for geometry and text decisions.
//! That file imports `inaug/layout/style.in`, which imports
//! `inaug/layout/decimal.in` and `inaug/layout/soft.in`, so the library of `inaug/layout/paint.in`
//! holds all their functions.

/// Reads a size or a constraint given as a kind and the bits of a number, and
/// writes one word.
///
/// # Safety
///
/// Lend one writable word at `out`.
pub type One = unsafe extern "C" fn(kind: usize, bits: usize, out: *mut usize) -> isize;

/// Reads an axis and two constraints, each as a kind and the bits of a number,
/// and writes two words.
///
/// # Safety
///
/// Lend two writable words at `out`.
pub type Two = unsafe extern "C" fn(
    axis: usize,
    main_kind: usize,
    main_bits: usize,
    cross_kind: usize,
    cross_bits: usize,
    out: *mut usize,
) -> isize;

/// Gives the size of a node along one axis from the size it names for itself,
/// the size the caller fixed, the most the caller lets it take and the size of
/// its content, as bits of numbers of 32 bits.
pub type Sized = unsafe extern "C" fn(
    kind: usize,
    bits: usize,
    fixed: usize,
    fixed_bits: usize,
    limit: usize,
    limit_bits: usize,
    content: usize,
) -> usize;

/// Gives one of two sizes in a row and the other in a column.
pub type Pair = unsafe extern "C" fn(first: usize, second: usize, axis: usize) -> usize;

/// Gives how many gaps lie between `count` children, as the bits of a number.
pub type Gaps = unsafe extern "C" fn(count: usize) -> usize;

/// Gives the clip of a node inside its rectangle. The clip is four words at
/// `clip` when the first argument is 1, and absent when it is 0. The rectangle
/// is four words at `rect`. Writes four words to `out`.
pub type Clipped = unsafe extern "C" fn(
    has_clip: usize,
    clip: *const usize,
    rect: *const usize,
    out: *mut usize,
) -> isize;

/// The functions of `inaug/layout/layout.in`, each with the C calling convention.
pub struct Layout {
    /// `kind` is 1 for a number of points: writes its bits to `out[0]` and
    /// gives 1, or gives 0 for any other size.
    pub fixed: One,
    /// Gives the size of a node along one axis from the size it names for
    /// itself, the size the caller fixed, the most the caller lets it take and
    /// the size of its content, as bits of numbers of 32 bits. `fixed` and
    /// `limit` are 1 when there is such a size and 0 otherwise.
    pub sized: Sized,
    /// Gives the first of two sizes in a row and the second in a column.
    pub along: Pair,
    /// Gives the second of two sizes in a row and the first in a column.
    pub across: Pair,
    /// Gives the constraint on the width: writes its kind to `out[0]` and its
    /// bits to `out[1]`.
    pub width_of: Two,
    /// Gives the constraint on the height: writes its kind to `out[0]` and its
    /// bits to `out[1]`.
    pub height_of: Two,
    /// Gives the limit of a constraint: writes the bits of the limit to
    /// `out[0]` and gives 1, or gives 0 when the size is left to the content.
    pub limit_of: One,
    /// Gives how many gaps lie between `count` children, as the bits of a
    /// number.
    pub gaps: Gaps,
    /// Gives the clip of a node inside its rectangle. The clip is four words at
    /// `clip` when the first argument is 1, and absent when it is 0. The
    /// rectangle is four words at `rect`. Writes four words to `out`.
    pub clipped: Clipped,
}

// The functions of `inaug/layout/layout.in`, which only a build that has linked their library declares.
#[cfg(inauguration_layout)]
unsafe extern "C" {
    #[link_name = "inuit-layout-fixed"]
    pub(crate) fn fixed(kind: usize, bits: usize, out: *mut usize) -> isize;
    #[link_name = "inuit-layout-sized"]
    pub(crate) fn sized(
        kind: usize,
        bits: usize,
        fixed: usize,
        fixed_bits: usize,
        limit: usize,
        limit_bits: usize,
        content: usize,
    ) -> usize;
    #[link_name = "inuit-layout-cross"]
    fn cross(kind: usize, bits: usize, stretch: usize, fixed: usize, fixed_bits: usize,
        limit: usize, limit_bits: usize, margins: usize, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-along"]
    pub(crate) fn along(first: usize, second: usize, axis: usize) -> usize;
    #[link_name = "inuit-layout-across"]
    pub(crate) fn across(first: usize, second: usize, axis: usize) -> usize;
    #[link_name = "inuit-layout-width-of"]
    pub(crate) fn width_of(
        axis: usize,
        main_kind: usize,
        main_bits: usize,
        cross_kind: usize,
        cross_bits: usize,
        out: *mut usize,
    ) -> isize;
    #[link_name = "inuit-layout-height-of"]
    pub(crate) fn height_of(
        axis: usize,
        main_kind: usize,
        main_bits: usize,
        cross_kind: usize,
        cross_bits: usize,
        out: *mut usize,
    ) -> isize;
    #[link_name = "inuit-layout-limit-of"]
    pub(crate) fn limit_of(kind: usize, bits: usize, out: *mut usize) -> isize;
    #[link_name = "inuit-layout-gaps"]
    pub(crate) fn gaps(count: usize) -> usize;
    #[link_name = "inuit-layout-wrap"]
    fn wrap(items: *mut usize, count: usize, start: usize, room: usize, gap: usize, state: *mut usize) -> usize;
    #[link_name = "inuit-layout-balance"]
    safe fn balance(room: usize, used: usize, gap: usize, count: usize) -> usize;
    #[link_name = "inuit-layout-extent"]
    safe fn extent(used: usize, gap: usize, count: usize) -> usize;
    #[link_name = "inuit-layout-cross-extent"]
    safe fn cross_extent(width: usize, height: usize, axis: usize, margins: usize, current: usize) -> usize;
    #[link_name = "inuit-layout-main-extent"]
    safe fn main_extent(width: usize, height: usize, axis: usize, margins: usize, used: usize) -> usize;
    #[link_name = "inuit-layout-advance"]
    safe fn advance(width: usize, height: usize, axis: usize, before: usize, after: usize, gap: usize, cursor: usize) -> usize;
    #[link_name = "inuit-layout-outer"]
    safe fn outer(fit: usize, fixed: usize, padded: usize) -> usize;
    #[link_name = "inuit-layout-inset"]
    fn inset(padding: *mut usize, borders: *const usize) -> usize;
    #[link_name = "inuit-layout-box"]
    fn box_size(w: usize, h: usize, min_w: usize, min_h: usize, max_w: usize, max_h: usize, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-stack-bounds"]
    fn stack_bounds(
        fixed: usize,
        fixed_bits: usize,
        limit: usize,
        limit_bits: usize,
        min_bits: usize,
        max_bits: usize,
        inset_bits: usize,
        out: *mut usize,
    ) -> usize;
    #[link_name = "inuit-layout-wrap-room"]
    safe fn wrap_room(limit: usize, minimum: usize, maximum: usize, inset: usize) -> usize;
    #[link_name = "inuit-layout-scroll"]
    fn scroll_bounds(content: usize, room: usize, request: usize, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-overflows"]
    safe fn overflows(content: usize, room: usize) -> usize;
    #[link_name = "inuit-layout-inner-room"]
    safe fn inner_room(outer: usize, inset: usize) -> usize;
    #[link_name = "inuit-layout-child-room"]
    safe fn child_room(room: usize, used: usize, gap: usize, count: usize, margins: usize, wrap: usize, shrink: usize, fills: usize) -> usize;
    #[link_name = "inuit-layout-justify"]
    fn justify(room: usize, used: usize, gap: usize, count: usize, mode: usize, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-align"]
    safe fn align_child(width: usize, height: usize, axis: usize, room: usize, near: usize, far: usize, mode: usize) -> usize;
    #[link_name = "inuit-layout-inline-row"]
    fn inline_row(top: usize, size: usize, height: usize, ascent: usize, minimum: usize, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-line-end"]
    fn line_end(x: usize, advance: usize, gap: usize, marker: usize, limit: usize, out: *mut usize) -> usize;
    #[cfg(target_pointer_width = "64")]
    #[link_name = "inuit-layout-gap-rows"]
    fn repeat_rows(pens: *const u8, stride: usize, len: usize, count: usize, remaining: usize, metrics: *const usize) -> usize;
    #[link_name = "inuit-layout-hebrew-class"]
    safe fn hebrew_class(ch: usize) -> usize;
    #[link_name = "inuit-layout-number-run"]
    fn number_run(text: *const u8, len: usize, at: usize) -> isize;
    #[link_name = "inuit-layout-ink-count"]
    fn printable_ink(text: *const u8, len: usize) -> isize;
    #[link_name = "inuit-layout-free-mark"]
    fn free_mark(advance: i64, left: i64, right: i64, edge: i64, near: i64, em: i64, above: i64, out: *mut i64) -> i64;
    #[link_name = "inuit-layout-mark-origin"]
    fn mark_origin(x: usize, baseline: usize, parent_x: usize, parent_y: usize, mark_x: usize, mark_y: usize, scale: usize, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-font-axis"]
    safe fn font_axis(bits: u64, slant: usize) -> i64;
    #[link_name = "inuit-layout-text-origin"]
    fn text_origin(horizontal: usize, vertical: usize, align: usize, rtl: usize, multiline: usize, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-caret-shift"]
    safe fn caret_shift(pen: usize, width: usize, left: usize, right: usize, bar: usize) -> usize;
    #[link_name = "inuit-layout-row-shift"]
    safe fn row_shift(caret: usize, anchor: usize, start: usize, end: usize, line: usize, height: usize) -> usize;
    #[link_name = "inuit-layout-grid-lines"]
    fn grid_lines(start: isize, end: isize, start_span: isize, end_span: isize, out: *mut isize) -> isize;
    #[link_name = "inuit-layout-grid-flow"]
    fn grid_flow(count: usize, span: isize, columns: isize, rows: isize, out: *mut isize) -> usize;
    #[link_name = "inuit-layout-grid-place"]
    fn grid_place(areas: *mut grid_cells::Area, count: usize, columns: isize, rows: isize,
        work: *mut u64, out: *mut isize) -> usize;
    #[link_name = "inuit-layout-grid-rows"]
    fn grid_rows(areas: *mut grid_cells::Area, count: usize, left: isize) -> usize;
    #[link_name = "inuit-layout-grid-order"]
    fn grid_order(areas: *const grid_cells::Area, order: *mut u32, count: usize, rows: usize) -> usize;
    #[link_name = "inuit-layout-grid-sparse"]
    fn grid_sparse(areas: *mut grid_cells::Area, count: usize, left: isize, top: isize, right: isize, rows: isize) -> isize;
    #[link_name = "inuit-layout-grid-expiry"]
    fn grid_expiry(areas: *mut grid_cells::Area, count: usize, left: isize, top: isize, right: isize, rows: isize,
        work: *mut u64) -> isize;
    #[link_name = "inuit-layout-grid-single"]
    safe fn grid_single(current: usize, weight: usize, request: usize) -> usize;
    #[link_name = "inuit-layout-grid-checkpoints"]
    fn grid_checkpoints(out: *mut grid_cells::Track, slots: usize, count: usize, size: usize, gap: usize) -> usize;
    #[link_name = "inuit-layout-grid-advance"]
    safe fn grid_advance(offset: usize, step: usize, count: usize) -> usize;
    #[link_name = "inuit-layout-grid-contribution"]
    safe fn grid_contribution(size: usize, gaps: usize, gap: usize, used: usize, fractions: usize, autos: usize) -> usize;
    #[link_name = "inuit-layout-grid-space"]
    fn grid_space(rigid: usize, auto: usize, weight: usize, unit: usize, count: usize,
        fixed: usize, limit: usize, minimum: usize, wrap: usize, out: *mut usize) -> usize;
    #[link_name = "inuit-layout-clipped"]
    pub(crate) fn clipped(
        has_clip: usize,
        clip: *const usize,
        rect: *const usize,
        out: *mut usize,
    ) -> isize;

}

// Shared scratch representation, private to the layout and its binding.
#[doc(hidden)]
pub mod grid_cells {
    // After sizing, weight holds the offset instead of the fraction weight.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Track {
        pub size: f32,
        pub weight: f32,
    }

    #[cfg(inauguration_layout)]
    pub fn checkpoints(out: &mut [Track], count: usize, size: f32, gap: f32) -> Option<f32> {
        super::layout()?;
        // SAFETY: the helper checks the slot count before writing two f32s per slot.
        let bits = unsafe { super::grid_checkpoints(out.as_mut_ptr(), out.len(), count,
            size.to_bits() as usize, gap.to_bits() as usize) };
        u32::try_from(bits).ok().map(f32::from_bits)
    }

    #[cfg(not(inauguration_layout))]
    pub fn checkpoints(_: &mut [Track], _: usize, _: f32, _: f32) -> Option<f32> { None }

    #[cfg(inauguration_layout)]
    pub fn advance(offset: f32, step: f32, count: usize) -> Option<f32> {
        super::layout()?;
        let bits = super::grid_advance(offset.to_bits() as usize, step.to_bits() as usize, count);
        u32::try_from(bits).ok().map(f32::from_bits)
    }

    #[cfg(not(inauguration_layout))]
    pub fn advance(_: f32, _: f32, _: usize) -> Option<f32> { None }

    #[repr(C)]
    #[derive(Clone, Copy, Default, PartialEq)]
    pub struct Lines {
        pub start: i32,
        pub span: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default, PartialEq)]
    pub struct Area {
        pub col: Lines,
        pub row: Lines,
    }

    /// None means no linked layout. A failed placement may have written starts.
    #[cfg(inauguration_layout)]
    #[inline(never)]
    pub fn place(areas: &mut [Area], columns: i32, rows: i32) -> Option<Result<Area, ()>> {
        super::layout()?;
        let mut work = [0u64; 72];
        let mut out = [0isize; 4];
        // SAFETY: each Area contains two consecutive start/span pairs. The
        // expiry table and four output words are separate from the area loan.
        let status = unsafe { super::grid_place(areas.as_mut_ptr(), areas.len(), columns as isize,
            rows as isize, work.as_mut_ptr(), out.as_mut_ptr()) };
        let [left, width, top, height] = out.map(|v| v as i32);
        Some(if status == 1 {
            Ok(Area { col: Lines { start: left, span: width }, row: Lines { start: top, span: height } })
        } else { Err(()) })
    }

    #[cfg(not(inauguration_layout))]
    pub fn place(_: &mut [Area], _: i32, _: i32) -> Option<Result<Area, ()>> { None }

    pub fn sort_spans(areas: &[Area], order: &mut [u32], rows: bool) {
        #[cfg(inauguration_layout)]
        if super::layout().is_some() {
            assert!(order.iter().all(|&i| (i as usize) < areas.len()));
            // SAFETY: each checked index selects one four-i32 area. The heap
            // only permutes these indices within the exclusive order slice.
            unsafe { super::grid_order(areas.as_ptr(), order.as_mut_ptr(), order.len(), rows.into()) };
            return;
        }
        order.sort_unstable_by_key(|&i| {
            let a = areas[i as usize];
            (if rows { a.row.span } else { a.col.span }, i)
        });
    }

    #[cfg(inauguration_layout)]
    pub fn place_rows(areas: &mut [Area], left: i32) -> Option<bool> {
        super::layout()?;
        // SAFETY: each record is four consecutive i32s. The helper scans
        // exactly this slice and writes only column starts, retaining nothing.
        match unsafe { super::grid_rows(areas.as_mut_ptr(), areas.len(), left as isize) } {
            2 => None, // Preflight declined the entire table before any write.
            status => Some(status == 1),
        }
    }

    #[cfg(not(inauguration_layout))]
    pub fn place_rows(_: &mut [Area], _: i32) -> Option<bool> {
        None
    }

    #[cfg(inauguration_layout)]
    #[inline(never)]
    pub fn place_expiring(areas: &mut [Area], left: i32, top: i32, right: i32, rows: i32) -> Option<i32> {
        super::layout()?;
        let mut work = [0u64; 72];
        // SAFETY: the helper borrows 128 i32 expiries and eight pointers. It
        // only updates automatic starts in the disjoint four-i32 records.
        let bottom = unsafe { super::grid_expiry(areas.as_mut_ptr(), areas.len(), left as isize,
            top as isize, right as isize, rows as isize, work.as_mut_ptr()) };
        (bottom != -2).then_some(bottom as i32)
    }

    #[cfg(not(inauguration_layout))]
    pub fn place_expiring(_: &mut [Area], _: i32, _: i32, _: i32, _: i32) -> Option<i32> {
        None
    }

    #[cfg(inauguration_layout)]
    pub fn place_sparse(areas: &mut [Area], left: i32, top: i32, right: i32, rows: i32) -> Option<i32> {
        super::layout()?;
        // SAFETY: the helper only writes starts of records inside this exclusive slice.
        let bottom = unsafe { super::grid_sparse(areas.as_mut_ptr(), areas.len(), left as isize,
            top as isize, right as isize, rows as isize) };
        (bottom != -2).then_some(bottom as i32)
    }

    #[cfg(not(inauguration_layout))]
    pub fn place_sparse(_: &mut [Area], _: i32, _: i32, _: i32, _: i32) -> Option<i32> {
        None
    }
}

/// The functions of `inaug/layout/layout.in`.
#[cfg(inauguration_layout)]
static LAYOUT: Layout = Layout {
    fixed,
    sized,
    along,
    across,
    width_of,
    height_of,
    limit_of,
    gaps,
    clipped,
};

/// The functions of `inaug/layout/layout.in`, or `None` without the library.
#[cfg(inauguration_layout)]
pub fn layout() -> Option<&'static Layout> {
    crate::given(&LAYOUT)
}

#[cfg(not(inauguration_layout))]
pub fn layout() -> Option<&'static Layout> {
    None
}

#[doc(hidden)]
#[cfg(inauguration_layout)]
pub fn grid_single_of(current: f32, weight: f32, request: f32) -> Option<f32> {
    layout()?;
    let bits = grid_single(current.to_bits() as usize, weight.to_bits() as usize, request.to_bits() as usize);
    Some(f32::from_bits(bits as u32))
}

#[doc(hidden)]
#[cfg(not(inauguration_layout))]
pub fn grid_single_of(_: f32, _: f32, _: f32) -> Option<f32> {
    None
}

#[doc(hidden)]
#[cfg(inauguration_layout)]
pub fn grid_contribution_of(values: [f32; 4], fractions: bool, autos: usize) -> Option<f32> {
    layout()?;
    let [size, gaps, gap, used] = values.map(|n| n.to_bits() as usize);
    let bits = grid_contribution(size, gaps, gap, used, fractions.into(), (autos as f32).to_bits() as usize);
    Some(f32::from_bits(bits as u32))
}

#[doc(hidden)]
#[cfg(not(inauguration_layout))]
pub fn grid_contribution_of(_: [f32; 4], _: bool, _: usize) -> Option<f32> {
    None
}

// Private protocol between the two layout crates: spare room for fractions,
// optional shrink ratio and extra space per automatic track.
#[doc(hidden)]
#[cfg(inauguration_layout)]
#[inline]
pub fn grid_space_of(
    totals: [f32; 5], fixed: Option<f32>, limit: Option<f32>, minimum: f32, wrap: bool,
) -> Option<(f32, Option<f32>, f32)> {
    layout()?;
    const ABSENT: usize = 1 << 32;
    let bits = |n: f32| n.to_bits() as usize;
    let [rigid, auto, weight, unit, count] = totals.map(bits);
    let mut out = [0usize; 2];
    // SAFETY: grid-space writes exactly two words and retains no pointer.
    let spare = unsafe {
        grid_space(rigid, auto, weight, unit, count, fixed.map_or(ABSENT, bits),
            limit.map_or(ABSENT, bits), bits(minimum), wrap.into(), out.as_mut_ptr())
    };
    let number = |word: usize| f32::from_bits(word as u32);
    Some((number(spare), (out[0] != ABSENT).then(|| number(out[0])), number(out[1])))
}

#[doc(hidden)]
#[cfg(not(inauguration_layout))]
pub fn grid_space_of(_: [f32; 5], _: Option<f32>, _: Option<f32>, _: f32, _: bool) -> Option<(f32, Option<f32>, f32)> {
    None
}

#[doc(hidden)]
#[cfg(inauguration_layout)]
pub fn grid_flow_of(count: usize, span: i32, columns: i32, rows: i32) -> Option<(usize, i32, i32)> {
    layout()?;
    let mut out = [0isize; 2];
    // SAFETY: grid-flow writes at most two words and keeps no pointer.
    let across = unsafe { grid_flow(count, span as isize, columns as isize, rows as isize, out.as_mut_ptr()) };
    (across != 0).then_some((across, out[0] as i32, out[1] as i32))
}

#[doc(hidden)]
#[cfg(not(inauguration_layout))]
pub fn grid_flow_of(_: usize, _: i32, _: i32, _: i32) -> Option<(usize, i32, i32)> {
    None
}

/// Resolve a grid interval before auto-placement. Missing lines use i32::MIN.
#[cfg(inauguration_layout)]
pub fn grid_lines_of(start: i32, end: i32, start_span: i32, end_span: i32) -> Option<(i32, i32)> {
    layout()?;
    let mut out = [0isize; 2];
    // SAFETY: the function writes the first line and span into two words.
    unsafe { grid_lines(start as isize, end as isize, start_span as isize, end_span as isize, out.as_mut_ptr()) };
    Some((out[0] as i32, out[1] as i32))
}

#[cfg(not(inauguration_layout))]
pub fn grid_lines_of(_: i32, _: i32, _: i32, _: i32) -> Option<(i32, i32)> {
    None
}

/// The cross-axis constraint as a kind and the bits of its length.
#[cfg(inauguration_layout)]
pub fn cross_of(kind: usize, bits: usize, stretch: bool, fixed: Option<f32>, limit: Option<f32>, margins: f32) -> Option<(usize, usize)> {
    layout()?;
    let mut out = [0; 2];
    let word = |value: f32| value.to_bits() as usize;
    // SAFETY: the native function writes the constraint into two words.
    unsafe {
        cross(kind, bits, stretch.into(), fixed.is_some().into(), word(fixed.unwrap_or_default()),
            limit.is_some().into(), word(limit.unwrap_or_default()), word(margins), out.as_mut_ptr());
    }
    Some((out[0], out[1]))
}

#[cfg(not(inauguration_layout))]
pub fn cross_of(_: usize, _: usize, _: bool, _: Option<f32>, _: Option<f32>, _: f32) -> Option<(usize, usize)> {
    None
}

/// Outer length before applying the stack's minimum and maximum.
#[cfg(inauguration_layout)]
pub fn outer_of(fit: bool, fixed: Option<f32>, padded: f32) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    Some(f32::from_bits(outer(fit.into(), fixed.map_or(1 << 32, bits), bits(padded)) as u32))
}

#[cfg(not(inauguration_layout))]
pub fn outer_of(_: bool, _: Option<f32>, _: f32) -> Option<f32> {
    None
}

/// Main-axis cursor after placing one child and its following gap.
#[cfg(inauguration_layout)]
pub fn advance_of(size: (f32, f32), row: bool, before: f32, after: f32, gap: f32, cursor: f32) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let next = advance(bits(size.0), bits(size.1), row.into(), bits(before), bits(after), bits(gap), bits(cursor));
    Some(f32::from_bits(next as u32))
}

#[cfg(not(inauguration_layout))]
pub fn advance_of(_: (f32, f32), _: bool, _: f32, _: f32, _: f32, _: f32) -> Option<f32> {
    None
}

/// Running main size including child margins but not gaps.
#[cfg(inauguration_layout)]
pub fn main_extent_of(size: (f32, f32), row: bool, margins: f32, used: f32) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let extent = main_extent(bits(size.0), bits(size.1), row.into(), bits(margins), bits(used));
    Some(f32::from_bits(extent as u32))
}

#[cfg(not(inauguration_layout))]
pub fn main_extent_of(_: (f32, f32), _: bool, _: f32, _: f32) -> Option<f32> {
    None
}

/// Largest outer cross size so far, starting at zero before the first child.
#[cfg(inauguration_layout)]
pub fn cross_extent_of(size: (f32, f32), row: bool, margins: f32, current: f32) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let extent = cross_extent(bits(size.0), bits(size.1), row.into(), bits(margins), bits(current));
    Some(f32::from_bits(extent as u32))
}

#[cfg(not(inauguration_layout))]
pub fn cross_extent_of(_: (f32, f32), _: bool, _: f32, _: f32) -> Option<f32> {
    None
}

/// Stack cross-axis offset for start/stretch (0), centre (1) or end (2).
#[cfg(inauguration_layout)]
pub fn align_of(size: (f32, f32), row: bool, room: f32, near: f32, far: f32, mode: u8) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let offset = align_child(bits(size.0), bits(size.1), row.into(), bits(room), bits(near), bits(far), mode.into());
    Some(f32::from_bits(offset as u32))
}

#[cfg(not(inauguration_layout))]
pub fn align_of(_: (f32, f32), _: bool, _: f32, _: f32, _: f32, _: u8) -> Option<f32> {
    None
}

/// Replace outer (width, height, unused) triples with completed lines
/// (exclusive end, tallest, sum of widths). Lengths are f32 bits. Start
/// with five zero words and retain them across batches: used width, tallest,
/// width without gaps, widest completed line and sum of completed heights.
pub type Wrap = fn(&mut [[usize; 3]], usize, f32, f32, &mut [usize; 5]) -> usize;

#[cfg(inauguration_layout)]
pub fn wrap_planner() -> Option<Wrap> {
    layout()?;
    Some(|items, start, room, gap, state| {
        // SAFETY: each triple is read before reuse, at most one line per
        // child is written, and state lends exactly five disjoint words.
        unsafe { wrap(items.as_mut_ptr().cast(), items.len(), start, room.to_bits() as usize,
            gap.to_bits() as usize, state.as_mut_ptr()) }
    })
}

#[cfg(not(inauguration_layout))]
pub fn wrap_planner() -> Option<Wrap> {
    None
}

/// Measured length including the gaps between children or wrapped lines.
#[cfg(inauguration_layout)]
pub fn stack_extent_of(used: f32, gap: f32, count: usize) -> Option<f32> {
    layout()?;
    Some(f32::from_bits(extent(used.to_bits() as usize, gap.to_bits() as usize, count) as u32))
}

#[cfg(not(inauguration_layout))]
pub fn stack_extent_of(_: f32, _: f32, _: usize) -> Option<f32> {
    None
}

/// Signed space to distribute after measuring children, including all gaps.
#[cfg(inauguration_layout)]
pub fn stack_balance_of(room: f32, used: f32, gap: f32, count: usize) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    Some(f32::from_bits(balance(bits(room), bits(used), bits(gap), count) as u32))
}

#[cfg(not(inauguration_layout))]
pub fn stack_balance_of(_: f32, _: f32, _: f32, _: usize) -> Option<f32> {
    None
}

/// Content insets in top, right, bottom, left order.
#[cfg(inauguration_layout)]
pub fn inset_of(padding: [f32; 4], borders: [f32; 4]) -> Option<[f32; 4]> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let mut edges = padding.map(bits);
    // SAFETY: both arrays hold four words. Only the padding array is writable.
    unsafe { inset(edges.as_mut_ptr(), borders.map(bits).as_ptr()) };
    Some(edges.map(|v| f32::from_bits(v as u32)))
}

#[cfg(not(inauguration_layout))]
pub fn inset_of(_: [f32; 4], _: [f32; 4]) -> Option<[f32; 4]> {
    None
}

/// Final width and height after applying the style limits on each axis.
#[cfg(inauguration_layout)]
pub fn box_size_of(w: f32, h: f32, min_w: f32, min_h: f32, max_w: f32, max_h: f32) -> Option<(f32, f32)> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let mut out = [0; 2];
    // SAFETY: the native function writes only the two dimensions.
    unsafe { box_size(bits(w), bits(h), bits(min_w), bits(min_h), bits(max_w), bits(max_h), out.as_mut_ptr()) };
    Some((f32::from_bits(out[0] as u32), f32::from_bits(out[1] as u32)))
}

#[cfg(not(inauguration_layout))]
pub fn box_size_of(_: f32, _: f32, _: f32, _: f32, _: f32, _: f32) -> Option<(f32, f32)> {
    None
}

/// Clamped outer bound and non-negative inner room for one stack axis:
/// `(fixed, limit, inner, stack)`.
#[cfg(inauguration_layout)]
pub fn stack_bounds_of(
    fixed: Option<f32>,
    limit: Option<f32>,
    min: f32,
    max: f32,
    inset: f32,
) -> Option<(Option<f32>, Option<f32>, Option<f32>, Option<f32>)> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let mut out = [0; 2];
    // SAFETY: the native function writes at most the two words of `out`.
    let code = unsafe {
        stack_bounds(
            usize::from(fixed.is_some()),
            fixed.map_or(0, bits),
            usize::from(limit.is_some()),
            limit.map_or(0, bits),
            bits(min),
            bits(max),
            bits(inset),
            out.as_mut_ptr(),
        )
    };
    let outer = f32::from_bits(out[0] as u32);
    let inner = f32::from_bits(out[1] as u32);
    match code {
        0 => Some((None, None, None, None)),
        1 => Some((None, Some(outer), Some(inner), None)),
        2 => Some((Some(outer), Some(outer), Some(inner), Some(inner))),
        _ => None,
    }
}

#[cfg(not(inauguration_layout))]
pub fn stack_bounds_of(
    _: Option<f32>,
    _: Option<f32>,
    _: f32,
    _: f32,
    _: f32,
) -> Option<(Option<f32>, Option<f32>, Option<f32>, Option<f32>)> {
    None
}

/// Space inside the padding and border of a resolved box.
#[cfg(inauguration_layout)]
pub fn inner_room_of(outer: f32, inset: f32) -> Option<f32> {
    layout()?;
    Some(f32::from_bits(inner_room(outer.to_bits() as usize, inset.to_bits() as usize) as u32))
}

#[cfg(not(inauguration_layout))]
pub fn inner_room_of(_: f32, _: f32) -> Option<f32> {
    None
}

/// Inner width of an unfixed wrapping row. `Some(None)` leaves it unconstrained.
#[cfg(inauguration_layout)]
pub fn wrap_room_of(limit: Option<f32>, min: f32, max: f32, inset: f32) -> Option<Option<f32>> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let room = wrap_room(limit.map_or(1 << 32, bits), bits(min), bits(max), bits(inset));
    Some(u32::try_from(room).ok().map(f32::from_bits))
}

#[cfg(not(inauguration_layout))]
pub fn wrap_room_of(_: Option<f32>, _: f32, _: f32, _: f32) -> Option<Option<f32>> {
    None
}

/// Whether the measured extent exceeds the half-pixel warning tolerance.
#[cfg(inauguration_layout)]
pub fn overflows_of(content: f32, room: f32) -> Option<bool> {
    layout()?;
    Some(overflows(content.to_bits() as usize, room.to_bits() as usize) != 0)
}

#[cfg(not(inauguration_layout))]
pub fn overflows_of(_: f32, _: f32) -> Option<bool> {
    None
}

/// Applied offset and maximum travel inside the padded viewport, in device pixels.
#[cfg(inauguration_layout)]
pub fn scroll_bounds_of(content: f32, room: f32, request: f32) -> Option<(f32, f32)> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let mut out = [0; 2];
    // SAFETY: the native function writes the offset and limit into two words.
    unsafe { scroll_bounds(bits(content), bits(room), bits(request), out.as_mut_ptr()) };
    Some((f32::from_bits(out[0] as u32), f32::from_bits(out[1] as u32)))
}

#[cfg(not(inauguration_layout))]
pub fn scroll_bounds_of(_: f32, _: f32, _: f32) -> Option<(f32, f32)> {
    None
}

/// Main-axis room for the first measurement of an unfixed stack child.
#[cfg(inauguration_layout)]
pub fn child_room_of(room: f32, used: f32, gap: f32, count: usize, margins: f32, wrap: bool, shrink: bool, fills: bool) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let result = child_room(bits(room), bits(used), bits(gap), count, bits(margins), wrap.into(), shrink.into(), fills.into());
    Some(f32::from_bits(result as u32))
}

#[cfg(not(inauguration_layout))]
pub fn child_room_of(_: f32, _: f32, _: f32, _: usize, _: f32, _: bool, _: bool, _: bool) -> Option<f32> {
    None
}

/// First child offset and gap for start, centre, end, space-between or centre including overflow (4).
#[cfg(inauguration_layout)]
pub fn justify_of(room: f32, used: f32, gap: f32, count: usize, mode: u8) -> Option<(f32, f32)> {
    layout()?;
    let mut out = [0; 2];
    let bits = |v: f32| v.to_bits() as usize;
    // SAFETY: the native function writes the offset and gap into two words.
    unsafe { justify(bits(room), bits(used), bits(gap), count, mode.into(), out.as_mut_ptr()) };
    Some((f32::from_bits(out[0] as u32), f32::from_bits(out[1] as u32)))
}

#[cfg(not(inauguration_layout))]
pub fn justify_of(_: f32, _: f32, _: f32, _: usize, _: u8) -> Option<(f32, f32)> {
    None
}

/// Anchor lookup for a stack separated from its base by wrapping.
#[doc(hidden)]
pub enum GapScript { Blocked, Common, Latin, CheckFeatures }

#[doc(hidden)]
pub fn gap_script_of(before: Option<&u8>, after: Option<char>, same_row: bool) -> GapScript {
    use GapScript::*;
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-layout-gap-script"]
            safe fn select(before: usize, after: usize, same_row: usize) -> usize;
        }
        return match select(*before.unwrap_or(&b'\n') as usize, after.unwrap_or('\n') as usize, same_row.into()) {
            1 => Common, 2 => Latin, 3 => CheckFeatures, _ => Blocked,
        };
    }
    if matches!(before, None | Some(b'\n')) && after.is_some_and(|c| c.is_ascii_digit() || c.is_ascii_punctuation()) {
        return CheckFeatures;
    }
    if before.is_some_and(|b| !b.is_ascii_control() && !b.is_ascii_alphabetic())
        || after.is_some_and(|c| !c.is_ascii_control() && !c.is_ascii_alphabetic()) { return Blocked; }
    if after.is_some_and(|c| c.is_ascii_alphabetic()) && (before.is_none_or(u8::is_ascii_control) || same_row) {
        Latin
    } else { Common }
}

/// Whether the Latin suffix of a mixed field has a replayable joined accent.
#[doc(hidden)]
pub fn joined_accent_of(before: &str, marks: &str, tail: &str, maps: impl Fn(char) -> bool) -> Option<bool> {
    #[cfg(inauguration_layout)]
    {
        layout()?;
        unsafe extern "C" {
            #[link_name = "inuit-layout-joined-accent"]
            fn scan(before: *const (), chars: *mut (), tail: *const (), font: *const ()) -> usize;
        }
        let mut chars = marks;
        let font: &dyn Fn(char) -> bool = &maps;
        // SAFETY: the synchronous scan lends each handle only to its Rust accessor.
        Some(unsafe { scan((&raw const before).cast(), (&raw mut chars).cast(),
            (&raw const tail).cast(), (&raw const font).cast()) != 0 })
    }
    #[cfg(not(inauguration_layout))]
    { let _ = (before, marks, tail, maps); None }
}

/// Whether an input needs a synthetic span for missing accents.
#[doc(hidden)]
pub fn missing_accent_of(text: &str, multiline: bool, maps: impl Fn(char) -> bool) -> bool {
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-layout-missing-accent"]
            fn scan(chars: *mut (), font: *const (), multiline: usize) -> usize;
        }
        let mut chars = text;
        let font: &dyn Fn(char) -> bool = &maps;
        // SAFETY: the scan only forwards the two handles to the matching
        // Rust accessors, one call at a time, and retains neither.
        return unsafe { scan((&raw mut chars).cast(), (&raw const font).cast(), multiline.into()) != 0 };
    }
    let mut latin = false;
    let mut missing = false;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if matches!(ch, '\u{300}'..='\u{36f}') && latin {
            missing |= !maps(ch);
        } else if multiline && latin && ch == '\u{200d}' {
            let Some(mark @ '\u{300}'..='\u{36f}') = chars.find(|&c| c != '\u{200d}') else { return false; };
            if maps(mark) { return false; }
            missing = true;
        } else if ch.is_ascii() || matches!(ch, 'À'..='ÿ') {
            latin = ch.is_ascii_alphabetic() || (multiline && ch == ' ');
        } else { return false; }
    }
    missing
}

#[test]
fn joined_missing_marks_require_a_multiline_base_and_a_missing_first_mark() {
    for (text, single, multi) in [
        ("a\u{305}", true, true), ("a \u{305}", false, true),
        ("-a\u{200d}\u{200d}\u{305}", false, true), ("a-\u{200d}\u{305}", false, false),
        ("a\u{305}b\u{200d}\u{301}\u{305}", false, false), ("a\u{305}b\u{200d}", false, false),
        ("אa\u{200d}\u{305}", false, false), ("a\u{301}\u{305}", true, true),
    ] {
        for (multiline, expected) in [(false, single), (true, multi)] {
            assert_eq!(missing_accent_of(text, multiline, |ch| ch != '\u{305}'), expected, "{text:?} {multiline}");
        }
    }
}

/// Count the pens in a printable ASCII row, or reject it for ordinary layout.
pub fn printable_ink_of(text: &[u8]) -> Option<usize> {
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        // SAFETY: the helper reads only the supplied byte range.
        return usize::try_from(unsafe { printable_ink(text.as_ptr(), text.len()) }).ok();
    }
    text.iter().try_fold(0, |count, byte| match byte {
        b'!'..=b'~' => Some(count + 1),
        b' ' | b'\t' => Some(count),
        _ => None,
    })
}

/// Number of nonblank bytes in a printable ASCII run, including tabs as blanks.
pub fn ink_count_of(text: &[u8]) -> usize {
    printable_ink_of(text).unwrap_or_else(|| text.iter().filter(|&&b| !matches!(b, b' ' | b'\t')).count())
}

/// Length of the punctuation run and whether it joins adjacent digits.
pub fn number_run_of(text: &[u8], at: usize) -> (usize, bool) {
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        // SAFETY: the helper bounds every byte read by the borrowed slice length.
        let run = unsafe { number_run(text.as_ptr(), text.len(), at) };
        return (run.unsigned_abs(), run > 0);
    }
    if at >= text.len() { return (0, false); }
    let left = at > 0 && text[at - 1].is_ascii_digit();
    let mut symbols = 0;
    loop {
        symbols += match &text[at + symbols..] {
            [b'#' | b'$' | b'%', ..] => 1,
            [0xc2, 0xa3, ..] => 2,
            [0xe2, 0x82, 0xaa | 0xac, ..] => 3,
            _ => break,
        };
    }
    let len = if symbols != 0 { symbols } else if text[at..].starts_with("−".as_bytes()) { 3 } else { 1 };
    let right = text.get(at + len).is_some_and(u8::is_ascii_digit);
    (len, if symbols == 0 { left && right } else { left || right })
}

/// Modified combining class used when ordering Hebrew field marks.
pub fn hebrew_class_of(ch: char) -> u8 {
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        return hebrew_class(ch as usize) as u8;
    }
    match ch {
        '\u{5c1}' => 10, '\u{5c2}' => 11, '\u{5bc}' => 12, '\u{5bf}' => 13,
        '\u{5b9}' | '\u{5ba}' => 14,
        '\u{5b1}'..='\u{5b3}' => 15 + (ch as u32 - 0x5b1) as u8,
        '\u{5b5}'..='\u{5b8}' => 18 + (ch as u32 - 0x5b5) as u8,
        '\u{5c7}' => 21, '\u{5b0}' => 22, '\u{5b4}' => 23,
        '\u{5bb}' => 24, '\u{5bd}' => 25,
        '\u{591}' | '\u{596}' | '\u{59b}' | '\u{5a2}'..='\u{5a7}' | '\u{5aa}' | '\u{5c5}' => 220,
        '\u{59a}' | '\u{5ad}' => 222, '\u{5ae}' => 228,
        _ => 230,
    }
}

/// Offset an unanchored accent from its base in signed font units.
pub fn free_mark_of(advance: u16, horizontal: (i16, i16), edge: i32, near: i16, em: u16, above: bool) -> (i32, i32) {
    let (left, right) = horizontal;
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        let mut out = [0; 2];
        // SAFETY: the binding writes only the two lent offsets.
        unsafe { free_mark(advance.into(), left.into(), right.into(), edge.into(), near.into(), em.into(), above.into(), out.as_mut_ptr()) };
        return (out[0] as i32, out[1] as i32);
    }
    let x = (i32::from(advance) - (i32::from(right) - i32::from(left))) / 2 - i32::from(left);
    let gap = i32::from(em) / 16;
    let y = if above {
        let shift = edge + gap - i32::from(near);
        shift - shift.min(0) / 2
    } else { (edge - gap - i32::from(near)).min(0) };
    (x, y)
}

/// Attach two font-unit anchors at the parent's device-pixel origin.
pub fn mark_origin_of(origin: (f32, f32), parent: (f32, f32), mark: (f32, f32), scale: f32) -> (f32, f32) {
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        let mut out = [0; 2];
        let [x, y, px, py, mx, my, unit] = [origin.0, origin.1, parent.0, parent.1, mark.0, mark.1, scale].map(|v| v.to_bits() as usize);
        // SAFETY: the binding writes the origin into the two lent words.
        unsafe { mark_origin(x, y, px, py, mx, my, unit, out.as_mut_ptr()) };
        return (f32::from_bits(out[0] as u32), f32::from_bits(out[1] as u32));
    }
    (origin.0 + (parent.0 - mark.0) * scale, origin.1 + (mark.1 - parent.1) * scale)
}

/// Signed 16.16 font coordinate. Only slant permits zero or negative values.
pub fn font_axis_of(value: f64, slant: bool) -> Option<i32> {
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        return i32::try_from(font_axis(value.to_bits(), slant.into())).ok();
    }
    let n = value * 65536.0;
    let fixed = (n + if n < 0.0 { -0.5 } else { 0.5 }) as i64;
    if slant {
        if !value.is_finite() || fixed <= -(90 << 16) || fixed >= 90 << 16 { return None; }
    } else if fixed <= 0 { return None; }
    i32::try_from(fixed).ok()
}

/// Final pen and whether the suffix fits. The first glyph needs its pen even on overflow.
pub fn line_end_of(x: f32, advance: f32, gap: f32, marker: f32, limit: f32) -> (f32, bool) {
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        let mut out = 0;
        let [x, advance, gap, marker, limit] = [x, advance, gap, marker, limit].map(|v| v.to_bits() as usize);
        // SAFETY: the binding writes one word, even on overflow.
        let fits = unsafe { line_end(x, advance, gap, marker, limit, &mut out) };
        return (f32::from_bits(out as u32), fits != 0);
    }
    let edge = x + advance + gap;
    (edge, edge + marker <= limit)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BreakAfter {
    #[default] Normal, Soft, InsideCluster, KernedMark, KernedZeroWidthSpace, InsideKernedGap,
    StablePair, StableGap, JoinedLigature,
}

impl BreakAfter {
    pub fn kerned_gap(self) -> bool { matches!(self, Self::KernedZeroWidthSpace | Self::InsideKernedGap | Self::StableGap) }
    pub fn inside(self) -> bool { matches!(self, Self::InsideCluster | Self::InsideKernedGap) }
}

/// One character after shaping. The gap search borrows only its pen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shaped {
    pub glyph: u16,
    pub fallback: u16,
    pub advance: f32,
    pub spacing: f32,
    pub x: f32,
    pub line: u32,
    pub space: bool,
    /// A control keeps a source position but never paints the font's .notdef.
    pub control: bool,
    pub after: BreakAfter,
    /// A line always ends after this character.
    pub newline: bool,
}

impl Shaped {
    // A space carrying a mark still has no ink of its own, but the
    // grapheme cannot be left behind as trailing whitespace.
    pub fn separator(&self) -> bool {
        self.space && self.after != BreakAfter::InsideCluster
    }
}

/// Count complete retries before the letter can fit or the clamp is reached.
pub fn gap_rows(pens: &[Shaped], count: usize, remaining: u32, metrics: [f32; 5]) -> usize {
    if count == 0 || remaining == 0 || pens.is_empty() { return 0; }
    #[cfg(all(inauguration_layout, target_pointer_width = "64"))]
    if layout().is_some() {
        let start = pens.as_ptr().cast::<u8>().wrapping_add(core::mem::offset_of!(Shaped, x));
        let words = metrics.map(|v| v.to_bits() as usize);
        // SAFETY: the search reads only the x of each in-bounds record and five metric words.
        return unsafe { repeat_rows(start, size_of::<Shaped>(), pens.len(), count, remaining as usize, words.as_ptr()) };
    }
    let [advance, alone, tracking, next, limit] = metrics;
    let fits = pens.partition_point(|g| {
        let edge = g.x + advance;
        tracking > 0. && edge <= limit && (g.x + alone <= limit || edge + tracking + next <= limit)
    });
    (pens.len() - fits).div_ceil(count).min(remaining as usize)
}

/// Baseline and bottom of a mixed-size row, in device pixels.
pub fn inline_row_of(top: f32, size: f32, height: f32, ascent: f32, minimum: f32) -> (f32, f32) {
    #[cfg(inauguration_layout)]
    if layout().is_some() {
        let mut out = [0; 2];
        let [y, em, h, a, m] = [top, size, height, ascent, minimum].map(|v| v.to_bits() as usize);
        // SAFETY: the binding writes only the two lent words.
        unsafe { inline_row(y, em, h, a, m, out.as_mut_ptr()) };
        return (f32::from_bits(out[0] as u32), f32::from_bits(out[1] as u32));
    }
    let natural = height * size;
    let row = minimum.max(natural);
    (top + ascent * size + (row - natural) * 0.5, top + row)
}

/// Free space on each axis, with 0 for start/stretch, 1 for centre and 2 for end.
#[cfg(inauguration_layout)]
pub fn text_origin_of(horizontal: f32, vertical: f32, align: u8, rtl: bool, multiline: bool) -> Option<(f32, f32)> {
    layout()?;
    let mut out = [0; 2];
    // SAFETY: the binding writes the two offsets into the lent words.
    unsafe { text_origin(horizontal.to_bits() as usize, vertical.to_bits() as usize, align.into(), rtl.into(), multiline.into(), out.as_mut_ptr()) };
    Some((f32::from_bits(out[0] as u32), f32::from_bits(out[1] as u32)))
}

#[cfg(not(inauguration_layout))]
pub fn text_origin_of(_: f32, _: f32, _: u8, _: bool, _: bool) -> Option<(f32, f32)> {
    None
}

/// Right-edge displacement for callers without a left clip.
pub fn caret_shift_of(pen: f32, width: f32, padding: f32, bar: f32) -> Option<f32> {
    field_shift_of(pen, width, f32::INFINITY, padding, bar)
}

/// Signed scroll in device pixels, after consuming the field's padding.
#[cfg(inauguration_layout)]
pub fn field_shift_of(pen: f32, width: f32, left: f32, right: f32, bar: f32) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    Some(f32::from_bits(caret_shift(bits(pen), bits(width), bits(left), bits(right), bits(bar)) as u32))
}

#[cfg(not(inauguration_layout))]
pub fn field_shift_of(_: f32, _: f32, _: f32, _: f32, _: f32) -> Option<f32> {
    None
}

/// Vertical displacement for a multiline field, in device pixels.
#[cfg(inauguration_layout)]
pub fn row_shift_of(caret: f32, anchor: f32, marked: (f32, f32), line: f32, height: f32) -> Option<f32> {
    layout()?;
    let bits = |v: f32| v.to_bits() as usize;
    let shift = row_shift(bits(caret), bits(anchor), bits(marked.0), bits(marked.1), bits(line), bits(height));
    Some(f32::from_bits(shift as u32))
}

#[cfg(not(inauguration_layout))]
pub fn row_shift_of(_: f32, _: f32, _: (f32, f32), _: f32, _: f32) -> Option<f32> {
    None
}

impl Layout {
    /// Gives the bits of a size when its kind is 1, and `None` for any other
    /// kind.
    pub fn fixed_of(&self, kind: usize, bits: usize) -> Option<usize> {
        let mut out = [0usize; 1];
        // SAFETY: the function is lent one word to write.
        let code = unsafe { (self.fixed)(kind, bits, out.as_mut_ptr()) };
        (code == 1).then_some(out[0])
    }

    /// Gives the size of a node along one axis as its bits. `fixed` and
    /// `limit` are the bits of a size when the caller gives one.
    pub fn sized_of(
        &self,
        kind: usize,
        bits: usize,
        fixed: Option<usize>,
        limit: Option<usize>,
        content: usize,
    ) -> usize {
        // SAFETY: the function reads and writes nothing but its arguments and its result.
        unsafe {
            (self.sized)(
                kind,
                bits,
                usize::from(fixed.is_some()),
                fixed.unwrap_or(0),
                usize::from(limit.is_some()),
                limit.unwrap_or(0),
                content,
            )
        }
    }

    /// Gives the first of two sizes in a row and the second in a column, as
    /// its bits. An axis is 0 for a column and 1 for a row.
    pub fn along_of(&self, first: usize, second: usize, axis: usize) -> usize {
        // SAFETY: the function reads and writes nothing but its arguments and its result.
        unsafe { (self.along)(first, second, axis) }
    }

    /// Gives the second of two sizes in a row and the first in a column, as
    /// its bits. An axis is 0 for a column and 1 for a row.
    pub fn across_of(&self, first: usize, second: usize, axis: usize) -> usize {
        // SAFETY: the function reads and writes nothing but its arguments and its result.
        unsafe { (self.across)(first, second, axis) }
    }

    /// Gives the constraint on the width as the kind and the bits it writes.
    /// A constraint is a kind and the bits of a number, and an axis is 0 for a
    /// column and 1 for a row.
    pub fn width_of_words(
        &self,
        axis: usize,
        main_kind: usize,
        main_bits: usize,
        cross_kind: usize,
        cross_bits: usize,
    ) -> Option<(usize, usize)> {
        self.two(
            self.width_of,
            axis,
            main_kind,
            main_bits,
            cross_kind,
            cross_bits,
        )
    }

    /// Gives the constraint on the height as the kind and the bits it writes.
    pub fn height_of_words(
        &self,
        axis: usize,
        main_kind: usize,
        main_bits: usize,
        cross_kind: usize,
        cross_bits: usize,
    ) -> Option<(usize, usize)> {
        self.two(
            self.height_of,
            axis,
            main_kind,
            main_bits,
            cross_kind,
            cross_bits,
        )
    }

    /// Reads two constraints and gives the kind and the bits the function
    /// wrote, or `None` when it wrote nothing.
    fn two(
        &self,
        read: Two,
        axis: usize,
        main_kind: usize,
        main_bits: usize,
        cross_kind: usize,
        cross_bits: usize,
    ) -> Option<(usize, usize)> {
        let mut out = [0usize; 2];
        // SAFETY: the function is lent two words to write.
        let code = unsafe {
            read(
                axis,
                main_kind,
                main_bits,
                cross_kind,
                cross_bits,
                out.as_mut_ptr(),
            )
        };
        (code == 1).then_some((out[0], out[1]))
    }

    /// Gives the bits of the limit of a constraint of a kind, and `None` when
    /// the size is left to the content.
    pub fn limit_of_bits(&self, kind: usize, bits: usize) -> Option<usize> {
        let mut out = [0usize; 1];
        // SAFETY: the function is lent one word to write.
        let code = unsafe { (self.limit_of)(kind, bits, out.as_mut_ptr()) };
        (code == 1).then_some(out[0])
    }

    /// Gives how many gaps lie between `count` children, as the bits of a
    /// number.
    pub fn gaps_of(&self, count: usize) -> usize {
        // SAFETY: the function reads and writes nothing but its arguments and its result.
        unsafe { (self.gaps)(count) }
    }

    /// Gives the clip of a node inside its rectangle, both as four words with
    /// the bits of a corner and a size. A clip that is absent is `None`.
    pub fn clipped_of(&self, clip: Option<[usize; 4]>, rect: [usize; 4]) -> Option<[usize; 4]> {
        let present = clip.is_some();
        let clip = clip.unwrap_or([0; 4]);
        let mut out = [0usize; 4];
        // SAFETY: the function is lent two rectangles of four words and four words to write.
        let code = unsafe {
            (self.clipped)(
                usize::from(present),
                clip.as_ptr(),
                rect.as_ptr(),
                out.as_mut_ptr(),
            )
        };
        (code == 1).then_some(out)
    }
}
