//! Grid lines are zero based here. Line zero is the explicit grid's start,
//! even when a negative placement creates implicit tracks before it.
use super::*;
use inuit_inaug::grid_cells::{Area, Lines, Track, checkpoints};
#[cfg(test)]
use inuit_inaug::grid_cells::{place_expiring, place_rows, place_sparse};

#[derive(Clone, Copy, Default)]
pub(super) struct Template<'a> {
    count: i32,
    list: Option<&'a str>,
}

fn positive(s: &str) -> Option<i32> {
    s.parse::<u16>().ok().filter(|&n| n != 0).map(i32::from)
}

impl<'a> Template<'a> {
    fn parse(value: &'a str) -> Option<Self> {
        if let Some(count) = positive(value) {
            return Some(Self { count, list: None });
        }
        let list = value.strip_prefix('[')?.strip_suffix(']')?;
        let mut count = 0u16;
        for token in list.split('_') {
            parse_track(token, 1.0)?;
            count = count.checked_add(1)?;
        }
        Some(Self {
            count: count.into(),
            list: Some(list),
        })
    }
}

pub(super) fn template<'a>(node: &Node<'a>) -> Option<(Template<'a>, Template<'a>)> {
    let mut grid = false;
    let mut cols = Template::default();
    let mut rows = Template::default();
    for class in node.classes.iter().filter_map(|c| c.str()) {
        match class {
            "grid" => grid = true,
            "flex" | "block" => grid = false,
            _ => {
                if let Some(t) = class.strip_prefix("grid-cols-").and_then(Template::parse) {
                    cols = t;
                } else if let Some(t) = class.strip_prefix("grid-rows-").and_then(Template::parse) {
                    rows = t;
                }
            }
        }
    }
    grid.then_some((cols, rows))
}

const AUTO: i32 = i32::MIN;

trait GridLines: Sized {
    fn read(node: &Node<'_>, prefix: &str, count: i32) -> Self;
    fn end(self) -> i32;
    fn overlaps(self, other: Self) -> bool;
}

impl GridLines for Lines {
    fn read(node: &Node<'_>, prefix: &str, count: i32) -> Self {
        let (mut start, mut end) = (None, None);
        let (mut start_span, mut end_span) = (1, 1);
        for class in node.classes.iter().filter_map(|c| c.str()?.strip_prefix(prefix)) {
            let Some((key, value)) = class.split_once('-') else {
                continue;
            };
            match key {
                "span" if value == "full" => {
                    start = Some(0);
                    end = Some(count);
                    (start_span, end_span) = (1, 1);
                }
                "span" => {
                    if let Some(n) = positive(value) {
                        (start_span, end_span) = (n, n);
                        start = None;
                        end = None;
                    }
                }
                "start" | "end" => {
                    let line = match value {
                        "auto" => None,
                        _ => {
                            let Ok(n) = value.parse::<i16>() else { continue };
                            if n == 0 {
                                continue;
                            }
                            Some(if n > 0 {
                                i32::from(n) - 1
                            } else {
                                count + 1 + i32::from(n)
                            })
                        }
                    };
                    if key == "start" {
                        (start, start_span) = (line, 1);
                    } else {
                        (end, end_span) = (line, 1);
                    }
                }
                _ => {}
            }
        }
        if let Some((start, span)) = inuit_inaug::grid_lines_of(
            start.unwrap_or(AUTO), end.unwrap_or(AUTO), start_span, end_span,
        ) {
            return Self { start, span };
        }
        match (start, end) {
            (Some(a), Some(b)) => Self {
                start: a.min(b),
                span: (a - b).abs().max(1),
            },
            (Some(a), _) => Self {
                start: a,
                span: end_span,
            },
            (_, Some(b)) => Self {
                start: b - start_span,
                span: start_span,
            },
            _ => Self {
                start: AUTO,
                span: start_span.max(end_span),
            },
        }
    }

    fn end(self) -> i32 {
        self.start.saturating_add(self.span)
    }

    fn overlaps(self, other: Self) -> bool {
        self.start < other.end() && other.start < self.end()
    }
}

fn collision(areas: &[Area], candidate: Area) -> Option<Area> {
    areas
        .iter()
        .copied()
        .find(|a| a.row.overlaps(candidate.row) && a.col.overlaps(candidate.col))
}

fn place(areas: &mut [Area], cols: i32, rows: i32) -> Result<Area, Full> {
    if let Some(&first) = areas.first()
        && first.col.start == AUTO && first.row.start == AUTO && first.row.span == 1
        && areas.iter().all(|a| *a == first)
        && let Some((across, width, height)) = inuit_inaug::grid_flow_of(areas.len(), first.col.span, cols, rows)
    {
        for (y, row) in areas.chunks_mut(across).enumerate() {
            for (x, a) in row.iter_mut().enumerate() {
                a.col.start = x as i32 * first.col.span;
                a.row.start = y as i32;
            }
        }
        return Ok(Area { col: Lines { start: 0, span: width }, row: Lines { start: 0, span: height } });
    }
    place_general(areas, cols, rows)
}

fn place_rows_rust(areas: &mut [Area], left: i32) -> Result<(), Full> {
    let too_many = Full { needed: usize::MAX };
    let mut recent: [Option<Area>; 2] = [None; 2];
    for i in 0..areas.len() {
        let Some(mut a) = areas.get(i).copied() else { continue };
        if a.row.start == AUTO || a.col.start != AUTO {
            continue;
        }
        // A rejected gap cannot fit a wider cell on the same rows. Keep both
        // cursors when narrow cells fill holes behind alternating wide cells.
        a.col.start = recent.iter().flatten()
            .filter(|p| p.row == a.row && p.col.span <= a.col.span)
            .map(|p| p.col.end()).max().unwrap_or(left);
        let mut remaining = &areas[..];
        loop {
            let mut blocked = 0u64;
            let mut next = a.col.start;
            let mut skipped = i32::MAX;
            let mut resume = remaining.len();
            for (index, other) in remaining.iter().enumerate() {
                let end = other.col.end();
                if end <= a.col.start || !other.row.overlaps(a.row) {
                    continue;
                }
                if blocked == u64::MAX && other.col.start < next.saturating_add(a.col.span) {
                    next = next.max(end);
                    continue;
                }
                // A blocker rules out every start in [start - span + 1, end).
                // Merge those intervals in one word, regardless of source order.
                let lo = other.col.start.saturating_sub(a.col.end()).saturating_add(1).max(0);
                if lo < 64 {
                    let hi = end.saturating_sub(a.col.start).min(64);
                    blocked |= (u64::MAX << lo) & (u64::MAX >> (64 - hi));
                    next = next.max(end);
                } else {
                    skipped = skipped.min(other.col.start);
                    resume = resume.min(index);
                }
            }
            if blocked != u64::MAX {
                a.col.start = a.col.start.checked_add(blocked.trailing_ones() as i32).ok_or(too_many)?;
                break;
            }
            a.col.start = next;
            // Only earlier ranges beyond the window can still block this start.
            if a.col.end() <= skipped {
                break;
            }
            remaining = &remaining[resume..];
        }
        a.col.start.checked_add(a.col.span).ok_or(too_many)?;
        recent = [Some(a), recent[0]];
        if let Some(slot) = areas.get_mut(i) {
            *slot = a;
        }
    }
    Ok(())
}

// Unplaced ranges start at AUTO, outside every possible signed Crepus line.
// A collision skips directly to the far edge of the occupying range.
fn place_general(areas: &mut [Area], cols: i32, rows: i32) -> Result<Area, Full> {
    match inuit_inaug::grid_cells::place(areas, cols, rows) {
        Some(result) => result.map_err(|_| Full { needed: usize::MAX }),
        None => place_rust(areas, cols, rows),
    }
}

fn place_rust(areas: &mut [Area], cols: i32, rows: i32) -> Result<Area, Full> {
    let first = |s: Lines| if s.start == AUTO { 0 } else { s.start };
    let left = areas.iter().map(|a| first(a.col)).min().unwrap_or(0).min(0);
    let top = areas.iter().map(|a| first(a.row)).min().unwrap_or(0).min(0);
    let too_many = Full { needed: usize::MAX };
    place_rows_rust(areas, left)?;
    let mut right = cols;
    let mut occupied_ahead = false;
    for a in areas.iter() {
        right = right.max(if a.col.start == AUTO {
            left + a.col.span
        } else {
            a.col.end()
        });
        occupied_ahead |= a.row.start != AUTO || a.row.span > 1 || a.col.start != AUTO;
    }
    let (mut x, mut y) = (left, top);
    let mut bottom = rows;
    // Long-lived reservations at either end must not keep expired cells
    // or the unplaced tail in every scan. Search those fixed runs separately.
    let first_auto = areas.iter().position(|a| a.row.start == AUTO).unwrap_or(areas.len());
    let after_auto = areas.iter().rposition(|a| a.row.start == AUTO).map_or(first_auto, |i| i + 1);
    let mut start = 0;
    let mut end = areas.len();
    let mut first_live = first_auto;
    let mut reserved = after_auto;
    for i in 0..areas.len() {
        let Some(mut a) = areas.get(i).copied() else { continue };
        if a.row.start == AUTO {
            // The cursor never moves up. Discard expired placements at the
            // front, and search ahead only through the last live reservation.
            while start < first_auto && areas[start].row.end() <= y {
                start += 1;
            }
            while end > after_auto && areas[end - 1].row.end() <= y {
                end -= 1;
            }
            while first_live < i && areas[first_live].row.end() <= y {
                first_live += 1;
            }
            while reserved > i && (areas[reserved - 1].row.start == AUTO || areas[reserved - 1].row.end() <= y) {
                reserved -= 1;
            }
            let blockers = &areas[first_live..reserved.max(i)];
            let hit = |cell| collision(&areas[start..first_auto], cell)
                .or_else(|| collision(blockers, cell))
                .or_else(|| collision(&areas[after_auto..end], cell));
            if a.col.start != AUTO {
                if a.col.start < x {
                    y = y.checked_add(1).ok_or(too_many)?;
                }
                x = a.col.start;
                a.row.start = y;
                while let Some(other) = hit(a) {
                    a.row.start = other.row.end();
                    a.row.start.checked_add(a.row.span).ok_or(too_many)?;
                }
                y = a.row.start;
            } else {
                let mut blocked_until = None;
                loop {
                    if x > right - a.col.span {
                        x = left;
                        y = blocked_until.take().or_else(|| y.checked_add(1)).ok_or(too_many)?;
                    }
                    a.col.start = x;
                    a.row.start = y;
                    // With only auto cells one row tall, the cursor has left
                    // every occupied range behind. A long list stays linear.
                    if !occupied_ahead {
                        break;
                    }
                    let Some(other) = hit(a) else { break };
                    // Only a search from the left proves the whole row blocked.
                    // Its collisions persist until the first blocker ends.
                    if x == left || (other.col.start == left && other.col.end() == right) {
                        blocked_until = Some(other.row.end());
                    } else if let Some(end) = &mut blocked_until {
                        *end = (*end).min(other.row.end());
                    }
                    x = other.col.end();
                }
                x = a.col.end();
            }
            if let Some(slot) = areas.get_mut(i) {
                *slot = a;
            }
        }
        bottom = bottom.max(a.row.start.checked_add(a.row.span).ok_or(too_many)?);
    }
    Ok(Area {
        col: Lines {
            start: left,
            span: right.checked_sub(left).ok_or(too_many)?,
        },
        row: Lines {
            start: top,
            span: bottom.checked_sub(top).ok_or(too_many)?,
        },
    })
}

// During sizing the second word is a fraction weight, zero for pixels and
// negative for auto. Once sizes are settled it holds the track's offset.
const AUTO_TRACK: Track = Track { size: 0., weight: -1. };

fn parse_track(token: &str, scale: f32) -> Option<Track> {
    if token == "auto" {
        return Some(AUTO_TRACK);
    }
    if let Some(fr) = token.strip_suffix("fr") {
        let weight = fr.parse::<f32>().ok()?;
        return (weight.is_finite() && weight > 0.).then_some(Track { size: 0., weight });
    }
    let size = token.strip_suffix("px")?.parse::<f32>().ok()? * scale;
    (size.is_finite() && size >= 0.).then_some(Track { size, weight: 0. })
}

#[derive(Default)]
pub(super) struct Tables<'a> {
    areas: &'a mut [Area],
    placement: Option<(u32, Area)>,
    cols: AxisTable<'a>,
    rows: AxisTable<'a>,
    order: &'a mut [u32],
}

#[derive(Default)]
struct AxisTable<'a> {
    tracks: &'a mut [Track],
    cuts: &'a mut [i32],
}

fn table<'s, 'a, T: Copy>(storage: &'s mut &'a mut [T], len: usize, initial: T, scratch: &mut Scratch<'a>) -> Result<&'s mut [T], Full> {
    if storage.len() < len {
        *storage = scratch.filled(len, initial)?;
        return Ok(storage);
    }
    let (items, _) = storage.split_at_mut(len);
    items.fill(initial);
    Ok(items)
}

const BLOCK: usize = 64;

struct Tracks<'a> {
    items: &'a mut [Track],
    cuts: &'a [i32],
    uniform: usize,
    start: i32,
    gap: f32,
}

#[derive(Clone, Copy)]
enum Pass<'a> {
    Single { prepare_auto: bool },
    Spans,
    Auto { indices: &'a [u32], defer_fractions: bool },
    WithFractions,
}

impl Pass<'_> {
    // An empty index list means the whole axis shares a single span length.
    // Only an indexed group of one can apply its growth immediately.
    fn batches_growth(self) -> bool {
        matches!(self, Pass::Auto { indices, .. } if indices.len() != 1)
    }

    fn cells<'a>(self, areas: &'a [Area], first: u32) -> impl Iterator<Item = (u32, &'a Area)> {
        let indices = match self {
            Pass::Auto { indices, .. } => indices,
            _ => &[],
        };
        let count = if indices.is_empty() { areas.len() } else { indices.len() };
        (0..count).map(move |i| {
            let offset = if indices.is_empty() { i } else { indices[i] as usize };
            (first + offset as u32, &areas[offset])
        })
    }
}

impl<'a> Tracks<'a> {
    fn new<'b>(
        t: Template<'_>, bounds: Lines, gap: f32, scale: f32, areas: &[Area], rows: bool,
        storage: &'a mut AxisTable<'b>, scratch: &mut Scratch<'b>,
    ) -> Result<Self, Full> {
        let count = bounds.span as usize;
        let uniform = t.list.is_none() && bounds.start == 0 && bounds.span == t.count;
        let sparse = count >= 2 * BLOCK && areas.len() <= count / 16;
        if uniform {
            let len = if sparse { count.div_ceil(BLOCK) } else { count };
            let items = table(&mut storage.tracks, len, Track { size: 0., weight: 1. }, scratch)?;
            return Ok(Self { items, cuts: &[], uniform: count, start: 0, gap });
        }
        let cuts = if sparse && (t.list.is_none() || t.count as usize <= count / 8) {
            run_boundaries(t, bounds, areas, rows, &mut storage.cuts, scratch)?
        } else { &[] };
        let len = if cuts.is_empty() { count } else { cuts.len() - 1 };
        let items = table(&mut storage.tracks, len, AUTO_TRACK, scratch)?;
        let axis = Self { items, cuts, uniform: 0, start: bounds.start, gap };
        let explicit = axis.range(Lines { start: 0, span: t.count });
        let explicit = axis.items.iter_mut().skip(explicit.start).take(explicit.len());
        if let Some(list) = t.list {
            for (item, token) in explicit.zip(list.split('_')) {
                *item = parse_track(token, scale).unwrap_or(AUTO_TRACK);
            }
        } else {
            for item in explicit {
                item.weight = 1.;
            }
        }
        Ok(axis)
    }

    #[inline]
    fn range(&self, lines: Lines) -> core::ops::Range<usize> {
        if !self.cuts.is_empty() {
            return run_range(self.cuts, lines);
        }
        (lines.start - self.start) as usize..(lines.end() - self.start) as usize
    }

    // Pixel tracks cannot grow. Check the actual tracks, including implicit autos,
    // once per axis and still measure children for their cached text and scratch.
    fn can_grow(&self) -> bool {
        self.items.iter().any(|t| t.weight != 0.)
    }

    #[inline]
    fn has_auto(&self) -> bool {
        self.uniform == 0 && self.items.iter().any(|t| t.weight < 0.)
    }

    // A fraction claims only the space left after all auto tracks have grown.
    // On fixed axes resolve ignores the intrinsic sizes of fractions.
    fn passes<'s, 'b>(
        &self, fixed: Option<f32>, areas: &'s [Area], rows: bool,
        storage: &'s mut &'b mut [u32], scratch: &mut Scratch<'b>,
    ) -> Result<impl Iterator<Item = Pass<'s>> + use<'s>, Full> {
        let auto = self.has_auto();
        let defer_fractions = auto && fixed.is_none() && self.items.iter().any(|t| t.weight > 0.);
        let lines = move |a: &Area| if rows { a.row } else { a.col };
        let spans = areas.iter().enumerate().filter(|(_, a)| lines(a).span > 1);
        let length = move |i: u32| lines(&areas[i as usize]).span;
        let mut rest = spans.clone();
        let first = rest.next().map(|(_, a)| lines(a).span);
        // Keep the common single-length path allocation-free. Only the indices
        // move: placement and later painting still use the original cell order.
        let order: &[u32] = if auto && rest.any(|(_, a)| Some(lines(a).span) != first) {
            let order = table(storage, spans.clone().count(), 0, scratch)?;
            for (slot, (i, _)) in order.iter_mut().zip(spans) { *slot = i as u32; }
            inuit_inaug::grid_cells::sort_spans(areas, order, rows);
            order
        } else { &[] };
        // This iterator stays live while measuring nested grids. Keep flags
        // instead of storing several pending Pass values in every guest frame.
        let mut single = true;
        let prepare_auto = auto && first.is_some();
        let mut unsorted = first.is_some() && order.is_empty();
        let mut fractions = first.is_some() && defer_fractions;
        let mut groups = order.chunk_by(move |&a, &b| length(a) == length(b));
        Ok(core::iter::from_fn(move || {
            if core::mem::take(&mut single) {
                Some(Pass::Single { prepare_auto })
            } else if core::mem::take(&mut unsorted) {
                Some(if auto { Pass::Auto { indices: &[], defer_fractions } } else { Pass::Spans })
            } else if let Some(indices) = groups.next() {
                Some(Pass::Auto { indices, defer_fractions })
            } else {
                core::mem::take(&mut fractions).then_some(Pass::WithFractions)
            }
        }))
    }

    fn accepts(&self, pass: Pass, lines: Lines) -> bool {
        match pass {
            Pass::Single { .. } => lines.span == 1,
            Pass::Spans => lines.span > 1,
            Pass::Auto { defer_fractions, .. } => lines.span > 1 &&
                (!defer_fractions || !self.items[self.range(lines)].iter().any(|t| t.weight > 0.)),
            Pass::WithFractions => lines.span > 1 && self.items[self.range(lines)].iter().any(|t| t.weight > 0.),
        }
    }

    // Lend the auto marker to this batch. Negative zero means no proposed
    // growth, distinct from the positive zero of a pixel track.
    fn finish_pass(&mut self, pass: Pass, areas: &[Area], lines: fn(&Area) -> Lines) {
        let indices = match pass {
            Pass::Single { prepare_auto: true } => {
                for t in self.items.iter_mut().filter(|t| t.weight < 0.) { t.weight = -0.; }
                return;
            }
            Pass::Auto { indices, .. } if pass.batches_growth() => indices,
            _ => return,
        };
        let commit = |items: &mut [Track]| {
            for t in items.iter_mut().filter(|t| t.weight < 0.) {
                t.size -= t.weight;
                t.weight = -0.;
            }
        };
        // Clearing the proposal makes a second visit to an overlap a no-op.
        if let Some(&first) = indices.first()
            && indices.len().saturating_mul(lines(&areas[first as usize]).span as usize) < self.items.len()
        {
            for &i in indices {
                let range = self.range(lines(&areas[i as usize]));
                commit(&mut self.items[range]);
            }
        } else {
            commit(self.items);
        }
    }

    fn contribute(&mut self, lines: Lines, size: f32, pass: Pass) {
        // Equal fractions only need the largest share. Accumulate it in the first track.
        let range = if self.uniform != 0 { 0..1 } else { self.range(lines) };
        let start = range.start;
        let Some(items) = self.items.get_mut(range) else { return };
        if lines.span == 1 && let [track] = items && self.gap.is_finite()
            && let Some(next) = inuit_inaug::grid_single_of(track.size, track.weight, size)
        {
            track.size = next;
            return;
        }
        let (mut weight, mut autos, mut used) = (0f64, 0usize, 0f32);
        for (i, t) in items.iter().enumerate() {
            let n = run_length(self.cuts, start + i);
            if t.weight > 0. {
                weight += f64::from(t.weight) * n as f64;
            } else {
                used = advance(used, t.size, n);
                if t.weight.is_sign_negative() { autos += n; }
            }
        }
        if self.uniform != 0 { weight = f64::from(lines.span); }
        let values = [size, gaps(lines.span as usize), self.gap, used];
        let extra = inuit_inaug::grid_contribution_of(values, weight > 0., autos)
            .unwrap_or_else(|| grid_contribution(values, weight > 0., autos));
        if weight > 0. {
            for t in items.iter_mut().filter(|t| t.weight > 0.) {
                t.size = t.size.max((f64::from(extra) * f64::from(t.weight) / weight) as f32);
            }
        } else if extra > 0. {
            if pass.batches_growth() {
                for t in items.iter_mut().filter(|t| t.weight.is_sign_negative()) {
                    t.weight = t.weight.min(-extra);
                }
            } else {
                for t in items.iter_mut().filter(|t| t.weight.is_sign_negative()) {
                    t.size += extra;
                }
            }
        }
    }

    fn resolve(&mut self, fixed: Option<f32>, limit: Option<f32>, minimum: f32, wrap: bool) -> f32 {
        if self.uniform != 0 {
            let unit = self.items.first().map_or(0., |t| t.size);
            let flexible = (f64::from(unit) * self.uniform as f64) as f32;
            let totals = [gaps(self.uniform) * self.gap, 0., 1., flexible, 0.];
            let (spare, _, _) = inuit_inaug::grid_space_of(totals, fixed, limit, minimum, wrap)
                .unwrap_or_else(|| grid_space(totals, fixed, limit, minimum, wrap));
            let size = (f64::from(spare) / self.uniform as f64) as f32;
            let mut offset = 0.;
            if self.items.len() == self.uniform {
                for t in self.items.iter_mut() {
                    *t = Track { size, weight: offset };
                    offset += size + self.gap;
                }
            } else {
                offset = self.fill_checkpoints(size);
            }
            return (offset - self.gap).max(0.);
        }
        let len = self.cuts.last().map_or(self.items.len(), |&end| (end - self.start) as usize);
        let mut rigid = gaps(len) * self.gap;
        let (mut auto, mut count, mut weight, mut unit) = (0., 0usize, 0f64, 0f64);
        for (i, t) in self.items.iter().enumerate() {
            let n = run_length(self.cuts, i);
            if t.weight > 0. {
                weight += f64::from(t.weight) * n as f64;
                // Only a content-sized axis needs a natural fraction size.
                if fixed.is_none() {
                    unit = unit.max(f64::from(t.size) / f64::from(t.weight));
                }
            } else if t.weight.is_sign_negative() {
                auto = advance(auto, t.size, n);
                count += n;
            } else {
                rigid += t.size;
            }
        }
        // Send one combined fraction: its length can fit in f32 even when
        // the sum of weights or the length of a single unit cannot.
        let fractions = if weight > 0. { 1. } else { 0. };
        let flexible = (unit * weight) as f32;
        let totals = [rigid, auto, fractions, flexible, count as f32];
        let (spare, shrink, extra) = inuit_inaug::grid_space_of(totals, fixed, limit, minimum, wrap)
            .unwrap_or_else(|| grid_space(totals, fixed, limit, minimum, wrap));
        let mut offset = 0.;
        for (i, t) in self.items.iter_mut().enumerate() {
            if t.weight > 0. {
                t.size = (f64::from(spare) * f64::from(t.weight) / weight) as f32;
            } else if t.weight.is_sign_negative() {
                if let Some(ratio) = shrink {
                    t.size *= ratio;
                } else if weight == 0. {
                    t.size += extra;
                }
            }
            t.weight = offset;
            offset = advance(offset, t.size + self.gap, run_length(self.cuts, i));
        }
        (offset - self.gap).max(0.)
    }

    #[inline]
    fn area(&self, lines: Lines) -> (f32, f32) {
        if self.uniform > self.items.len() {
            let a = self.checkpoint(lines.start as usize);
            let b = if lines.span == 1 { a } else { self.checkpoint((lines.end() - 1) as usize) };
            return (a.weight, b.weight - a.weight + b.size);
        }
        let items = self.items.get(self.range(lines)).unwrap_or_default();
        match (items.first(), items.last()) {
            (Some(a), Some(b)) => (a.weight, b.weight - a.weight + b.size),
            _ => (0., 0.),
        }
    }

    #[inline(never)]
    fn fill_checkpoints(&mut self, size: f32) -> f32 {
        // For short axes the additions cost less than finding runs of equal increments.
        if self.uniform >= 1024 && let Some(end) = checkpoints(self.items, self.uniform, size, self.gap) {
            return end;
        }
        let mut offset = 0.;
        for (block, t) in self.items.iter_mut().enumerate() {
            *t = Track { size, weight: offset };
            for _ in 0..BLOCK.min(self.uniform - block * BLOCK) { offset += size + self.gap; }
        }
        offset
    }

    #[inline(never)]
    fn checkpoint(&self, i: usize) -> Track {
        let Some(t) = self.items.get(i / BLOCK) else { return AUTO_TRACK };
        let mut offset = t.weight;
        for _ in 0..i % BLOCK { offset += t.size + self.gap; }
        Track { weight: offset, size: t.size }
    }
}

// Tracks between two cuts have the same kind and receive the same contributions.
// Isolate the last track of each span too: area() needs its exact rounded offset.
#[inline(never)]
fn run_boundaries<'s, 'a>(
    t: Template<'_>, bounds: Lines, areas: &[Area], rows: bool,
    storage: &'s mut &'a mut [i32], scratch: &mut Scratch<'a>,
) -> Result<&'s [i32], Full> {
    // A truncated child slice leaves a suffix of zero-span areas. Keep the
    // original track table: a missing cell has no last track to isolate.
    if areas.last().is_some_and(|a| a.col.span == 0) { return Ok(&[]); }
    let listed = if t.list.is_some() { t.count } else { 0 };
    let cuts = table(storage, 4 + listed as usize + 3 * areas.len(), 0, scratch)?;
    let edges = [bounds.start, bounds.end(), 0, t.count].into_iter().chain(0..listed);
    let cells = areas.iter().flat_map(|a| {
        let l = if rows { a.row } else { a.col };
        [l.start, l.end() - 1, l.end()]
    });
    for (slot, line) in cuts.iter_mut().zip(edges.chain(cells)) { *slot = line; }
    cuts.sort_unstable();
    let mut n = 1;
    for i in 1..cuts.len() {
        if cuts[i] != cuts[n - 1] {
            cuts[n] = cuts[i];
            n += 1;
        }
    }
    Ok(cuts.split_at(n).0)
}

#[inline(never)]
fn run_range(cuts: &[i32], lines: Lines) -> core::ops::Range<usize> {
    cuts.partition_point(|&x| x < lines.start)..cuts.partition_point(|&x| x < lines.end())
}

fn run_length(cuts: &[i32], i: usize) -> usize {
    if cuts.is_empty() { return 1; }
    match cuts.get(i..=i + 1) {
        Some([a, b]) => (b - a) as usize,
        _ => 1,
    }
}

#[inline]
fn advance(offset: f32, step: f32, count: usize) -> f32 {
    if count == 1 { offset + step } else { advance_run(offset, step, count) }
}

#[inline(never)]
fn advance_run(mut offset: f32, step: f32, count: usize) -> f32 {
    if count >= 1024 && step != 0. && let Some(end) = inuit_inaug::grid_cells::advance(offset, step, count) {
        return end;
    }
    for _ in 0..count {
        let next = offset + step;
        if next == offset { return next; }
        offset = next;
    }
    offset
}

fn grid_contribution([size, gaps, gap, used]: [f32; 4], fractions: bool, autos: usize) -> f32 {
    let room = (size - gaps * gap).max(0.);
    let extra = (room - used).max(0.);
    if fractions { extra } else if autos > 0 { extra / autos as f32 } else { 0. }
}

fn grid_space(
    [rigid, auto, weight, unit, count]: [f32; 5],
    fixed: Option<f32>,
    limit: Option<f32>,
    minimum: f32,
    wrap: bool,
) -> (f32, Option<f32>, f32) {
    let natural = rigid + auto + unit * weight;
    let extent = fixed.unwrap_or_else(|| natural.min(limit.unwrap_or(natural)).max(minimum));
    let room = (extent - rigid).max(0.);
    let spare = (room - auto).max(0.);
    let shrink = (wrap && auto > room).then(|| room / auto);
    let extra = if shrink.is_none() && weight == 0. && count > 0. { spare / count } else { 0. };
    (spare, shrink, extra)
}

impl<'p, 'a, T: TextMeasurer> Placer<'p, 'a, T> {
    pub(super) fn grid(
        &mut self,
        node: &Node<'p>,
        index: u32,
        template: (Template<'_>, Template<'_>),
        mut fixed: (Option<f32>, Option<f32>),
        limit: (Option<f32>, Option<f32>),
        gap: (f32, f32),
        x: f32,
        y: f32,
        clip: Option<Rect>,
        scratch: &mut Scratch<'a>,
    ) -> Result<(f32, f32), Full> {
        let style = &node.style;
        let pad = inset(style);
        // A conflicting minimum wins for both the outer box and its inner tracks.
        if style.min_width > style.max_width {
            fixed.0 = Some((style.min_width - pad.horizontal()).max(0.));
        }
        if style.min_height > style.max_height {
            fixed.1 = Some((style.min_height - pad.vertical()).max(0.));
        }
        // Nested grids need separate tables while these are live. Return them only
        // after the last child, without rewinding cached text in the same arena.
        let mut tables = core::mem::take(&mut self.grid_tables);
        // The screen is immutable for this Placer. Measuring the same grid
        // at another width changes track sizes, never its child line numbers.
        let count = node.children().len();
        let bounds = if let Some((owner, bounds)) = tables.placement && owner == index {
            bounds
        } else {
            let auto = Lines { start: AUTO, span: 1 };
            let areas = table(&mut tables.areas, count, Area { col: auto, row: auto }, scratch)?;
            for (i, a) in node.children().zip(areas.iter_mut()) {
                let Some(child) = self.node(i) else {
                    // A truncated caller-built Screen has no cell at this index.
                    *a = Area::default();
                    continue;
                };
                if child.classes.is_empty() { continue; }
                a.col = Lines::read(child, "col-", template.0.count);
                a.row = Lines::read(child, "row-", template.1.count);
            }
            let bounds = place(areas, template.0.count, template.1.count)?;
            tables.placement = Some((index, bounds));
            bounds
        };
        let areas = &tables.areas[..count];
        let mut cols = Tracks::new(template.0, bounds.col, gap.0, self.screen.scale, areas, false, &mut tables.cols, scratch)?;
        let mut rows = Tracks::new(template.1, bounds.row, gap.1, self.screen.scale, areas, true, &mut tables.rows, scratch)?;
        let cells = node.children().zip(areas.iter());
        if fixed.0.is_none() || cols.has_auto() {
            let can_grow = fixed.0.is_some() || cols.can_grow();
            for pass in cols.passes(fixed.0, areas, false, &mut tables.order, scratch)? {
                for (i, a) in pass.cells(areas, node.first_child) {
                    if !cols.accepts(pass, a.col) { continue; }
                    let Some(child) = self.node(i) else { continue };
                    let width = match child.style.width {
                        Size::Points(n) => clamp(n, child.style.min_width, child.style.max_width),
                        _ => self.measure(i, Constraint::Content, Constraint::Content, scratch)?.0,
                    };
                    if can_grow {
                        cols.contribute(a.col, width + child.style.margin.horizontal(), pass);
                    }
                }
                cols.finish_pass(pass, areas, |a| a.col);
            }
        }
        let w = cols.resolve(fixed.0, limit.0, style.min_width - pad.horizontal(), true);
        let width = |child: &Node<'_>, room: f32| {
            Self::offer(child.style.width, true, Some(room), Some(room), child.style.margin.horizontal())
        };
        if fixed.1.is_none() || rows.has_auto() {
            let can_grow = fixed.1.is_some() || rows.can_grow();
            for pass in rows.passes(fixed.1, areas, true, &mut tables.order, scratch)? {
                for (i, a) in pass.cells(areas, node.first_child) {
                    if !rows.accepts(pass, a.row) { continue; }
                    let Some(child) = self.node(i) else { continue };
                    let height = match child.style.height {
                        Size::Points(n) => clamp(n, child.style.min_height, child.style.max_height),
                        _ => self.measure(i, width(child, cols.area(a.col).1), Constraint::Content, scratch)?.1,
                    };
                    if can_grow {
                        rows.contribute(a.row, height + child.style.margin.vertical(), pass);
                    }
                }
                rows.finish_pass(pass, areas, |a| a.row);
            }
        }
        let h = rows.resolve(fixed.1, limit.1, style.min_height - pad.vertical(), false);
        let mut rect = final_box(style, x, y,
            sized(style.width, fixed.0, limit.0, w) + pad.horizontal(),
            sized(style.height, fixed.1, limit.1, h) + pad.vertical(),
        );
        // Enforce conflicting minima without copying Style to change its maxima.
        rect.w = rect.w.max(style.min_width);
        rect.h = rect.h.max(style.min_height);
        let size = (rect.w, rect.h);
        if self.measuring {
            self.grid_tables = tables;
            return Ok(size);
        }
        if !node.style.clip && (w + pad.horizontal() > size.0 + 0.5 || h + pad.vertical() > size.1 + 0.5) {
            self.warn(index, WarningKind::Overflows, scratch)?;
        }
        let clip = if node.style.clip {
            clipped_through(clip, rect)
        } else {
            clip
        };
        let (scroll_x, scroll_y) = if matches!(node.kind, Kind::Scroll | Kind::List) {
            let room = (size.0 - pad.horizontal(), size.1 - pad.vertical());
            let max = (along_through((w, h), node.axis) - along_through(room, node.axis).max(0.)).max(0.);
            let scroll = clamp(node.scroll, 0., max);
            if let Some(entry) = self.nodes.get_mut(index as usize) {
                entry.scroll = scroll;
                entry.scroll_max = max;
            }
            if node.axis == Axis::Row { (scroll, 0.) } else { (0., scroll) }
        } else {
            (0., 0.)
        };
        for (i, a) in cells {
            let Some(child) = self.node(i) else { continue };
            let margin = child.style.margin;
            let (dx, available) = cols.area(a.col);
            let (dy, room) = rows.area(a.row);
            let height = Self::offer(child.style.height, true, Some(room), Some(room), margin.vertical());
            self.place(
                i,
                width(child, available),
                height,
                x + pad.left + dx + margin.left - scroll_x,
                y + pad.top + dy + margin.top - scroll_y,
                clip,
                scratch,
            )?;
        }
        self.grid_tables = tables;
        Ok(size)
    }
}

#[cfg(test)]
#[path = "../tests/common/grid_space.rs"]
mod space_cases;

#[test]
fn general_placement_matches_rust_across_cursor_and_mask_limits() {
    if inuit_inaug::layout().is_none() { return; }
    let mut seed = 23u32;
    let mut draw = |n| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as i32 % n
    };
    for count in [0, 1, 8, 63, 64, 65, 131] {
        for cols in [0, 5, 64, 128, 129, 577] {
            for case in 0..32 {
                let mut actual = vec![Area::default(); count];
                for a in &mut actual {
                    let x = if draw(4) == 0 { draw(12) - 3 } else { AUTO };
                    let y = if draw(5) == 0 { draw(16) - 4 } else { AUTO };
                    a.col = Lines { start: x, span: 1 + draw(7) };
                    a.row = Lines { start: y, span: 1 + draw(5) };
                }
                let mut expected = actual.clone();
                let bounds = place_rust(&mut expected, cols, 3).unwrap();
                let placed = inuit_inaug::grid_cells::place(&mut actual, cols, 3).unwrap().unwrap();
                assert!(placed == bounds && actual == expected, "{count} cells, {cols} columns, case {case}");
            }
        }
    }
}

#[test]
fn late_band_decline_preserves_first_fit_on_unsorted_rows() {
    let cell = |x, w, y, h| Area { col: Lines { start: x, span: w }, row: Lines { start: y, span: h } };
    // The last reservation blocks column 1 on both rows. The first two
    // cells fit at 2. A width of 60 then fits exactly; 61 exceeds the band.
    for width in [60, 61] {
        let mut areas = [cell(AUTO, 2, 71, 1), cell(AUTO, 2, 0, 1),
            cell(AUTO, width, 71, 1), cell(1, 1, 0, 72)];
        let mut expected = areas;
        let bounds = place_rust(&mut expected, 1, 0).unwrap();
        assert_eq!(expected.map(|a| a.col.start), [2, 2, 4, 1]);
        assert!(bounds == cell(0, 4 + width, 0, 72));
        assert!(place_general(&mut areas, 1, 0).unwrap() == bounds && areas == expected);
    }
}

#[test]
fn row_holes_match_rust_across_word_edges_and_recycled_rows() {
    if inuit_inaug::layout().is_none() { return; }
    let cell = |x, w, y, h| Area { col: Lines { start: x, span: w }, row: Lines { start: y, span: h } };
    for count in [24, 48, 96, 192, 384, 768, 1536] {
        let mut input: Vec<_> = (0..count).map(|i| {
            if i % 5 == 0 { cell(1 + i % 20, 1, i % 3, 1) }
            else if i % 2 == 0 { cell(AUTO, 1 + i % 4, i % 3, 1) }
            else { cell(AUTO, 1 + i % 4, AUTO, 1 + i % 3) }
        }).collect();
        for depth in [3, 72, 73] {
            // At depth 72 only the first 64 columns fit. A later decline
            // must retain the holes already filled, without placing twice.
            if depth > 3 { input[0].row.start = depth - 1; }
            let mut expected = input.clone();
            let mut actual = input.clone();
            let bounds = place_rust(&mut expected, 24, 96).unwrap();
            let placed = inuit_inaug::grid_cells::place(&mut actual, 24, 96).unwrap().unwrap();
            assert!(placed == bounds && actual == expected, "{count} cells at depth {depth}");
        }
    }
}

#[test]
fn sparse_grid_reuses_tall_reservations_until_they_end() {
    let cell = |x, y, height| Area {
        col: Lines { start: x, span: 1 }, row: Lines { start: y, span: height },
    };
    let mut areas = [cell(AUTO, AUTO, 1); 66];
    areas[7] = cell(1, 2, 14);
    areas[41] = cell(-1, -2, 18);
    let bounds = place_general(&mut areas, 3, 0).unwrap();
    assert_eq!((bounds.col.start, bounds.col.span), (-1, 4));
    assert_eq!((bounds.row.start, bounds.row.span), (-2, 24));
    let mut placed = areas.iter().filter(|a| a.row.span == 1);
    for row in -2..22 {
        for col in -1..3 {
            if row < 16 && (col == -1 || (col == 1 && row >= 2)) { continue; }
            assert!(placed.next() == Some(&cell(col, row, 1)));
        }
    }
    assert!(placed.next().is_none());
}

#[test]
fn multi_row_cells_respect_both_fixed_ends_until_they_expire() {
    let cell = |x, y, h| Area { col: Lines { start: x, span: 1 }, row: Lines { start: y, span: h } };
    let mut areas = [cell(AUTO, AUTO, 2); 70];
    areas[0] = cell(0, 0, 4);
    areas[69] = cell(2, 0, 6);
    let bounds = place_general(&mut areas, 3, 0).unwrap();
    assert!(areas[0] == cell(0, 0, 4) && areas[69] == cell(2, 0, 6));
    assert!(areas[1..5] == [cell(1, 0, 2), cell(1, 2, 2), cell(0, 4, 2), cell(1, 4, 2)]);
    for (i, a) in areas[5..69].iter().enumerate() {
        assert!(*a == cell(i as i32 % 3, 6 + 2 * (i as i32 / 3), 2));
    }
    assert_eq!(bounds.row.end(), 50);
}

#[test]
fn fixed_columns_skip_occupied_rows_without_advancing_the_column_cursor() {
    if inuit_inaug::layout().is_none() { return; }
    let cell = |x, w, y, h| Area { col: Lines { start: x, span: w }, row: Lines { start: y, span: h } };
    for columns in [3, 63, 64, 65, 127, 128] {
        let mut input = [cell(AUTO, 1, AUTO, 1); 39];
        for (i, a) in input.iter_mut().enumerate() {
            let w = 1 + i as i32 % 3;
            let x = if i % 4 == 0 { AUTO } else { -2 + (i as i32 * 17) % (columns - w + 1) };
            *a = cell(x, w, AUTO, 1 + i as i32 % 5);
        }
        input[17] = cell(-2, 2, 5, 3);
        input[28] = cell(-1, 2, -3, 7);
        input[36] = cell(-2, 1, 2, 4);
        let mut expected = input;
        let bounds = place_rust(&mut expected, columns - 2, 0).unwrap();
        assert_eq!(place_expiring(&mut input, -2, -3, columns - 2, 0), Some(bounds.row.end()));
        assert!(input == expected, "{columns} columns");
    }
}

#[test]
fn mixed_heights_check_the_entire_span_against_future_reservations() {
    if inuit_inaug::layout().is_none() { return; }
    let cell = |x, w, y, h| Area { col: Lines { start: x, span: w }, row: Lines { start: y, span: h } };
    for columns in [1, 63, 64, 65, 127, 128] {
        let mut input = [cell(AUTO, 1, AUTO, 1); 42];
        for (i, a) in input.iter_mut().enumerate() {
            *a = cell(AUTO, 1 + i as i32 * 13 % columns, AUTO, 1 + i as i32 % 4);
        }
        input[5] = cell(-3, columns, -2, 2);
        for i in 0..9 {
            input[8 + i * 4] = cell(columns - 4, 1, 1 + i as i32 % 3, 7);
            let mut actual = input;
            let result = place_expiring(&mut actual, -3, -2, columns - 3, 0);
            if i == 8 {
                assert_eq!(result, None);
                assert!(actual == input);
            } else {
                let mut expected = input;
                let bounds = place_rust(&mut expected, columns - 3, 0).unwrap();
                assert_eq!(result, Some(bounds.row.end()));
                assert!(actual == expected);
            }
        }
    }
}

#[test]
fn wide_sparse_batches_match_the_rust_cursor_across_word_edges() {
    if inuit_inaug::layout().is_none() { return; }
    let cell = |x, w, y, h| Area { col: Lines { start: x, span: w }, row: Lines { start: y, span: h } };
    for columns in [64, 65, 66, 97, 127, 128] {
        for width in [1, 2, 31, 63, 64, columns] {
            let mut areas = [cell(AUTO, width, AUTO, 1); 39];
            areas[1] = cell(columns - 4, 1, 4, 1);
            areas[9] = cell(60, (columns - 63).min(5), 0, 3);
            areas[12] = cell(58, 3, 0, 2);
            areas[36] = cell(-3, 4, -2, 3);
            for _ in 0..2 {
                let mut expected = areas;
                let bounds = place_rust(&mut expected, columns - 3, 0).unwrap();
                let mut actual = areas;
                assert_eq!(place_sparse(&mut actual, -3, -2, columns - 3, 0), Some(bounds.row.end()));
                assert!(actual == expected, "{columns} columns, width {width}");
                areas.reverse();
            }
        }
    }
}

#[test]
fn sparse_search_declines_unsupported_cells_before_writing() {
    let cell = |x, y, height| Area {
        col: Lines { start: x, span: 1 }, row: Lines { start: y, span: height },
    };
    for last in [cell(AUTO, AUTO, 2), cell(0, AUTO, 1), cell(1, 0, 1)] {
        let mut areas = [cell(AUTO, AUTO, 1), cell(1, 0, 1), cell(0, 1, 1), last];
        let original = areas;
        assert_eq!(place_sparse(&mut areas, 0, 0, 2, 1), None);
        assert!(areas == original);
    }
}

#[test]
fn row_search_matches_rust_when_wider_cells_fill_cached_openings() {
    if inuit_inaug::layout().is_none() {
        return;
    }
    let cell = |start, span, y, height| Area {
        col: Lines { start, span }, row: Lines { start: y, span: height },
    };
    for gap in [1, 2, 63, 64, 65, 127, 128, 129] {
        for width in [1, 2, 63, 64, 65, 127, 128, 129] {
            for y in [-2, -1] {
                let mut actual = [
                    cell(AUTO, 1, -2, 2), cell(AUTO, width, y, 2), cell(AUTO, 1, -1, 1),
                    cell(AUTO, 1, -2, 2), cell(gap, 1, -1, 1), cell(-8, 8, -2, 2),
                    cell(1, 1, AUTO, 1),
                ];
                let mut expected = actual;
                place_rows_rust(&mut expected, -8).unwrap();
                assert_eq!(place_rows(&mut actual, -8), Some(true));
                assert!(actual == expected, "gap {gap}, width {width}, row {y}");
            }
        }
    }
}

#[test]
fn row_binding_checks_direct_inputs_outside_the_class_parser_range() {
    if inuit_inaug::layout().is_none() {
        return;
    }
    let cell = |start, span| Area { col: Lines { start, span }, row: Lines { start: -3, span: 1 } };
    for left in [AUTO + 1, -65536, -1, 17, i32::MAX - 65] {
        let mut input = [cell(AUTO, 65), cell(0, 1)];
        assert_eq!(place_rows(&mut input, left), Some(true));
        assert_eq!(input[0].col.start, if left == -1 { 1 } else { left });
    }
    for invalid in [cell(AUTO, 0), cell(AUTO, -1), cell(i32::MAX, 1)] {
        let mut input = [cell(AUTO, 1), invalid];
        let original = input;
        assert_eq!(place_rows(&mut input, -3), Some(false));
        assert!(input == original);
    }
    let mut input = [cell(AUTO, 65), cell(AUTO, 1)];
    assert_eq!(place_rows(&mut input, AUTO), Some(false));
    assert_eq!(place_rows(&mut input, i32::MAX - 65), Some(false));
    assert_eq!(input.map(|a| a.col.start), [i32::MAX - 65, AUTO]);
}

#[test]
fn row_search_declines_before_writing_any_column() {
    let cell = |span, start| Area {
        col: Lines { start: AUTO, span }, row: Lines { start, span: 1 },
    };
    for last in [cell(1, 1), cell(4, 0)] {
        let mut areas = [cell(1, 0), cell(2, 0), cell(3, 0), last];
        let original = areas;
        assert_eq!(place_rows(&mut areas, 0), None);
        assert!(areas == original);
        place_general(&mut areas, 0, 0).unwrap();
        assert_eq!(areas.map(|a| a.col.start), [0, 1, 3, if last.row.start == 0 { 6 } else { 0 }]);
    }
}

#[test]
fn uniform_flow_matches_the_occupancy_pass() {
    if inuit_inaug::layout().is_none() {
        return;
    }
    for count in [1, 2, 5, 12, 13, 200] {
        for span in [1, 2, 3, 17, 65535] {
            let cell = Area { col: Lines { start: AUTO, span }, row: Lines { start: AUTO, span: 1 } };
            for cols in [0, 1, 5, 12, 65535] {
                for rows in [0, 2, 256] {
                    let mut actual = vec![cell; count];
                    let mut expected = actual.clone();
                    let bounds = place_rust(&mut expected, cols, rows).unwrap();
                    let plan = inuit_inaug::grid_flow_of(count, span, cols, rows).unwrap();
                    assert_eq!(plan, ((bounds.col.span / span) as usize, bounds.col.span, bounds.row.span));
                    assert!(place(&mut actual, cols, rows).unwrap() == bounds);
                    assert!(actual == expected, "{count} cells spanning {span} in {cols} by {rows}");
                }
            }
        }
    }
}

#[test]
fn span_order_matches_length_then_source_on_both_axes() {
    let areas: Vec<_> = (0..4096).map(|i| Area {
        col: Lines { start: -i, span: 2 + (i * 73) % 101 },
        row: Lines { start: i, span: i32::MAX - (i * 31) % 127 },
    }).collect();
    for rows in [false, true] {
        for count in [0, 1, 2, 3, 31, 32, 33, 255, 2048] {
            let mut indices: Vec<u32> = (0..count).rev().map(|i| i * 2 + 1).collect();
            let mut expected = indices.clone();
            expected.sort_by_key(|&i| {
                let a = areas[i as usize];
                (if rows { a.row.span } else { a.col.span }, i)
            });
            for reverse in [false, false, true] {
                if reverse { indices.reverse(); }
                inuit_inaug::grid_cells::sort_spans(&areas, &mut indices, rows);
                assert_eq!(indices, expected);
            }
        }
    }
}

#[test]
fn grid_checkpoints_match_each_rounded_step() {
    if inuit_inaug::layout().is_none() { return; }
    for count in [1024usize, 1025, 65535] {
        let slots = count.div_ceil(BLOCK);
        let mut tracks = vec![AUTO_TRACK; slots + 2];
        for step in [0., f32::from_bits(1), f32::from_bits(0x3f804000), 0.1, f32::MAX] {
            let end = checkpoints(&mut tracks[1..=slots], count, step, 0.).unwrap();
            let mut offset = 0f32;
            for i in 0..count {
                if i % BLOCK == 0 {
                    let t = tracks[1 + i / BLOCK];
                    assert_eq!((t.size.to_bits(), t.weight.to_bits()), (step.to_bits(), offset.to_bits()));
                }
                offset += step;
            }
            assert_eq!(end.to_bits(), offset.to_bits());
            for guard in [tracks[0], tracks[slots + 1]] {
                assert_eq!((guard.size, guard.weight), (0., -1.));
            }
        }
    }
}

#[test]
fn grid_runs_match_each_rounded_step_from_nonzero_offsets() {
    for count in [1023, 1024, 1025, 65536, 98303] {
        for start in [0., f32::from_bits(1), 1., f32::from_bits(0x3f800001), 127.75, f32::MAX] {
            for step in [0., f32::from_bits(1), f32::EPSILON / 2., 1.5 * f32::EPSILON, 0.1, f32::MAX] {
                let expected = (0..count).fold(start, |x, _| x + step);
                assert_eq!(advance(start, step, count).to_bits(), expected.to_bits());
                if inuit_inaug::layout().is_some() {
                    assert_eq!(inuit_inaug::grid_cells::advance(start, step, count), Some(expected));
                }
            }
        }
    }
}

#[test]
fn grid_single_track() {
    space_cases::singles(|size, weight, request, expected| {
        let mut items = [Track { size, weight }];
        let mut tracks = Tracks { items: &mut items, cuts: &[], uniform: 0, start: -1, gap: 3.5 };
        tracks.contribute(Lines { start: -1, span: 1 }, request, Pass::Single { prepare_auto: false });
        assert_eq!(items[0].size.to_bits(), expected.to_bits(), "{size}, {weight}, {request}");
    });
}

#[test]
fn grid_contribution_matches_rust() {
    space_cases::contributions(|values, fractions, autos, expected| {
        let rust = grid_contribution(values, fractions, autos);
        assert_eq!(rust.to_bits(), expected.to_bits());
        if inuit_inaug::layout().is_some() {
            let actual = inuit_inaug::grid_contribution_of(values, fractions, autos).unwrap();
            assert_eq!(actual.to_bits(), rust.to_bits(), "{values:?}, fractions {fractions}, autos {autos}");
        }
    });
}

#[test]
fn grid_space_matches_rust() {
    if inuit_inaug::layout().is_none() {
        return;
    }
    space_cases::cases(|totals, fixed, limit, minimum, wrap| {
        let bits = |(spare, shrink, extra): (f32, Option<f32>, f32)| {
            (spare.to_bits(), shrink.map(f32::to_bits), extra.to_bits())
        };
        let actual = inuit_inaug::grid_space_of(totals, fixed, limit, minimum, wrap).unwrap();
        assert_eq!(bits(actual), bits(grid_space(totals, fixed, limit, minimum, wrap)),
            "{totals:?}, fixed {fixed:?}, limit {limit:?}, minimum {minimum}, wrap {wrap}");
    });
}
