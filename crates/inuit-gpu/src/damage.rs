use inuit_scene::{DrawRecord, op};
use objc2_metal::MTLScissorRect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Region {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Region {
    pub(super) fn screen(width: u32, height: u32) -> Self {
        Self {
            left: 0,
            top: 0,
            right: width as usize,
            bottom: height as usize,
        }
    }

    pub(super) fn scissor(self) -> MTLScissorRect {
        MTLScissorRect {
            x: self.left,
            y: self.top,
            width: self.right - self.left,
            height: self.bottom - self.top,
        }
    }

    // Match the half-pixel expansion in inuit_vertex and round outwards.
    fn intersection(self, record: &DrawRecord) -> Option<Self> {
        let [x, y, w, h] = record.rect;
        let [cx, cy, cw, ch] = record.clip;
        let pad = if matches!(record.operation(), op::RECT | op::EFFECT) { 0.5 } else { 0.0 };
        let left = self.left.max((x - pad).max(cx) as usize);
        let top = self.top.max((y - pad).max(cy) as usize);
        let right = self.right.min((x + w + pad).min(cx + cw).ceil() as usize);
        let bottom = self.bottom.min((y + h + pad).min(cy + ch).ceil() as usize);
        (left < right && top < bottom).then_some(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    pub(super) fn meets(self, record: &DrawRecord) -> bool {
        self.intersection(record).is_some()
    }
}

/// None means a full pass. An empty list needs no pass at all.
pub(super) fn changes(
    old: &[DrawRecord],
    new: &[DrawRecord],
    screen: Region,
) -> Option<Vec<Region>> {
    let (mut old, before) = inuit_scene::split_effects(old);
    let (mut new, after) = inuit_scene::split_effects(new);
    if !inuit_scene::same_effects(before, after) {
        return None;
    }
    // An inserted or removed caret need not invalidate the following rows.
    while !old.is_empty() && old.last() == new.last() {
        old = &old[..old.len() - 1];
        new = &new[..new.len() - 1];
    }
    let mut regions: Vec<Region> = Vec::new();
    for i in 0..old.len().max(new.len()) {
        if old.get(i) == new.get(i) {
            continue;
        }
        for record in [old.get(i), new.get(i)].into_iter().flatten() {
            if !matches!(record.operation(), op::RECT | op::BLIT | op::IMAGE | op::EFFECT)
                || !record
                    .rect
                    .iter()
                    .chain(&record.clip)
                    .all(|v| v.is_finite())
                || record.rect[2] < 0.0
                || record.rect[3] < 0.0
            {
                return None;
            }
            let Some(region) = screen.intersection(record) else {
                continue;
            };
            if regions.contains(&region) {
                continue;
            }
            // Bound the number of scans of the scene. Each scissor is cleared
            // before replay, so even overlapping changes blend exactly once.
            if region == screen || regions.len() == 16 {
                return None;
            }
            regions.push(region);
        }
    }
    Some(regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_clip_keeps_edge_damage_until_the_table_changes() {
        let screen = Region::screen(100, 100);
        let bounds = [0., 0., 100., 100.];
        let clip = DrawRecord::rounded_clip(bounds, [8.; 4], 0);
        let mut draw = DrawRecord::fill([20., 20., 4., 4.], bounds, 255);
        draw.op |= 1 << 8;
        let before = [draw, clip];
        draw.color = 0xffff_ffff;
        let regions = changes(&before, &[draw, clip], screen).unwrap();
        assert_eq!(regions[0].scissor().width, 6);
        let changed = DrawRecord::rounded_clip(bounds, [12.; 4], 0);
        assert_eq!(changes(&before, &[before[0], changed], screen), None);
    }

    #[test]
    fn moving_or_removing_a_caret_skips_the_row_between_positions() {
        let screen = Region::screen(100, 100);
        let caret = DrawRecord {
            op: op::RECT,
            rect: [2.75, 3., 1., 10.],
            clip: [0., 0., 100., 100.],
            color: 255,
            detail: [0.; 4],
            extra: 0,
            border: 0.,
        };
        let row = DrawRecord {
            rect: [0., 40., 100., 12.],
            ..caret
        };
        let moved = DrawRecord {
            rect: [70., 75., 1., 10.],
            ..caret
        };
        let before = [caret, row];
        let regions = changes(&before, &[moved, row], screen).unwrap();
        assert_eq!(regions.len(), 2);
        assert!(regions.iter().all(|r| !r.meets(&row)));
        assert_eq!(regions[0].right, 5);
        assert_eq!(changes(&before, &[row], screen).unwrap(), &regions[..1]);
        assert!(changes(&before, &before, screen).unwrap().is_empty());
    }
}
