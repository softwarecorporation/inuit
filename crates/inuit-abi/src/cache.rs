//! Retained guest memory. No reference into a frame's scratch survives a call.
use super::*;
use core::mem::{MaybeUninit, size_of};
use core::num::NonZeroU32;
use inuit_core::scratch::ScratchVec;
use inuit_core::tree::{Family, FontAxes, Inline, Kind, Node, Screen};
use inuit_layout::{LayoutNode, Memo, layout_cached};
use inuit_scene::{build_cached, op};
use inuit_text::{GlyphMask, MaskSource, Placed, TextLayout, TextMeasurer, raster};

/// The caller supplies `data`, `len` and `font_revision`. The rest are outputs per call.
/// `needed` names cache bytes on NO_ROOM; when zero, grow request scratch instead.
#[repr(C)]
#[derive(Default)]
pub struct RenderCache {
    pub data: *mut u8,
    pub len: u32,
    /// Zero compares all font bytes. For immutable fonts give each distinct
    /// font a unique nonzero revision to avoid scanning it on every call.
    pub font_revision: u64,
    /// Area of the bounding box cleared and replayed, in device pixels.
    pub repainted: u64,
    pub reused: u32,
    pub needed: u32,
    pub rasterized: u32,
    pub measured: u32,
}

/// Draw with subtrees retained across frames. Start with zeroed cache bytes. To
/// discard the cache, replace the renderer or change capacity, zero it again.
/// The private snapshot layout is specific to this build. Allow room for
/// the inputs, text and masks in the working set, plus the font file when
/// `font_revision` is zero. Entries accumulate until reset or a font change.
/// This function owns the visible pixels: it draws over zero, preserves row
/// padding and leaves a matching frame in place. Preserve the pixels between
/// calls or reset the cache. Scratch may be replaced or overwritten freely.
///
/// # Safety
/// The same rules as `inuit_render` apply. `cache` and its `len` bytes must
/// be writable, initialized and disjoint from all other buffers. Preserve
/// those bytes unmodified at the same address between calls or zero them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_render_cached(
    request: *const RenderRequest,
    report: *mut RenderReport,
    cache: *mut RenderCache,
) -> u32 {
    // SAFETY: the three structures are live and disjoint by contract.
    let (Some(req), Some(report), Some(cache)) =
        (unsafe { request.as_ref() }, unsafe { report.as_mut() }, unsafe { cache.as_mut() })
    else {
        return INVALID;
    };
    *report = RenderReport { code: OK, node: 0, needed: 0, records: 0, warnings: 0 };
    cache.needed = 0;
    cache.rasterized = 0;
    cache.measured = 0;
    cache.reused = 0;
    cache.repainted = 0;
    report.code = match render(req, report, cache) {
        Ok(()) => OK,
        Err(code) => code,
    };
    report.code
}

#[derive(Default)]
struct Header {
    font_len: u32,
    index: u32,
    revision: u64,
    pixels: usize,
    stride: u32,
    size: [u32; 3],
    lengths: [u32; 3],
    nodes: u32,
    shared: u8,
    direct: u8,
    grouped: u8,
    records: u32,
    warnings: u32,
    entries: u32,
    used: u32,
}

fn render(req: &RenderRequest, report: &mut RenderReport, cache: &mut RenderCache) -> Result<(), u32> {
    if cache.data.is_null() || req.pixels.is_null() || req.scratch.is_null() {
        return Err(INVALID);
    }
    let font = bytes(req.font, req.font_len)?;
    let ir = bytes(req.view_ir, req.view_ir_len)?;
    let context = if req.context.is_null() { &[][..] } else { bytes(req.context, req.context_len)? };
    let size = [req.width.to_bits(), req.height.to_bits(), req.scale.to_bits()];
    let lengths = [req.view_ir_len, context.len() as u32, req.context.is_null() as u32];
    let width = (req.width * req.scale) as u32;
    let height = (req.height * req.scale) as u32;
    let stride = req.stride as usize;
    if width > req.stride / 4 || stride.checked_mul(height as usize).is_none_or(|n| n > isize::MAX as usize) {
        return Err(INVALID);
    }
    // SAFETY: the caller lends zeroed or intact cache memory. Only the
    // numeric header is read before checking which tables are initialized.
    let memory = unsafe { core::slice::from_raw_parts_mut(cache.data, cache.len as usize) };
    let mut arena = Scratch::new(memory);
    let mut short = |full: Full| {
        cache.needed = full.needed.min(u32::MAX as usize) as u32;
        no_room(full, report)
    };
    // SAFETY: the caller lends zeroed or intact cache memory, so these bytes
    // are either all zero, which is the default header, or the header the
    // last call wrote.
    let [header] = unsafe { arena.retain::<Header>(1) }.map_err(&mut short)? else { return Err(INVALID) };
    let saved = arena.alloc(if cache.font_revision == 0 { font.len() } else { 0 }, 1).map_err(&mut short)?;
    if header.font_len != req.font_len
        || header.index != req.font_index
        || header.revision != cache.font_revision
        || (cache.font_revision == 0 && saved != font)
    {
        if cache.font_revision == 0 {
            saved.copy_from_slice(font);
        }
        *header = Header {
            font_len: req.font_len,
            index: req.font_index,
            revision: cache.font_revision,
            ..Header::default()
        };
    }
    // Budget in aligned words before rounding down to whole records and
    // slots. Otherwise adding one slot can shrink a snapshot that just fit.
    arena.alloc(0, 8).map_err(&mut short)?;
    let words = arena.remaining() / 8;
    let records = words / 8;
    let index = ((words - records) as u64 * size_of::<Slot>() as u64 / 256) as usize;
    let mut draws = Scratch::new(arena.alloc(records * 8, 8).map_err(&mut short)?);
    let mut masks = Scratch::new(arena.alloc(index * 8, 8).map_err(&mut short)?);
    // SAFETY: the cache memory is zeroed or holds what the last call left,
    // and any bytes are a record or a slot: both hold numbers only.
    let previous = unsafe { draws.retain::<DrawRecord>(draws.remaining() / size_of::<DrawRecord>()) }.map_err(&mut short)?;
    let slots = unsafe { masks.retain::<Slot>(masks.remaining() / size_of::<Slot>()) }.map_err(&mut short)?;
    let pool_bytes = (words - records - index) * 8;
    let snapshot = arena.alloc(pool_bytes / 3, 8).map_err(&mut short)?;
    let input_len = ir.len() + context.len();
    let available = pool_bytes - snapshot.len();
    let required = input_len.saturating_add(header.used as usize);
    if required > available {
        return Err(short(grow(cache.len, required - available)));
    }
    let tail = arena.alloc(available, 1).map_err(&mut short)?;
    let (pool, old_ir) = tail.split_at_mut(available - ir.len());
    let valid = header.pixels != 0 && header.size == size;
    let same_view = valid && header.lengths[0] == lengths[0] && old_ir == ir;
    let old_context = if same_view { &pool[pool.len() - header.lengths[1] as usize..] } else { &[] };
    let same_target = header.pixels == req.pixels as usize && header.stride == req.stride && header.size == size;
    if same_target && header.lengths == lengths && same_view && old_context == context {
        report.records = header.records;
        report.warnings = header.warnings;
        cache.reused = 1;
        return Ok(());
    }
    // Commit a snapshot only after painting. A failed call may already
    // have changed a memo, so its successor must start with fresh entries.
    header.pixels = 0;
    let scratch = &mut working_memory(req)?;
    let rebound = if same_view && header.direct != 0 {
        let last = Snapshot::open(snapshot, header.nodes as usize).map_err(|_| INVALID)?;
        // SAFETY: same_view requires a complete snapshot of this node count.
        let nodes = unsafe { last.nodes.assume_init_ref() };
        rebind(nodes, last.payload, old_context, context, req.scale, scratch)
            .map_err(|e| no_room(e, report))?
    } else { None };
    let text_only = rebound.is_some();
    let view = inuit_core::lower::Viewport { width: req.width, scale: req.scale };
    let (screen, direct) = match rebound {
        Some(screen) => (screen, true),
        None => inuit_core::lower::read_for_cache(ir, (!req.context.is_null()).then_some(context), view, scratch)
            .map_err(|error| refused(error, report))?,
    };
    let (data, saved_context) = pool.split_at_mut(pool.len() - context.len());
    let face = Face::new(font, req.font_index, 400).map_err(|_| BAD_FONT)?;
    // A grouped list can outgrow the record bank. Its pixels still qualify
    // for the exact hit above, but the next edit needs a full repaint.
    let retained = header.records as usize <= previous.len();
    let same_target = same_target && retained;
    let old_count = if retained { header.records as usize } else { 0 };
    let count = screen.nodes.len();
    let reuse = valid && header.nodes as usize == count;
    let capacity = snapshot.len();
    let Snapshot { memo, nodes, payload } = Snapshot::open(snapshot, count)
        .map_err(|e| snapshot_full(cache, report, e, capacity))?;
    if !reuse {
        for entry in memo.iter_mut() { entry.write(Memo::default()); }
    }
    // SAFETY: initialized above or by the last successful frame of this size.
    let memo = unsafe { memo.assume_init_mut() };
    // SAFETY: a nonzero target commits all nodes and their payload together.
    let last = if reuse { unsafe { nodes.assume_init_ref() } } else { &[] };
    let variable = face.is_variable();
    let prior = restore(&screen, text_only, variable, last, payload, memo, scratch).map_err(|e| no_room(e, report))?;
    let shared = if text_only {
        header.shared != 0
    } else {
        shared_bucket(&screen, scratch).map_err(|e| no_room(e, report))?
    };
    let reuse_runs = reuse && !shared && header.shared == 0 && header.grouped == 0;
    header.shared = shared as u8;
    let mut store = Store { header, slots, data, stats: cache };
    if shared {
        for slot in store.slots.iter_mut().take(store.header.entries as usize) {
            slot.seen = 0;
        }
    }
    let paths = ScratchVec::with_capacity(scratch, 0).map_err(|e| no_room(e, report))?;
    let mut text = Text { face: &face, store: &mut store, paths };
    let view = Screen { images: &[], ..screen };
    let mut measure = WithPictures(&mut text, Held(screen.images, 0));
    let laid = layout_cached(&view, req.width * req.scale, req.height * req.scale, &mut measure, scratch, memo, prior)
        .map_err(|e| no_room(e, report))?;
    // Keep frame scratch available for the mixed row cells and glyphs.
    // Lend only the unused cache tail, without touching the old frame.
    let capacity = inuit_scene::record_capacity(&screen, &laid).map_err(|e| no_room(e, report))?;
    let limit = previous.len();
    // Overlays and collapsed groups can produce no markers but still have
    // no per-node record ranges. Both frames need independent runs.
    let grouped = !laid.paint_indices.is_empty();
    let start_count = if grouped { 0 } else { count };
    let reuse_runs = reuse_runs && !grouped;
    // Staging can fit while the next glyph outline cannot. More scratch
    // must not move the records back into the glyphs' working space.
    let mixed = screen.nodes.iter().any(|n| n.multiline && n.text.as_bytes().contains(&0xd7));
    let lend = mixed && capacity <= limit - old_count;
    let (prefix, spare) = previous.split_at_mut(if lend { limit - capacity } else { limit });
    let old = &prefix[..old_count];
    let transient = grouped && screen.nodes.iter().any(|n| {
        n.multiline && n.caret.is_some_and(|c| !c.selection.is_empty() || c.marked.is_some())
    });
    let blank = DrawRecord::fill([0.; 4], [0.; 4], 0);
    // Layout has copied the old glyphs. Without spans the new snapshot
    // needs only text and aligned glyphs. Stage a complete retained list
    // beyond them without taking space from glyphs or masks.
    let mut trial = Scratch::new(payload);
    let stage = mixed && !lend && !grouped && capacity <= limit
        && screen.nodes.iter().zip(laid.nodes).all(|(node, layout)| {
            node.inline.is_empty() && trial.reserve::<u8>(node.text.len()).is_ok()
                && trial.reserve::<Placed>(layout.text.map_or(0, |t| t.glyphs.len())).is_ok()
        });
    let (payload, staged) = if stage {
        let used = trial.used();
        let (head, tail) = payload.split_at_mut(used);
        (head, Scratch::new(tail).filled(capacity, blank).ok())
    } else { (payload, None) };
    let out = if lend { spare } else if let Some(out) = staged { out } else {
        scratch.filled(capacity, blank).or_else(|full| {
            if !transient { return Err(full); }
            // Keep every transformed edge. Split the unused end off the mask
            // pool so new glyphs cannot overwrite the list during build.
            let store = &mut text.store;
            let padding = store.data.as_ptr_range().end.addr() % align_of::<DrawRecord>();
            let end = store.data.len().saturating_sub(padding);
            let start = end.checked_sub(capacity.saturating_mul(size_of::<DrawRecord>())).ok_or(full)?;
            if start < store.header.used as usize { return Err(full); }
            let (data, tail) = core::mem::take(&mut store.data).split_at_mut(start);
            store.data = data;
            Scratch::new(tail).filled(capacity, blank).map_err(|_| full)
        }).map_err(|e| no_room(e, report))?
    };
    let starts = scratch.filled(start_count, 0usize).map_err(|e| no_room(e, report))?;
    let runs = if reuse_runs {
        let runs = copies(scratch, count, None).map_err(|e| no_room(e, report))?;
        let mut start = 0;
        for (i, was) in last.iter().enumerate() {
            // The same string can have different run boundaries after a rebind.
            if memo[i].reused() && was.spans == 0 && screen.nodes[i].inline.is_empty() {
                runs[i] = Some(&old[start..was.end as usize]);
            }
            start = was.end as usize;
        }
        runs
    } else { &mut [][..] };
    let n = build_cached(&screen, &laid, &mut text, &mut Held(screen.images, 0), scratch, out, runs, starts)
        .map_err(|e| no_room(e, report))?;
    let (records, _) = out.split_at(n);
    let paths = text.paths.into_slice();
    let pictures = pages(screen.images, scratch, report)?;
    if n > limit && !transient {
        let full = Full { needed: cache.len as usize + (n - limit) * 512 };
        cache.needed = full.needed.min(u32::MAX as usize) as u32;
        return Err(no_room(full, report));
    }
    // A growing list can leave too little prefix for tail alignment. Once
    // glyphs are built, borrow only space the painter does not need.
    let mut trial = scratch.temporary();
    let prefix = if lend && same_target && n > prefix.len()
        && trial.reserve::<DrawRecord>(n).is_ok() && trial.remaining() >= scratch_bytes(records)
    {
        let padded = scratch.filled(n, blank).map_err(|e| no_room(e, report))?;
        padded.split_at_mut(old_count).0.copy_from_slice(old);
        padded
    } else { prefix };
    let work = super::paint_storage(scratch, records).map_err(|e| no_room(e, report))?;
    let capacity = payload.len();
    let mut overflow = |full: Full| snapshot_full(store.stats, report, full, capacity);
    let mut bytes = Scratch::new(payload);
    let mut direct = direct;
    for (i, (node, layout)) in screen.nodes.iter().zip(laid.nodes).enumerate() {
        let glyphs = layout.text.map_or(&[][..], |t| t.glyphs);
        bytes.put_str(node.text).map_err(&mut overflow)?;
        bytes.put_slice(glyphs).map_err(&mut overflow)?;
        // The saved node holds inherited values. Store each variable-face
        // table only when a span overrides that part of the instance.
        let has_weights = variable && node.inline.iter().any(|s| s.font_weight != node.style.font_weight);
        let has_axes = variable && node.inline.iter().any(|s| s.axes != node.style.axes);
        if !node.inline.is_empty() {
            let runs = bytes.filled(node.inline.len(), RunMetrics::default()).map_err(&mut overflow)?;
            for (run, span) in runs.iter_mut().zip(node.inline) { *run = run_metrics(span); }
            if has_weights {
                let saved = bytes.filled(node.inline.len(), 0u16).map_err(&mut overflow)?;
                for (weight, span) in saved.iter_mut().zip(node.inline) { *weight = span.font_weight; }
            }
            if has_axes {
                let saved = bytes.filled(node.inline.len(), [0; 4]).map_err(&mut overflow)?;
                for (axes, span) in saved.iter_mut().zip(node.inline) { *axes = axis_coordinates(span.axes); }
            }
        }
        // A bound string starts after its opening quote, never at byte zero.
        let binding = if !node.text.is_empty() && context.as_ptr_range().contains(&node.text.as_ptr()) {
            NonZeroU32::new((node.text.as_ptr() as usize - context.as_ptr() as usize) as u32)
        } else { None };
        let end = starts.get(i + 1).copied().unwrap_or(n) as u32;
        let layout_classes = inuit_layout::uses_layout_classes(node, screen.scale);
        direct &= !layout_classes && node.inline.is_empty();
        if reuse && memo[i].reused() {
            // SAFETY: layout restored this node from the committed snapshot.
            // The positions and the inline paint may have changed.
            let was = unsafe { nodes[i].assume_init_mut() };
            was.binding = binding;
            was.end = end;
        } else {
            nodes[i].write(Saved {
                spans: node.inline.len() as u32,
                has_weights,
                has_axes,
                layout_classes,
                input: inputs(*node), len: node.text.len() as u32, glyphs: glyphs.len() as u32, binding, end,
                layout: LayoutNode { plain_cells: &[], text: layout.text.map(|t| TextLayout {
                    #[cfg(not(target_os = "none"))]
                    cells: &[],
                    glyphs: &[], ..t
                }), ..*layout },
            });
        }
    }
    report.warnings = (screen.warnings.len() + laid.warnings.len()) as u32;
    // A literal in the template must not be mistaken for a binding just
    // because the guest lent overlapping documents.
    let direct = direct && screen.warnings.is_empty()
        && (ir.as_ptr_range().end <= context.as_ptr() || context.as_ptr_range().end <= ir.as_ptr());
    // SAFETY: stride and length were checked above, and the caller owns these rows.
    let pixels = unsafe { core::slice::from_raw_parts_mut(req.pixels, stride * height as usize) };
    // Path indices restart each frame. Make the old blits compare unequal
    // even when different coverage occupies exactly the same box.
    if same_target && !paths.is_empty() {
        for record in &mut prefix[..old_count] {
            if record.operation() == op::BLIT && record.extra >= PATH_PAGE {
                record.extra = u32::MAX;
            }
        }
    }
    let before = same_target.then(|| {
        // Tail alignment only narrows damage. Compare unequal lengths directly
        // if padding the previous run would overwrite the new records.
        if n <= prefix.len() { align_tail(prefix, old_count, records) } else { prefix.split_at(old_count).0 }
    });
    let area = inuit_soft::repaint_with_scratch(before, records, &Pages { store: &store, pictures, paths },
        &mut Target { pixels, stride, width, height }, work).map_err(|e| no_room(e, report))?;
    if lend {
        let start = limit - out.len();
        previous.copy_within(start..start + n, 0);
    } else if n <= limit {
        prefix[..n].copy_from_slice(records);
    }
    cache.repainted = area;
    report.records = n as u32;
    header.nodes = count as u32;
    header.direct = direct as u8;
    header.grouped = grouped as u8;
    if !same_view { old_ir.copy_from_slice(ir); }
    saved_context.copy_from_slice(context);
    header.pixels = req.pixels as usize;
    header.stride = req.stride;
    header.size = size;
    header.lengths = lengths;
    header.records = report.records;
    header.warnings = report.warnings;
    Ok(())
}

type RunMetrics = (u32, f32, f32);

fn run_metrics(span: &Inline<'_>) -> RunMetrics {
    (span.end as u32, span.letter_spacing, span.font_size)
}

fn axis_coordinates(axes: FontAxes) -> [i32; 4] {
    [axes.width, axes.slant, axes.optical_size, axes.italic].map(|v| v.unwrap_or(i32::MIN))
}

// A changed child invalidates each ancestor's measurements. Siblings can
// still take their old placement if the parent offers the same room there.
fn restore<'a, 'b: 'a>(
    screen: &Screen<'_>,
    text_only: bool,
    variable: bool,
    last: &[Saved],
    payload: &'a mut [u8],
    memo: &mut [Memo],
    scratch: &mut Scratch<'b>,
) -> Result<&'a [LayoutNode<'a>], Full> {
    let prior = temporary::<LayoutNode>(scratch, last.len())?;
    let mut bytes = Scratch::new(payload);
    for (i, was) in last.iter().enumerate() {
        let node = screen.nodes[i];
        let text = bytes.alloc(was.len as usize, 1)?;
        // SAFETY: the payload holds the glyphs that the last successful frame
        // wrote for this node.
        let glyphs = unsafe { bytes.retain::<Placed>(was.glyphs as usize)? };
        prior[i].write(LayoutNode { text: was.layout.text.map(|t| TextLayout { glyphs, ..t }), ..was.layout });
        // Moving a boundary can split a kerned pair or a ligature, even
        // when the concatenated text is identical. Focus alone cannot.
        // Empty bindings can swap which style owns the same byte range.
        let runs = if was.spans == 0 { &[][..] } else {
            // SAFETY: each committed glyph slice is followed by its run metrics.
            unsafe { bytes.retain::<RunMetrics>(was.spans as usize)? }
        };
        let weights = if was.has_weights {
            // SAFETY: the snapshot stores one weight per span after the metrics.
            unsafe { bytes.retain::<u16>(was.spans as usize)? }
        } else { &[][..] };
        let axes = if was.has_axes {
            // SAFETY: one coordinate array per saved span follows the optional weights.
            unsafe { bytes.retain::<[i32; 4]>(was.spans as usize)? }
        } else { &[][..] };
        let reshape = runs.iter().copied().ne(node.inline.iter().map(run_metrics))
            || variable && node.inline.iter().enumerate().any(|(i, span)| {
                span.font_weight != weights.get(i).copied().unwrap_or(was.input.style.font_weight)
                    || axis_coordinates(span.axes) != axes.get(i).copied().unwrap_or_else(|| axis_coordinates(was.input.style.axes))
            });
        if !reshape && node.kind != Kind::Image && node.text.as_bytes() == text
            && (text_only || (!was.layout_classes && !inuit_layout::uses_layout_classes(&node, screen.scale)
                && inputs(node) == (Node { caret: node.caret, ..was.input })))
        {
            // The snapshot drops cells. Even an unchanged selection can need
            // several highlight records when it crosses directional runs.
            let highlights = node.caret.is_some_and(|c| !c.selection.is_empty() || c.marked.is_some()) && !node.text.is_ascii();
            if !node.multiline && !highlights && node.caret == was.input.caret && !node.inline.iter().any(|run| run.focused) {
                // Even without focus, the clamp marker needs a cell outside the links.
                if node.inline.is_empty() || !(node.style.line_clamp != 0
                    || inuit_text::has_latin_pair(node.text)
                    || (!node.text.is_ascii() && (node.text.chars().any(|c| matches!(c, 'א'..='ת'))
                        || inuit_text::accent_cells(node.text, glyphs.len())))) { continue; }
            }
            memo[i].invalidate_caret();
        } else {
            memo[i] = Memo::default();
        }
        let mut at = i;
        while at != 0 {
            at = screen.nodes[at].parent as usize;
            memo[at] = Memo::default();
        }
    }
    // SAFETY: one entry written per saved node, or none on the first frame.
    Ok(unsafe { prior.assume_init_ref() })
}

// The painter compares by index. An extra glyph must not dirty every
// later row. Pair the common suffix, leaving a clipped gap for insertions
// or the removed records at the end. Only the new list is ever drawn.
// These views borrow the working memory only until layout or build returns.
// A view that comes straight from the scratch of the caller lives as long as
// its borrow, and a reference inside it would stay borrowed until the end.
fn temporary<'a, 'b: 'a, T>(scratch: &mut Scratch<'b>, len: usize) -> Result<&'a mut [MaybeUninit<T>], Full> {
    let bytes = scratch.alloc(len * core::mem::size_of::<T>(), core::mem::align_of::<T>())?;
    Ok(Scratch::new(bytes).reserve(len)?)
}

fn copies<'a, 'b: 'a, T: Copy>(scratch: &mut Scratch<'b>, len: usize, value: T) -> Result<&'a mut [T], Full> {
    let bytes = scratch.alloc(len * core::mem::size_of::<T>(), core::mem::align_of::<T>())?;
    Ok(Scratch::new(bytes).filled(len, value)?)
}

fn align_tail<'a>(old: &'a mut [DrawRecord], count: usize, new: &[DrawRecord]) -> &'a [DrawRecord] {
    let n = new.len();
    if count != n {
        let tail = old[..count].iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
        if count < n {
            old.copy_within(count - tail..count, n - tail);
            old[count - tail..n - tail].fill(DrawRecord::fill([0.; 4], [0.; 4], 0));
        } else {
            // Moving removed draws past their transform's END would make
            // the painter interpret local damage as screen coordinates.
            if new.split_at(n - tail).1.iter().any(|r| r.operation() == op::END) {
                let mut depth = 0usize;
                for r in old.iter().take(n - tail) {
                    match r.operation() {
                        op::BEGIN if depth != 0 || r.color == 2 => depth += 1,
                        op::END if depth != 0 => depth -= 1,
                        _ => {}
                    }
                }
                if depth != 0 { return old.split_at(count).0; }
            }
            old[n - tail..count].rotate_left(count - n);
        }
    }
    &old[..count.max(n)]
}

fn snapshot_full(cache: &mut RenderCache, report: &mut RenderReport, full: Full, capacity: usize) -> u32 {
    let full = grow(cache.len, full.needed.saturating_sub(capacity).saturating_mul(3));
    cache.needed = full.needed.min(u32::MAX as usize) as u32;
    no_room(full, report)
}

struct Snapshot<'a> {
    memo: &'a mut [MaybeUninit<Memo>],
    nodes: &'a mut [MaybeUninit<Saved>],
    payload: &'a mut [u8],
}

impl<'a> Snapshot<'a> {
    fn open(memory: &'a mut [u8], count: usize) -> Result<Self, Full> {
        let mut arena = Scratch::new(memory);
        Ok(Self {
            memo: arena.reserve(count)?,
            nodes: arena.reserve(count)?,
            payload: arena.alloc(arena.remaining(), 1)?,
        })
    }
}

struct Saved {
    input: Node<'static>,
    spans: u32,
    has_weights: bool,
    has_axes: bool,
    layout_classes: bool,
    layout: LayoutNode<'static>,
    // These offsets and counts are bounded by the u32-sized ABI buffers.
    binding: Option<NonZeroU32>,
    len: u32,
    glyphs: u32,
    end: u32,
}

// A single unescaped string can change length. Check both enclosing quotes
// and every byte outside them before taking the old tree. All occurrences
// of the binding move together, including any after the changed string.
fn rebind<'a>(
    saved: &[Saved], payload: &mut [u8], old: &[u8], context: &'a [u8], scale: f32, scratch: &mut Scratch<'a>,
) -> Result<Option<Screen<'a>>, Full> {
    let native = inuit_inaug::binding();
    let diff = if let Some(binding) = native {
        binding.prefix(old, context)
    } else {
        old.iter().zip(context).take_while(|(a, b)| a == b).count()
    };
    if diff == old.len().min(context.len()) { return Ok(None); }
    let Some((start, len)) = saved.iter().find_map(|s| {
        let at = s.binding?.get() as usize;
        (at <= diff && diff <= at + s.len as usize).then_some((at, s.len as usize))
    }) else { return Ok(None) };
    let suffix = &old[start + len..];
    let body = if let Some(binding) = native {
        binding.replacement(suffix, &context[start..])
    } else {
        context[start..].strip_suffix(suffix).filter(|s| {
            !s.is_empty() && !s.iter().any(|&b| b < 32 || b == b'"' || b == b'\\') && core::str::from_utf8(s).is_ok()
        })
    };
    let Some(body) = body else { return Ok(None) };
    let mut bytes = Scratch::new(payload);
    let nodes = scratch.reserve::<Node>(saved.len())?;
    for (node, was) in nodes.iter_mut().zip(saved) {
        let text = bytes.alloc(was.len as usize, 1)?;
        bytes.alloc(was.glyphs as usize * core::mem::size_of::<Placed>(), core::mem::align_of::<Placed>())?;
        let value = match was.binding.map(|at| at.get() as usize) {
            Some(at) if at == start => body,
            Some(at) => {
                let at = if at > start { at - len + body.len() } else { at };
                &context[at..at + was.len as usize]
            }
            None => scratch.put_slice(text)?,
        };
        node.write(Node { text: core::str::from_utf8(value).unwrap_or(""), ..was.input });
    }
    // SAFETY: the two slices above have the same length; every node was written.
    let nodes = unsafe { nodes.assume_init_ref() };
    Ok(Some(Screen { nodes, images: &[], paths: &[], warnings: &[], scale }))
}

// No reference to either document or to scratch belongs in the snapshot.
fn inputs(node: Node<'_>) -> Node<'static> {
    Node {
        inline: &[],
        semantics: None, classes: &[], text: "", name: "", src: "", bind: "", event: "", key: "", path: "", ..node
    }
}

fn shared_bucket(screen: &Screen<'_>, scratch: &mut Scratch<'_>) -> Result<bool, Full> {
    let sizes = screen.nodes.iter().filter(|n| !n.text.is_empty()).flat_map(|n| {
        let base = n.style.font_size;
        core::iter::once(base).chain(n.inline.iter().map(|s| s.font_size).filter(move |&px| px != base))
    });
    // Distinct sizes exactly on the sixteenth-pixel grid cannot collide.
    if sizes.clone().all(|px| f32::from(bucket(px)) == px * 16.0) {
        return Ok(false);
    }
    let sorted = scratch.filled(sizes.clone().count(), 0.0f32)?;
    for (slot, size) in sorted.iter_mut().zip(sizes) { *slot = size; }
    sorted.sort_unstable_by(f32::total_cmp);
    Ok(sorted.windows(2).any(|pair| pair[0] != pair[1] && bucket(pair[0]) == bucket(pair[1])))
}

fn bucket(size: f32) -> u16 { (size * 16.0 + 0.5) as u16 }

#[derive(Default, Copy, Clone)]
struct Slot {
    px: f32,
    // Zero for text, glyph number plus one for masks.
    glyph: u32,
    seen: u32,
    limit: f32,
    weight: u32,
    axes: [i32; 4],
    start: u32,
    end: u32,
    text_len: u32,
    width: u32,
    height: u32,
    lines: u32,
    left: i32,
    top: i32,
}

struct Store<'a> {
    header: &'a mut Header,
    slots: &'a mut [Slot],
    data: &'a mut [u8],
    stats: &'a mut RenderCache,
}

// The records, index and snapshot grow with the buffer. Leave room for
// their alignment and at least one additional slot.
fn grow(len: u32, missing: usize) -> Full {
    Full { needed: (len as usize).saturating_add(512.max(missing.saturating_mul(3))) }
}

impl Store<'_> {
    fn entries(&self) -> &[Slot] {
        &self.slots[..self.header.entries as usize]
    }

    fn insert(&mut self, mut slot: Slot, len: usize) -> Result<(u32, &mut [u8]), Full> {
        let index = self.header.entries;
        let start = self.header.used as usize;
        let end = start.saturating_add(len);
        let Some(entry) = self.slots.get_mut(index as usize).filter(|_| end <= self.data.len()) else {
            let full = grow(self.stats.len, end.saturating_sub(self.data.len()));
            self.stats.needed = full.needed.min(u32::MAX as usize) as u32;
            return Err(full);
        };
        slot.start = self.header.used;
        slot.end = end as u32;
        *entry = slot;
        self.header.entries += 1;
        self.header.used = slot.end;
        Ok((index, &mut self.data[start..end]))
    }
}

// Neither slots nor page descriptors can number 2^31 in a u32-sized arena.
const PATH_PAGE: u32 = 1 << 31;

// Resolve just the pages still in use, not every mask ever drawn.
struct Pages<'a> {
    store: &'a Store<'a>,
    pictures: &'a [RgbaPage<'a>],
    paths: &'a [MaskPage<'a>],
}

impl PageSource for Pages<'_> {
    fn mask(&self, page: u32) -> Option<MaskPage<'_>> {
        if page >= PATH_PAGE {
            return self.paths.get((page - PATH_PAGE) as usize).copied();
        }
        let slot = self.store.entries().get(page as usize)?;
        Some(MaskPage {
            width: slot.width,
            height: slot.height,
            pixels: &self.store.data[slot.start as usize..slot.end as usize],
        })
    }

    fn picture(&self, page: u32) -> Option<RgbaPage<'_>> {
        self.pictures.get(page as usize).copied()
    }
}

struct Text<'a, 'b, 'frame> {
    face: &'a Face<'a>,
    store: &'a mut Store<'b>,
    paths: ScratchVec<'frame, MaskPage<'frame>>,
}

// Match the uncached guest even when a host enables inuit-text's shaping feature.
impl TextMeasurer for Text<'_, '_, '_> {
    fn plain_face(&self) -> Option<&Face<'_>> { Some(self.face) }

    fn measure_inline<'a>(&mut self, node: &Node<'_>, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        self.store.stats.measured += 1;
        SingleFace(self.face).measure_inline(node, room, scratch)
    }

    fn measure_styled<'a>(&mut self, text: &str, style: &inuit_core::tree::Style, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
        // The guest's persistent measurement key has no line height or clamp.
        self.store.stats.measured += 1;
        SingleFace(self.face).measure_styled(text, style, room, scratch)
    }

    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        weight: u16,
        // The guest draws with one face, so the family of a text does not
        // change what it is measured with, and it is not part of a key.
        family: Family,
        limit: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        let store = &mut self.store;
        for s in store.entries() {
            if s.glyph != 0 || s.px != px || s.limit != limit || s.weight != u32::from(weight) || s.text_len as usize != text.len()
            {
                continue;
            }
            let (key, rest) = store.data[s.start as usize..s.end as usize].split_at(text.len());
            if key != text.as_bytes() {
                continue;
            }
            // The last four bytes hold the widest run that is kept whole.
            let (bytes, run) = rest.split_at(rest.len().saturating_sub(4));
            let mut bits = [0u8; 4];
            bits.copy_from_slice(run);
            let glyphs = scratch.filled(bytes.len() / 12, Placed { glyph: 0, fallback: 0, x: 0.0, baseline: 0.0 })?;
            for (out, chunk) in glyphs.iter_mut().zip(bytes.as_chunks::<12>().0) {
                let [g, x, y] = chunk.as_chunks::<4>().0 else { continue };
                *out = Placed {
                    glyph: u32::from_ne_bytes(*g) as u16,
                    fallback: 0,
                    x: f32::from_ne_bytes(*x),
                    baseline: f32::from_ne_bytes(*y),
                };
            }
            return Ok(TextLayout {
                #[cfg(not(target_os = "none"))]
                cells: &[],
                width: f32::from_bits(s.width),
                height: f32::from_bits(s.height),
                min_width: f32::from_bits(u32::from_ne_bytes(bits)),
                lines: s.lines,
                glyphs,
            });
        }
        store.stats.measured += 1;
        let laid = SingleFace(self.face).measure(text, px, weight, family, limit, scratch)?;
        let slot = Slot {
            px,
            limit,
            weight: u32::from(weight),
            text_len: text.len() as u32,
            width: laid.width.to_bits(),
            height: laid.height.to_bits(),
            lines: laid.lines,
            ..Slot::default()
        };
        let (_, bytes) = store.insert(slot, text.len() + laid.glyphs.len() * 12 + 4)?;
        let (key, glyphs) = bytes.split_at_mut(text.len());
        key.copy_from_slice(text.as_bytes());
        for (out, g) in glyphs.as_chunks_mut::<12>().0.iter_mut().zip(laid.glyphs) {
            out.as_chunks_mut::<4>().0.copy_from_slice(&[
                u32::from(g.glyph).to_ne_bytes(),
                g.x.to_ne_bytes(),
                g.baseline.to_ne_bytes(),
            ]);
        }
        bytes[text.len() + laid.glyphs.len() * 12..].copy_from_slice(&laid.min_width.to_ne_bytes());
        Ok(laid)
    }
}

impl<'a> MaskSource<'a> for Text<'_, '_, 'a> {
    fn install_path(&mut self, page: MaskPage<'a>, scratch: &mut Scratch<'a>) -> Result<u32, Full> {
        let index = self.paths.len() as u32;
        self.paths.push(scratch, page)?;
        Ok(PATH_PAGE + index)
    }

    fn mask(&mut self, glyph: u16, px: f32, weight: u16, _: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.glyph_mask(glyph, px, weight, Default::default(), scratch)
    }

    fn variable_mask(&mut self, placed: &Placed, px: f32, weight: u16, _: Family, axes: FontAxes, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.glyph_mask(placed.glyph, px, weight, axes, scratch)
    }
}

impl Text<'_, '_, '_> {
    fn glyph_mask(&mut self, glyph: u16, px: f32, weight: u16, axes: FontAxes, scratch: &mut Scratch<'_>) -> Result<GlyphMask, Full> {
        // Match ScratchMasks: a static face has only one instance.
        let (weight, axes) = if self.face.is_variable() { (weight, axes) } else { (0, Default::default()) };
        let coordinates = axis_coordinates(axes);
        let store = &mut self.store;
        let id = u32::from(glyph) + 1;
        // ScratchMasks shares the first size in a sixteenth-pixel bucket
        // within a frame. Across frames the first size must match exactly.
        let mut exact = None;
        for (i, s) in store.entries().iter().enumerate() {
            if s.glyph != id || s.weight != u32::from(weight) || s.axes != coordinates {
                continue;
            }
            if store.header.shared != 0 && s.seen != 0 && bucket(s.px) == bucket(px) {
                exact = Some(i);
                break;
            }
            if s.px == px {
                exact = Some(i);
                if store.header.shared == 0 { break; }
            }
        }
        let page = if let Some(i) = exact {
            i as u32
        } else {
            let mark = scratch.mark();
            let outline = raster::instance_outline(self.face, glyph, px, weight, axes, scratch)?;
            if outline.width == 0 || outline.height == 0 {
                // SAFETY: the empty mask keeps nothing from the outline.
                unsafe { scratch.reset_to(mark) };
                return Ok(GlyphMask::EMPTY);
            }
            store.stats.rasterized += 1;
            let mask = raster::rasterize(&outline, scratch)?;
            let slot = Slot {
                px,
                glyph: id,
                weight: u32::from(weight),
                axes: coordinates,
                width: mask.width,
                height: mask.height,
                left: mask.left,
                top: mask.top,
                ..Slot::default()
            };
            let (page, pixels) = store.insert(slot, mask.pixels.len())?;
            pixels.copy_from_slice(mask.pixels);
            // SAFETY: the cache owns the copy. Neither outline nor raster is used again.
            unsafe { scratch.reset_to(mark) };
            page
        };
        let s = &mut store.slots[page as usize];
        s.seen = 1;
        Ok(GlyphMask { page, x: 0, y: 0, width: s.width, height: s.height, left: s.left, top: s.top })
    }
}
