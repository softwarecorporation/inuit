//! The cases on which the placing of a picture and the rings of a border in
//! Inauguration are compared with the Rust: `place`, `ring_count` and `even`.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-fit.rs` in this crate, which calls the library on this Mac, and
//! `inauguration-fit-guest.rs` in `inuit-abi`, which runs the code the compiler
//! writes for the guest. The Rust is the measure.
//!
//! A length comes as the bits of a number of 32 bits and a rectangle as four of
//! them. The numbers are twenty-eight at the edges and patterns of bits from a
//! fixed seed. The Rust does not say which of a positive and a negative zero
//! `max` and `min` give, so a picture is not compared when two zeros of
//! different signs meet in one.

use inuit_core::math::Rect;
use inuit_core::tree::Fit;
use inuit_scene::{even, place, ring_count};

/// One call.
#[derive(Clone, Debug)]
pub enum Ask {
    Dash([f32; 12]),
    /// Four widths of a border.
    Even([u32; 4]),
    /// Four widths of a border.
    Rings([u32; 4]),
    /// The way of placing, the box, the size of the picture, the clip, the page
    /// and the radius.
    Place(u8, [u32; 4], u32, u32, [u32; 4], u32, u32),
}

fn rect(words: [u32; 4]) -> Rect {
    let [x, y, w, h] = words.map(f32::from_bits);
    Rect { x, y, w, h }
}

fn way(fit: u8) -> Fit {
    match fit {
        1 => Fit::Cover,
        2 => Fit::Contain,
        _ => Fit::Fill,
    }
}

/// What the Rust gives for one call, as words.
pub fn answer(ask: &Ask) -> Vec<u64> {
    match ask {
        Ask::Dash(spec) => {
            let mut pixels = [0; 16];
            assert!(inuit_scene::dash_strip(*spec, 8, &mut pixels));
            pixels.map(u64::from).to_vec()
        }
        Ask::Even(sides) => vec![u64::from(even(sides.map(f32::from_bits)))],
        Ask::Rings(sides) => vec![ring_count(sides.map(f32::from_bits)) as u64],
        Ask::Place(fit, box_words, width, height, clip, page, radius) => {
            let record = place(way(*fit), rect(*box_words), f32::from_bits(*width), f32::from_bits(*height), clip.map(f32::from_bits), *page, f32::from_bits(*radius));
            let words = [
                record.op, record.color, record.rect[0].to_bits(), record.rect[1].to_bits(), record.rect[2].to_bits(), record.rect[3].to_bits(),
                record.clip[0].to_bits(), record.clip[1].to_bits(), record.clip[2].to_bits(), record.clip[3].to_bits(),
                record.detail[0].to_bits(), record.detail[1].to_bits(), record.detail[2].to_bits(), record.detail[3].to_bits(),
                record.extra, record.border.to_bits(),
            ];
            words.iter().map(|word| u64::from(*word)).collect()
        }
    }
}

/// The numbers at the edges.
const EDGES: [u32; 28] = [
    0x0000_0000, 0x8000_0000, 0x3f80_0000, 0xbf80_0000, 0x3f00_0000, 0xbf00_0000, 0x4020_0000, 0xc020_0000, 0x3dcc_cccd,
    0x3eff_ffff, 0x4b00_0000, 0x4b80_0000, 0x0000_0001, 0x8000_0001, 0x0080_0000, 0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000,
    0xff80_0000, 0x7fc0_0000, 0xffc0_0000, 0x42c8_8000, 0xc2c6_0000, 0x4eff_ffff, 0x4f00_0000, 0xcf00_0000, 0xcf00_0001,
    0x4b7f_ffff,
];

/// True when the two numbers are a zero of each sign.
fn mixed_zeroes(a: f32, b: f32) -> bool {
    a == 0.0 && b == 0.0 && a.is_sign_negative() != b.is_sign_negative()
}

/// True when the Rust does not say which zero a call gives.
fn undecided(fit: u8, rect_words: [u32; 4], width: u32, height: u32, radius: u32) -> bool {
    let rect = rect(rect_words);
    let (width, height, radius) = (f32::from_bits(width), f32::from_bits(height), f32::from_bits(radius));
    let across = rect.w / width;
    let down = rect.h / height;
    let (into_width, into_height) = match way(fit) {
        Fit::Fill => (rect.w, rect.h),
        Fit::Cover => (rect.w, rect.h),
        Fit::Contain => (width * across.min(down), height * across.min(down)),
    };
    let half = into_width.min(into_height) / 2.0;
    radius.min(half) == 0.0 && radius.min(half).is_sign_negative()
        || mixed_zeroes(across, down) && fit != 0
        || mixed_zeroes(radius, half)
        || mixed_zeroes(into_width, into_height) && !(into_width.is_nan() || into_height.is_nan())
}

/// A xorshift64 generator. Every run starts from the same seed.
struct Gen(u64);

impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Gives the cases to `visit` and says how many it gave. When `every` is above
/// 1, it gives one case in `every` of those drawn from the seed, and every
/// other case.
pub fn for_each(every: usize, mut visit: impl FnMut(&Ask)) -> usize {
    let mut random = Gen(0x517c_c1b7_2722_0a95);
    // The first sample is three widths before the start of the top edge.
    visit(&Ask::Dash([-0.875, -0.5, 10., 12., 0.125, 0., 0., 0., 0., 0., 0., 0.]));
    // The rounded distance must be f32 before subtracting from a large radius.
    visit(&Ask::Dash([374.7389, 5.962721, 5768.1265, 1794.2914, 4.571751, 2.2858756, 4.571751, 4.571751,
                      458.56238, 458.56238, 458.56238, 458.56238]));
    // Mirrored corners share distances but not their clockwise phase.
    visit(&Ask::Dash([0., 7.5, 8., 9.5, 1.25, 1.25, 1.25, 1.25, 2.5, 2.5, 2.5, 2.5]));
    let mut given = 3;
    for w in [8., 9., 10., 13.25, 22., 93.5] {
        for x in [-0.875, -0.25, 0., w * 0.5 - 4., w - 8.] {
            for y in [-0.75, 0., 1.25, 3., 5., 7., 9., 10.] {
                for d in [0., 1e-30, 0.125, 0.75, 1., 1.25, 2., 3.5] {
                    for spec in [[x,y,w,12.,d,d,d,d,0.,0.,0.,0.], [x,y,w,12.,d,d,d,d,4.,4.,4.,4.],
                                 [x,y,w,12.,d,0.,1.5,2.25,0.,3.75,1.,2.5]] {
                        visit(&Ask::Dash(spec));
                        given += 1;
                    }
                }
            }
        }
    }
    for a in EDGES {
        for b in EDGES {
            for sides in [[a, b, b, a], [a, a, b, b], [a, b, a, b]] {
                visit(&Ask::Even(sides));
                visit(&Ask::Rings(sides));
                given += 2;
            }
        }
    }
    // Boxes on a small set of corners and sizes, pictures of as many, clips and
    // radii.
    let corners = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0x42a2_0000];
    let sizes = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0x3f00_0000, 0x4280_0000, 0xbf80_0000];
    let lengths = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0x3f00_0000, 0x4280_0000, 0x40e0_0000, 0x7f80_0000, 0x7fc0_0000, 0x0000_0001];
    let radii = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0x4080_0000, 0x7f80_0000, 0x7fc0_0000];
    for x in corners {
        for y in corners {
            for w in sizes {
                for h in sizes {
                    let rect_words = [x, y, w, h];
                    for width in lengths {
                        for height in lengths {
                            for radius in radii {
                                // So many pictures would make a long file: one in
                                // `every` is given.
                                if random.below(every as u64) != 0 {
                                    continue;
                                }
                                for fit in 0..=2u8 {
                                    if undecided(fit, rect_words, width, height, radius) {
                                        continue;
                                    }
                                    visit(&Ask::Place(fit, rect_words, width, height, [0, 0, 0x4280_0000, 0x4280_0000], 3, radius));
                                    given += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    for seen in 0..400_000u64 {
        if seen % every as u64 != 0 {
            random.next();
            continue;
        }
        let pattern = |random: &mut Gen| if random.below(3) == 0 { EDGES[random.below(28) as usize] } else { random.next() as u32 };
        let rect_words = [pattern(&mut random), pattern(&mut random), pattern(&mut random), pattern(&mut random)];
        let width = pattern(&mut random);
        let height = pattern(&mut random);
        let radius = pattern(&mut random);
        for fit in 0..=2u8 {
            if undecided(fit, rect_words, width, height, radius) {
                continue;
            }
            let clip = [pattern(&mut random), pattern(&mut random), pattern(&mut random), pattern(&mut random)];
            visit(&Ask::Place(fit, rect_words, width, height, clip, random.next() as u32, radius));
            given += 1;
        }
    }
    given
}
