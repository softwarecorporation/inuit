//! Retained guest memory. No reference into a frame's scratch survives a call.
use super::*;
use inuit_core::tree::Family;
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

/// Draw with text retained across frames. Start with zeroed cache bytes. To
/// discard the cache or change its capacity, zero it again. Allow room for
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
    font_hash: u64,
    frame_hash: u64,
    pixels: usize,
    stride: u32,
    size: [u32; 3],
    lengths: [u32; 3],
    records: u32,
    warnings: u32,
    entries: u32,
    used: u32,
}

// The hash is only a filter. Confirm a hit against the retained inputs.
fn hash(mut state: u64, bytes: &[u8]) -> u64 {
    let (words, rest) = bytes.as_chunks::<8>();
    for word in words {
        state = (state ^ u64::from_ne_bytes(*word)).wrapping_mul(0x100000001b3);
    }
    for &byte in rest {
        state = (state ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    state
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
    // SAFETY: the cache belongs exclusively to this call. All stored fields
    // are numeric and accept every bit pattern, including initial zeroes.
    let memory = unsafe { core::slice::from_raw_parts_mut(cache.data, cache.len as usize) };
    let mut arena = Scratch::new(memory);
    let mut short = |full: Full| {
        cache.needed = full.needed.min(u32::MAX as usize) as u32;
        no_room(full, report)
    };
    let [header] = arena.alloc_slice::<Header>(1).map_err(&mut short)? else { return Err(INVALID) };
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
            font_hash: hash(u64::from(req.font_index), font),
            ..Header::default()
        };
    }
    let mut key = hash(hash(header.font_hash, ir), context);
    for value in size.into_iter().chain(lengths) {
        key = hash(key, &value.to_ne_bytes());
    }
    // Reserve an eighth for damage tracking. A larger scene still renders,
    // but the next changed frame will need a full repaint.
    let previous = arena.alloc_slice::<DrawRecord>(arena.remaining() / 512).map_err(&mut short)?;
    // One index entry per 256 bytes. Payloads are packed without pointers.
    let slots = arena.alloc_slice::<Slot>(arena.remaining() / 256).map_err(&mut short)?;
    let inputs = ir.len() + context.len();
    let available = arena.remaining();
    let required = inputs.saturating_add(header.used as usize);
    if required > available {
        return Err(short(grow(cache.len, required - available)));
    }
    let data = arena.alloc(available - inputs, 1).map_err(&mut short)?;
    let old_ir = arena.alloc(ir.len(), 1).map_err(&mut short)?;
    let old_context = arena.alloc(context.len(), 1).map_err(&mut short)?;
    let same_target = header.pixels == req.pixels as usize && header.stride == req.stride && header.size == size;
    if same_target && header.frame_hash == key && header.lengths == lengths && old_ir == ir && old_context == context {
        report.records = header.records;
        report.warnings = header.warnings;
        cache.reused = 1;
        return Ok(());
    }
    header.pixels = 0;
    let old_count = header.records as usize;
    let mut store = Store { header, slots, data, stats: cache };
    for slot in store.slots.iter_mut().take(store.header.entries as usize) {
        slot.seen = 0;
    }
    let (count, area) = prepare(req, report, Some(&mut store), |_, scene| {
        // SAFETY: stride and length were checked above, and the caller owns
        // this many disjoint writable rows.
        let pixels = unsafe { core::slice::from_raw_parts_mut(req.pixels, stride * height as usize) };
        let old = previous.get(..old_count).filter(|_| same_target);
        let area = inuit_soft::repaint(
            old,
            scene.records,
            &(scene.masks, scene.pictures),
            &mut Target { pixels, stride, width, height },
        );
        if let Some(saved) = previous.get_mut(..scene.records.len()) {
            saved.copy_from_slice(scene.records);
        }
        Ok((scene.records.len(), area))
    })?;
    cache.repainted = area;
    report.records = count as u32;
    old_ir.copy_from_slice(ir);
    old_context.copy_from_slice(context);
    header.pixels = req.pixels as usize;
    header.stride = req.stride;
    header.size = size;
    header.lengths = lengths;
    header.frame_hash = key;
    header.records = report.records;
    header.warnings = report.warnings;
    Ok(())
}

#[derive(Default, Copy, Clone)]
struct Slot {
    px: f32,
    // Zero for text, glyph number plus one for masks.
    glyph: u32,
    seen: u32,
    limit: f32,
    weight: u32,
    start: u32,
    end: u32,
    text_len: u32,
    width: u32,
    height: u32,
    lines: u32,
    left: i32,
    top: i32,
}

pub(super) struct Store<'a> {
    header: &'a mut Header,
    slots: &'a mut [Slot],
    data: &'a mut [u8],
    stats: &'a mut RenderCache,
}

// Account for the two tables that grow with the buffer. An extra 512 bytes
// buys at least one slot and more than 256 bytes of payload.
fn grow(len: u32, missing: usize) -> Full {
    Full { needed: (len as usize).saturating_add(512.max(missing.saturating_mul(2))) }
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

    pub(super) fn pages<'a>(&'a self, scratch: &mut Scratch<'a>) -> Result<&'a [MaskPage<'a>], Full> {
        let pages = scratch.alloc_slice::<MaskPage>(self.entries().len())?;
        for (page, slot) in pages.iter_mut().zip(self.entries()) {
            *page = if slot.glyph == 0 {
                MaskPage { width: 0, height: 0, pixels: &[] }
            } else {
                MaskPage {
                    width: slot.width,
                    height: slot.height,
                    pixels: &self.data[slot.start as usize..slot.end as usize],
                }
            };
        }
        Ok(pages)
    }
}

pub(super) struct Text<'a, 'b> {
    face: &'a Face<'a>,
    store: &'a mut Store<'b>,
}

impl<'a, 'b> Text<'a, 'b> {
    pub(super) fn new(face: &'a Face<'a>, store: &'a mut Store<'b>) -> Self {
        Self { face, store }
    }
}

impl TextMeasurer for Text<'_, '_> {
    fn measure<'a>(
        &mut self,
        text: &str,
        px: f32,
        weight: u16,
        // The guest draws with one face, so the family of a text does not
        // change what it is measured with, and it is not part of a key.
        _: Family,
        limit: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        let store = &mut self.store;
        let weight = u32::from(weight);
        for s in store.entries() {
            if s.glyph != 0 || s.px != px || s.limit != limit || s.weight != weight || s.text_len as usize != text.len()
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
            let glyphs = scratch.alloc_slice::<Placed>(bytes.len() / 12)?;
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
                width: f32::from_bits(s.width),
                height: f32::from_bits(s.height),
                min_width: f32::from_bits(u32::from_ne_bytes(bits)),
                lines: s.lines,
                glyphs,
            });
        }
        store.stats.measured += 1;
        let laid = inuit_text::layout(self.face, text, px, limit, scratch)?;
        let slot = Slot {
            px,
            limit,
            weight,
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

impl<'a> MaskSource<'a> for Text<'_, '_> {
    fn mask(&mut self, glyph: u16, px: f32, _: u16, _: Family, scratch: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        let store = &mut self.store;
        let id = u32::from(glyph) + 1;
        // ScratchMasks shares the first size in a sixteenth-pixel bucket
        // within a frame. Across frames the first size must match exactly.
        let bucket = |size: f32| (size * 16.0 + 0.5) as u16;
        let mut exact = None;
        for (i, s) in store.entries().iter().enumerate() {
            if s.glyph != id {
                continue;
            }
            if s.seen != 0 && bucket(s.px) == bucket(px) {
                exact = Some(i);
                break;
            }
            if s.px == px {
                exact = Some(i);
            }
        }
        let page = if let Some(i) = exact {
            i as u32
        } else {
            let outline = raster::outline(self.face, glyph, px, scratch)?;
            if outline.width == 0 || outline.height == 0 {
                return Ok(GlyphMask::EMPTY);
            }
            store.stats.rasterized += 1;
            let mask = raster::rasterize(&outline, scratch)?;
            let slot = Slot {
                px,
                glyph: id,
                width: mask.width,
                height: mask.height,
                left: mask.left,
                top: mask.top,
                ..Slot::default()
            };
            let (page, pixels) = store.insert(slot, mask.pixels.len())?;
            pixels.copy_from_slice(mask.pixels);
            page
        };
        let s = &mut store.slots[page as usize];
        s.seen = 1;
        Ok(GlyphMask { page, x: 0, y: 0, width: s.width, height: s.height, left: s.left, top: s.top })
    }
}
