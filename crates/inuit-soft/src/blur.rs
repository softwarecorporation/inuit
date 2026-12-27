use super::{DrawRecord, PageSource, Region, Surface, bounds, composite, group_map, op, paint_into};

const TILE: usize = 64;
const PASSES: usize = 3;

pub(super) fn radius(records: &[DrawRecord]) -> u32 {
    // scratch_bytes can be called before validation, even on arbitrary words.
    records.iter().filter(|r| r.operation() == op::BEGIN).map(|r| r.extra).max().unwrap_or(0).min(64)
}

fn viewport(begin: &DrawRecord, screen: Region) -> Region {
    bounds(&DrawRecord { clip: begin.rect, ..*begin }, screen)
}

pub(super) fn full_bytes(radius: u32) -> usize {
    if radius == 0 { return 0; }
    let side = TILE + 2 * PASSES * radius as usize;
    4 * side * (side + 1)
}

pub(super) fn bytes(records: &[DrawRecord], radius: u32) -> usize {
    if radius == 0 { return 0; }
    let mut needed = 0;
    for begin in records.iter().filter(|r| r.operation() == op::BEGIN) {
        // A transform can map the local rectangle anywhere on screen.
        if begin.color == 2 { return full_bytes(radius); }
        if begin.extra == 0 { continue; }
        let side = TILE + 2 * PASSES * begin.extra.min(64) as usize;
        let (l, t, r, b) = viewport(begin, (0, 0, i32::MAX, i32::MAX));
        if r > l && b > t {
            needed = needed.max(inuit_inaug::blur_bytes(side, (r - l) as usize, (b - t) as usize));
        }
    }
    needed
}

pub(super) fn expand((l, t, r, b): Region, radius: u32, limit: Region) -> Region {
    let halo = PASSES as i32 * radius as i32;
    (
        l.saturating_sub(halo).max(limit.0),
        t.saturating_sub(halo).max(limit.1),
        r.saturating_add(halo).min(limit.2),
        b.saturating_add(halo).min(limit.3),
    )
}

pub(super) fn paint(
    begin: &DrawRecord,
    children: &[DrawRecord],
    effects: &[DrawRecord],
    pages: &impl PageSource,
    parent: &mut Surface<'_>,
    area: Region,
    scratch: &mut [u8],
) {
    // Only the result sees the inherited clip. Input pixels can also lie
    // outside the damage or the enclosing opacity tile, but not the viewport.
    let map = group_map(begin, parent.map);
    let viewport = if map.is_some() {
        parent.screen
    } else {
        viewport(begin, parent.screen)
    };
    let scale = u64::from(inuit_inaug::blur_scale(begin.extra));
    // At a viewport edge several outputs can read the same halo. Replay once
    // if the union still fits one bounded input tile and its longest line.
    // Validation excludes descendant blurs; opacity tiles have a stack fallback.
    let side = TILE + 2 * PASSES * begin.extra as usize;
    let span = (area.2 - area.0).max(area.3 - area.1) as usize;
    let mut step = TILE;
    if span > TILE && span <= side {
        let (l, t, r, b) = expand(area, begin.extra, viewport);
        let (w, h) = ((r - l) as usize, (b - t) as usize);
        if w.max(h) <= side && inuit_inaug::blur_bytes(side, w, h) <= scratch.len() {
            step = span;
        }
    }
    for top in (area.1..area.3).step_by(step) {
        for left in (area.0..area.2).step_by(step) {
            let right = left.saturating_add(step as i32).min(area.2);
            let bottom = top.saturating_add(step as i32).min(area.3);
            let output = (left, top, right, bottom);
            let input = expand(output, begin.extra, viewport);
            let width = (input.2 - input.0) as usize;
            let height = (input.3 - input.1) as usize;
            let (pixels, line) = scratch.split_at_mut(width * height * 4);
            pixels.fill(0);
            let mut tile = Surface { pixels, stride: width * 4, origin: Some((input.0, input.1)), screen: viewport, map };
            // Opacity children can borrow the line until filtering starts.
            paint_into(children, effects, pages, &mut tile, input, line);
            passes(tile.pixels, line, input, output, begin.extra, scale);
            composite(begin, effects, parent, &tile, output);
        }
    }
}

fn passes(pixels: &mut [u8], scratch: &mut [u8], input: Region, output: Region, radius: u32, scale: u64) {
    let data = pixels.as_chunks_mut::<4>().0;
    let line = scratch.as_chunks_mut::<4>().0;
    let width = (input.2 - input.0) as usize;
    let height = (input.3 - input.1) as usize;
    if width.max(height) <= radius as usize + 1
        && let Some(pixel) = inuit_inaug::blur_covered(data, width, radius, scale)
    {
        data.fill(pixel);
        return;
    }
    for left in (0..PASSES).rev() {
        // Each horizontal pass still has its paired vertical pass ahead.
        let rows = inuit_inaug::blur_lines(output.1 - input.1, output.3 - input.1, height, radius, left + 1);
        for row in data.chunks_exact_mut(width).take(rows.end).skip(rows.start) {
            filter(row, 1, radius as usize, scale, line);
        }
        for x in inuit_inaug::blur_lines(output.0 - input.0, output.2 - input.0, width, radius, left) {
            filter(data.split_at_mut(x).1, width, radius as usize, scale, line);
        }
    }
}

// Copy just the current row or column before overwriting it. Keep the full
// divisor at both edges: outside the viewport stays transparent at every pass.
fn filter(data: &mut [[u8; 4]], step: usize, radius: usize, scale: u64, line: &mut [[u8; 4]]) {
    let line = line.split_at_mut(data.len().div_ceil(step)).0;
    for (dst, src) in line.iter_mut().zip(data.iter().step_by(step)) {
        *dst = *src;
    }
    // Spread BGRA into four 16-bit lanes in B,R,G,A order. Each biased sum
    // fits even when all 129 samples are opaque white.
    let spread = |pixel: &[u8; 4]| {
        let p = u64::from(u32::from_le_bytes(*pixel));
        (p | (p << 24)) & 0x00ff_00ff_00ff_00ff
    };
    let mut sum = radius as u64 * 0x0001_0001_0001_0001;
    for pixel in line.iter().take(radius) {
        sum += spread(pixel);
    }
    // One product fits in 31 bits, so we can average two channels at once.
    let average = |pair: u64| (((pair & 0x0000_ffff_0000_ffff) * scale) >> 23) & 0x0000_00ff_0000_00ff;
    for (i, dst) in data.iter_mut().step_by(step).enumerate() {
        if let Some(pixel) = line.get(i + radius) {
            sum += spread(pixel);
        }
        let channels = average(sum) | (average(sum >> 16) << 16);
        *dst = ((channels | (channels >> 24)) as u32).to_le_bytes();
        if let Some(pixel) = i.checked_sub(radius).and_then(|j| line.get(j)) {
            sum -= spread(pixel);
        }
    }
}
