//! The cases on which the removal of the draws that a later solid rectangle
//! hides, in Inauguration, is compared with the Rust.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-hidden.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-hidden-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure: `compact` in
//! `inuit_scene` gives what every record and every start must be after the call.
//!
//! Each case is a list of records and the places where the runs of one node
//! begin, drawn from a fixed seed. Half of the lists are shaped like a screen:
//! small draws with large solid covers among them, or rows stacked one over
//! another. There a later record often hides what was drawn before it, so that
//! whole runs disappear and a run keeps records that were hidden. The other
//! lists take their numbers from a small grid of whole pixels and from the
//! edges of what a solid rectangle may have: zero of both signs, a half, the
//! largest distance from the origin that still hides, one more than it, the
//! smallest and the largest numbers, the two infinities and numbers that are
//! not numbers. A record may also draw something that is no rectangle, glyph or
//! picture, and may carry the mark of a hidden draw from the start.

use inuit_scene::DrawRecord;

/// One call: the records that were drawn, in the order they are drawn in, and
/// the place where each run begins.
#[derive(Clone, Debug)]
pub struct Case {
    pub records: Vec<DrawRecord>,
    /// Where each run of records begins: the records that one node drew.
    pub starts: Vec<usize>,
}

/// What the Rust gives for one call: how many records are left, every record
/// after the call, and every start after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub count: usize,
    pub records: Vec<DrawRecord>,
    pub starts: Vec<usize>,
}

/// What the Rust gives for a case.
pub fn answer(case: &Case) -> Kept {
    let mut records = case.records.clone();
    let mut starts = case.starts.clone();
    let count = inuit_scene::compact(&mut records, &mut starts);
    Kept { count, records, starts }
}

/// The rectangle of the screen in the cases.
const SCREEN: [f32; 4] = [0.0, 0.0, 64.0, 48.0];

/// Corners on a small grid of whole pixels.
const CORNERS: [f32; 9] = [-1.0, -0.0, 0.0, 1.0, 2.0, 3.0, 5.0, 8.0, 13.0];

/// Sizes on the same grid, with an empty rectangle.
const SIZES: [f32; 8] = [0.0, -0.0, 1.0, 2.0, 3.0, 5.0, 8.0, 16.0];

/// Numbers at the edges of what a solid rectangle may have, and others.
const EDGES: [f32; 22] = [
    -0.0,
    -1.0,
    0.5,
    1.5,
    63.0,
    64.0,
    65.0,
    0.1,
    1e-7,
    1_048_576.0,
    -1_048_576.0,
    1_048_577.0,
    -1_048_577.0,
    2_097_152.0,
    16_777_216.0,
    -16_777_216.0,
    f32::MIN,
    f32::MAX,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NAN,
    -f32::NAN,
];

/// What a record draws: a rectangle, a glyph and a picture, and other words.
const OPS: [u32; 13] = [1, 1, 1, 1, 2, 2, 3, 0, 4, 7, 0x8000_0001, 0x8000_0002, u32::MAX];

/// Colours, most of them opaque.
const COLORS: [u32; 8] = [0x1234_56ff, 0x1234_56ff, 0xff, 0x0102_03ff, 0xffff_ffff, 0x1234_56fe, 0, 0x7f7f_7f00];

/// A source of numbers from a fixed seed.
struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number from 0 to `n` minus 1.
    fn any(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn pick<'a, T>(&mut self, pool: &'a [T]) -> &'a T {
        &pool[self.any(pool.len() as u64) as usize]
    }

    /// One place: on the grid, or at the edges one time in four when `near` is
    /// set.
    fn place(&mut self, near: bool) -> f32 {
        if near && self.any(4) != 0 {
            *self.pick(&CORNERS)
        } else {
            *self.pick(&EDGES)
        }
    }

    /// A rectangle. A size comes three times in four from the grid, so that a
    /// rectangle can still be solid, and otherwise from the edges.
    fn rect(&mut self, near: bool) -> [f32; 4] {
        let size = |seed: &mut Seed| {
            if seed.any(4) != 0 {
                *seed.pick(&SIZES)
            } else {
                *seed.pick(&EDGES)
            }
        };
        [self.place(near), self.place(near), size(self), size(self)]
    }

    /// One record with numbers from anywhere.
    fn record(&mut self, near: bool) -> DrawRecord {
        let mut record = DrawRecord {
            op: *self.pick(&OPS),
            color: *self.pick(&COLORS),
            rect: self.rect(near),
            clip: if self.any(3) == 0 { SCREEN } else { self.rect(near) },
            detail: [0.0; 4],
            extra: self.any(5) as u32 * 0x0102_0304,
            border: 0.0,
        };
        if self.any(6) == 0 {
            record.detail = [*self.pick(&EDGES); 4];
        } else if self.any(5) == 0 {
            record.detail[self.any(4) as usize] = *self.pick(&EDGES);
        }
        if self.any(4) == 0 {
            record.border = *self.pick(&EDGES);
        }
        record
    }

    /// A large solid rectangle over the screen. Two times in eight it differs
    /// from a cover in one way, which keeps what lies under it.
    fn cover(&mut self) -> DrawRecord {
        let mut record = DrawRecord {
            op: 1,
            color: 0x1234_56ff,
            rect: SCREEN,
            clip: SCREEN,
            detail: [0.0; 4],
            extra: 0,
            border: 0.0,
        };
        match self.any(8) {
            0 => record.color = 0x1234_56fe,
            1 => record.border = 1.0,
            2 => record.detail = [4.0; 4],
            3 => record.rect[2] += 0.5,
            4 => record.rect = [8.0 * self.any(3) as f32, 8.0 * self.any(3) as f32, 16.0 + 16.0 * self.any(3) as f32, 16.0 + 16.0 * self.any(2) as f32],
            5 => record.clip = [4.0, 4.0, 56.0, 40.0],
            _ => {}
        }
        record
    }

    /// A small draw on the screen: a rectangle, a glyph or a picture, and one
    /// time in ten something that draws nothing.
    fn small(&mut self) -> DrawRecord {
        let place = |seed: &mut Seed| 4.0 * seed.any(11) as f32;
        let size = |seed: &mut Seed| 4.0 + 4.0 * seed.any(3) as f32;
        let op = [1, 2, 2, 3, 0][self.any(5) as usize];
        DrawRecord {
            op,
            color: *self.pick(&COLORS),
            rect: [place(self), place(self), size(self), size(self)],
            clip: SCREEN,
            detail: [0.0; 4],
            extra: self.any(3) as u32,
            border: 0.0,
        }
    }

    /// A row across the screen: eight or sixteen pixels high, whose top is at
    /// `top`.
    fn row(&mut self, top: f32) -> DrawRecord {
        let op = [1, 1, 1, 2][self.any(4) as usize];
        DrawRecord {
            op,
            color: 0x1234_56ff,
            rect: [0.0, top, 64.0, 8.0 + 8.0 * self.any(2) as f32],
            clip: SCREEN,
            detail: [0.0; 4],
            extra: 0,
            border: 0.0,
        }
    }

    /// A list shaped like a screen: small draws under large solid covers, rows
    /// stacked one over another, or records from anywhere.
    fn list(&mut self, long: bool) -> Vec<DrawRecord> {
        let count = |seed: &mut Seed| if long { 10 + seed.any(31) } else { seed.any(10) } as usize;
        match self.any(10) {
            // Small draws with covers among them, and a cover after them three
            // times in four.
            0..=4 => {
                let mut records = Vec::new();
                while records.len() < count(self) {
                    if self.any(4) == 0 {
                        records.push(self.cover());
                    } else {
                        records.push(self.small());
                    }
                }
                if self.any(4) != 0 {
                    records.push(self.cover());
                }
                records
            }
            // Rows whose tops go down, which the next ones hide, or up.
            5..=7 => {
                let down = self.any(2) == 0;
                let mut top = 40.0 + 8.0 * self.any(3) as f32;
                let mut records = Vec::new();
                while records.len() < count(self) {
                    records.push(self.row(top));
                    if self.any(3) == 0 {
                        records.push(self.small());
                    }
                    top += if down { -8.0 } else { 8.0 };
                    if !(0.0..=48.0).contains(&top) {
                        top = 8.0 * self.any(6) as f32;
                    }
                }
                records
            }
            _ => {
                let near = self.any(5) != 0;
                (0..count(self)).map(|_| self.record(near)).collect()
            }
        }
    }

    /// Where the runs begin: none, as `build` gives; one for each record; or a
    /// few of different lengths, some of them empty, which may begin after the
    /// first record.
    fn starts(&mut self, count: usize) -> Vec<usize> {
        let width = count as u64;
        match self.any(4) {
            0 => vec![],
            1 => (0..count).collect(),
            _ => {
                let first = if self.any(8) == 0 { self.any(width + 1) } else { 0 };
                let mut starts = vec![first];
                while starts.last().copied().unwrap_or(0) < width && starts.len() < 7 {
                    let next = starts.last().copied().unwrap_or(0) + self.any(4);
                    starts.push(next.min(width));
                }
                starts.iter().map(|&at| at as usize).collect()
            }
        }
    }
}

/// Gives the cases to `visit` and says how many it gave. When `every` is above
/// 1, it gives one case in `every` of those drawn from the seed.
pub fn for_each(every: usize, mut visit: impl FnMut(&Case)) -> usize {
    let mut seed = Seed(0x517c_c1b7_2722_0a95);
    let mut cases = 0;
    // A clipped group on either side of the last cover must prevent all
    // compaction, even when the first two draws alone would collapse.
    let fill = DrawRecord::fill(SCREEN, SCREEN, 0x1234_56ff);
    let group = DrawRecord { op: inuit_scene::op::BEGIN | (1 << 8), color: 1, border: 0.5, ..fill };
    let glyph = DrawRecord { op: inuit_scene::op::BLIT, ..fill };
    // A glyph touching both ends of the shared strip disappears. One pixel
    // beyond either end remains visible on the shorter side of the seam.
    for (a, b, strip, axis) in [
        ([0., 3., 21., 40.], [21., 9., 43., 39.], [0., 9., 64., 34.], 1),
        ([7., 17., 57., 31.], [0., 0., 52., 17.], [7., 0., 45., 48.], 0),
    ] {
        let mut before = strip;
        before[axis] -= 1.;
        let mut after = strip;
        after[axis + 2] += 1.;
        let mut records = [before, strip, after].map(|rect| DrawRecord { rect, ..glyph }).to_vec();
        records.extend([a, b].map(|rect| DrawRecord { rect, ..fill }));
        let case = Case { records, starts: vec![0, 3, 4] };
        let kept = answer(&case);
        assert_eq!(kept.count, 4);
        assert_eq!(kept.records[0], case.records[0]);
        assert_eq!(kept.records[1..4], case.records[2..]);
        assert_eq!(kept.starts, [0, 2, 3]);
        visit(&case);
        cases += 1;
    }
    // Neither half alone hides the glyph. The trailing glyph is above both.
    for (a, b) in [([0., 0., 21., 48.], [21., 0., 43., 48.]), ([0., 17., 64., 31.], [0., 0., 64., 17.])] {
        let first = DrawRecord { rect: a, ..fill };
        let second = DrawRecord { rect: b, color: 0xaabbccff, ..fill };
        for (cover, count) in [
            (second, 3),
            (DrawRecord { color: 0xaabbccfe, ..second }, 4),
            (DrawRecord { clip: [0., 0., 63., 48.], ..second }, 4),
            (DrawRecord { detail: [1.; 4], ..second }, 4),
        ] {
            let case = Case { records: vec![glyph, first, cover, glyph], starts: vec![0, 1, 2, 3] };
            let kept = answer(&case);
            assert_eq!(kept.count, count);
            assert_eq!(&kept.records[..count], &case.records[4 - count..]);
            assert_eq!(kept.starts, [0, count - 3, count - 2, count - 1]);
            visit(&case);
            cases += 1;
        }
    }
    for records in [
        vec![fill, group, fill, DrawRecord::end(), glyph],
        vec![fill, fill, group, glyph, DrawRecord::end()],
    ] {
        let case = Case { records, starts: vec![0, 1, 2] };
        let kept = answer(&case);
        assert_eq!(kept.count, case.records.len());
        assert_eq!(kept.records, case.records);
        assert_eq!(kept.starts, case.starts);
        visit(&case);
        cases += 1;
    }
    for long in [false, true] {
        let drawn = if long { 12_000 } else { 150_000 };
        for seen in 0..drawn {
            if seen % every != 0 {
                seed.next();
                continue;
            }
            let records = seed.list(long);
            let starts = seed.starts(records.len());
            visit(&Case { records, starts });
            cases += 1;
        }
    }
    cases
}
