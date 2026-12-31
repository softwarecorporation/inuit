//! The cases on which the small helpers of the layout in Inauguration are
//! compared with the Rust: `fixed`, `sized`, `along`, `across`, `width_of`,
//! `height_of`, `limit_of`, `gaps` and `clipped`, and the reader of a gap and
//! the gaps, justification and cross-axis constraints of a stack.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-layout.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-layout-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure.
//!
//! A size comes as 0 for one the content decides, 1 for a number of points, 2
//! for all the room and 3 for the size of the content. A constraint comes as 0
//! for a size the caller fixed, 1 for the most the caller lets a node take and
//! 2 for the size of the content. An axis comes as 0 for a column and 1 for a
//! row. A length comes as the bits of a number of 32 bits.
//!
//! The numbers are twenty-eight at the edges, two and four at a time, and
//! patterns of bits from a fixed seed. The Rust does not say which of a positive
//! and a negative zero `max` and `min` give. A size limited by the other zero
//! keeps the negative zero on both paths. A constraint at negative zero
//! is not compared, and two rectangles are not compared when zeros of different
//! signs meet at one of their edges.

use inuit_core::json::Json;
use inuit_core::math::Rect;
use inuit_core::tree::{Axis, Size};
use inuit_layout::{Constraint, across, along, clipped, fixed, gap_points, height_of, limit_of, sized, stack_gaps, width_of};

/// One call.
#[derive(Clone, Debug)]
pub enum Ask {
    /// The kind of a size and, for points, the bits of the number.
    Fixed(u8, u32),
    /// The size a node names, a size the caller fixed, a limit and the size of
    /// the content.
    Sized(u8, u32, Option<u32>, Option<u32>, u32),
    /// Two sizes and an axis.
    Along(u32, u32, u8),
    /// Two sizes and an axis.
    Across(u32, u32, u8),
    /// An axis and two constraints, each a kind and the bits of a number.
    WidthOf(u8, u8, u32, u8, u32),
    /// An axis and two constraints, each a kind and the bits of a number.
    HeightOf(u8, u8, u32, u8, u32),
    /// The kind of a constraint and the bits of a number.
    LimitOf(u8, u32),
    /// How many children.
    Gaps(u64),
    /// A clip, which may be absent, and the rectangle of a node.
    Clipped(Option<[u32; 4]>, [u32; 4]),
    /// The token of a class that names a gap.
    Gap(String),
    /// The classes of a node, its spacing and the scale of the screen.
    Stack(Stack),
    /// Pen position, inner width, left and right padding, and caret thickness.
    Caret([f32; 5]),
    /// Active row, anchor, preedit endpoints, line height and visible height.
    Rows([f32; 6]),
    Origin(f32, f32, u8, bool, bool),
    /// Main-axis room, used length, minimum gap, child count and justify mode.
    Justify(f32, f32, f32, usize, u8),
    Balance(f32, f32, f32, usize),
    Extent(f32, f32, usize),
    CrossExtent((f32, f32), bool, f32, f32),
    MainExtent((f32, f32), bool, f32, f32),
    Advance((f32, f32), bool, f32, f32, f32, f32),
    Outer(bool, Option<f32>, f32),
    /// Content length, inner viewport length and requested scroll offset.
    Scroll([f32; 3]),
    Inset([f32; 4], [f32; 4]),
    BoxSize([f32; 6]),
    /// Optional fixed size, optional limit, minimum, maximum and axis inset.
    StackBounds(Option<f32>, Option<f32>, f32, f32, f32),
    /// Bound from stack sizing, row minimum and maximum, horizontal inset.
    WrapRoom(Option<f32>, f32, f32, f32),
    Overflows(f32, f32),
    InnerRoom(f32, f32),
    ChildRoom(f32, f32, f32, usize, f32, bool, bool, bool),
    /// Child size, stretch alignment, fixed room, limit and cross-axis margins.
    Cross(u8, u32, bool, Option<f32>, Option<f32>, f32),
    Align((f32, f32), bool, f32, f32, f32, u8),
}

/// The classes of a node, its spacing and the scale of the screen, as the bits
/// of numbers.
#[derive(Clone, Debug)]
pub struct Stack {
    pub classes: Vec<String>,
    pub spacing: u32,
    pub scale: u32,
}

const AUTO: u8 = 0;
const POINTS: u8 = 1;
const FILL: u8 = 2;
const FIT: u8 = 3;
const FIXED: u8 = 0;
const AT_MOST: u8 = 1;
const CONTENT: u8 = 2;
const COLUMN: u8 = 0;
const ROW: u8 = 1;

fn size(kind: u8, bits: u32) -> Size {
    match kind {
        POINTS => Size::Points(f32::from_bits(bits)),
        FILL => Size::Fill,
        FIT => Size::Fit,
        _ => Size::Auto,
    }
}

fn constraint(kind: u8, bits: u32) -> Constraint {
    match kind {
        FIXED => Constraint::Fixed(f32::from_bits(bits)),
        AT_MOST => Constraint::AtMost(f32::from_bits(bits)),
        _ => Constraint::Content,
    }
}

fn axis(axis: u8) -> Axis {
    if axis == ROW { Axis::Row } else { Axis::Column }
}

fn rect(words: [u32; 4]) -> Rect {
    let [x, y, w, h] = words.map(f32::from_bits);
    Rect { x, y, w, h }
}

/// What the Rust gives for one call, as words.
pub fn answer(ask: &Ask) -> Vec<u64> {
    let bits = |value: f32| u64::from(value.to_bits());
    let rect_words = |rect: Rect| vec![bits(rect.x), bits(rect.y), bits(rect.w), bits(rect.h)];
    match ask {
        Ask::Fixed(kind, number) => fixed(size(*kind, *number)).map(bits).into_iter().collect(),
        // The native binding quiets the first NaN when neither length is a number.
        Ask::Sized(AUTO | POINTS, _, None, Some(limit), content)
            if f32::from_bits(*content).is_nan() && f32::from_bits(*limit).is_nan() => {
            vec![u64::from(*content | 0x0040_0000)]
        }
        Ask::Sized(kind, number, fixed_size, limit, content) => {
            vec![bits(sized(size(*kind, *number), fixed_size.map(f32::from_bits), limit.map(f32::from_bits), f32::from_bits(*content)))]
        }
        Ask::Along(first, second, direction) => vec![bits(along((f32::from_bits(*first), f32::from_bits(*second)), axis(*direction)))],
        Ask::Across(first, second, direction) => vec![bits(across((f32::from_bits(*first), f32::from_bits(*second)), axis(*direction)))],
        Ask::WidthOf(direction, main_kind, main, cross_kind, cross) | Ask::HeightOf(direction, main_kind, main, cross_kind, cross) => {
            let given = if matches!(ask, Ask::WidthOf(..)) {
                width_of(axis(*direction), constraint(*main_kind, *main), constraint(*cross_kind, *cross))
            } else {
                height_of(axis(*direction), constraint(*main_kind, *main), constraint(*cross_kind, *cross))
            };
            let (kind, number) = match given {
                Constraint::Fixed(value) => (FIXED, value),
                Constraint::AtMost(value) => (AT_MOST, value),
                Constraint::Content => (CONTENT, 0.0),
            };
            vec![u64::from(kind), bits(number)]
        }
        Ask::LimitOf(kind, number) => limit_of(constraint(*kind, *number)).map(bits).into_iter().collect(),
        Ask::Gaps(count) => vec![bits(inuit_layout::gaps(*count as usize))],
        Ask::Clipped(clip, rect_words_in) => {
            let clip = clip.map(rect);
            let rect_in = rect(*rect_words_in);
            rect_words(clipped(clip, rect_in).unwrap())
        }
        Ask::Gap(token) => gap_points(token).map(bits).into_iter().collect(),
        Ask::Stack(stack) => answer_stack(stack).iter().map(|word| u64::from(*word)).collect(),
        Ask::Caret([pen, width, left, padding, bar]) => {
            let right = (width + padding - bar).min(*width).max(0.);
            vec![bits(pen - pen.clamp(-left, right))]
        }
        Ask::Rows([caret, anchor, start, end, line, height]) => {
            let shift = [caret, anchor, start, end].into_iter()
                .map(|top| top + line - height).fold(0_f32, f32::max);
            vec![bits(shift.min(*caret))]
        }
        Ask::Origin(w, h, align, rtl, multiline) => {
            let column = if *rtl { 2 - align } else { *align };
            let x = [0., w.max(0.) / 2., w.max(0.)][column as usize];
            let y = if *multiline || column != 1 { 0. } else { h.max(0.) / 2. };
            vec![bits(x), bits(y)]
        }
        Ask::Balance(room, used, gap, count) => vec![bits(room - used - gap * inuit_layout::gaps(*count))],
        Ask::Extent(used, gap, count) => {
            let total = used + gap * inuit_layout::gaps(*count);
            vec![if total.is_nan() { 0x7fc0_0000 } else { bits(total) }]
        }
        Ask::Outer(fit, fixed, padded) => vec![bits(if *fit { *padded } else { fixed.unwrap_or(*padded) })],
        Ask::Advance((w, h), row, before, after, gap, cursor) => {
            let child = if *row { w } else { h };
            let step = child + before + after + gap;
            let next = cursor + step;
            vec![if next.is_nan() { 0x7fc0_0000 } else { bits(next) }]
        }
        Ask::MainExtent((w, h), row, margins, used) => {
            let child = if *row { w } else { h };
            let total = used + (child + margins);
            vec![if total.is_nan() { 0x7fc0_0000 } else { bits(total) }]
        }
        Ask::CrossExtent((w, h), row, margins, current) => {
            let child = if *row { h } else { w };
            vec![bits(current.max(child + margins).abs())]
        }
        Ask::Inset([t, r, b, l], [bt, br, bb, bl]) => vec![bits(t + bt), bits(r + br), bits(b + bb), bits(l + bl)],
        Ask::BoxSize([w, h, min_w, min_h, max_w, max_h]) => vec![
            bits(inuit_core::math::clamp(*w, *min_w, *max_w).max(0.).abs()),
            bits(inuit_core::math::clamp(*h, *min_h, *max_h).max(0.).abs()),
        ],
        Ask::StackBounds(fixed, limit, min, max, inset) => {
            let non_negative = |value: f32| if value > 0.0 { value } else { 0.0 };
            if let Some(value) = *fixed {
                let outer = inuit_core::math::clamp(value, *min, *max);
                vec![2, bits(outer), bits(non_negative(outer - *inset))]
            } else if let Some(value) = *limit {
                let outer = if value == 0.0 && *max == 0.0 {
                    f32::from_bits(value.to_bits() | max.to_bits())
                } else if value.is_nan() && max.is_nan() {
                    f32::from_bits(value.to_bits() | 0x0040_0000)
                } else {
                    value.min(*max)
                };
                vec![1, bits(outer), bits(non_negative(outer - *inset))]
            } else {
                vec![0]
            }
        }
        Ask::WrapRoom(limit, min, max, inset) => {
            let outer = limit.or_else(|| max.is_finite().then_some(*max));
            vec![outer.map_or(1 << 32, |w| bits((w.max(*min) - *inset).max(0.).abs()))]
        }
        Ask::Overflows(content, room) => vec![u64::from(*content > *room + 0.5)],
        Ask::InnerRoom(outer, inset) => vec![bits((outer - inset).max(0.).abs())],
        Ask::Scroll([content, room, request]) => {
            let limit = (content - room).max(0.);
            vec![bits(inuit_core::math::clamp(*request, 0., limit)), bits(limit)]
        }
        Ask::ChildRoom(room, used, gap, count, margins, wrap, shrink, fills) => {
            let width = match (wrap, shrink, fills) {
                (true, _, _) => (room - margins).max(0.),
                (_, true, false) => *room,
                _ => (room - used - gap * inuit_layout::gaps(*count)).max(0.),
            };
            vec![bits(width)]
        }
        Ask::Justify(room, used, gap, count, mode) => {
            // Keep the stack's Rust arithmetic independent of the native helper.
            let spaces = if *count > 1 { *count as f32 - 1.0 } else { 0.0 };
            let gap = if *mode == 3 && *count > 1 { ((room - used) / spaces).max(*gap) } else { *gap };
            let leftover = (room - used - gap * spaces).max(0.0);
            let cursor = match mode {
                1 => leftover / 2.0,
                2 => leftover,
                4 => (room - used - gap * spaces) / 2.0,
                _ => 0.0,
            };
            vec![bits(cursor), bits(gap)]
        }
        Ask::Align((width, height), row, room, near, far, mode) => {
            let child = if *row { height } else { width };
            vec![bits(match mode {
                0 => *near,
                1 => (room - child - near - far) / 2. + near,
                _ => room - child - far,
            })]
        }
        Ask::Cross(kind, number, stretch, fixed, limit, margins) => {
            // Placer::cross before the binding: only fill can turn a limit into fixed room.
            let room = |value: f32| bits((value - margins).max(0.0));
            let (kind, value) = match (size(*kind, *number), *stretch, *fixed) {
                (Size::Points(points), _, _) => (FIXED, bits(points)),
                (Size::Fill, _, _) => fixed.or(*limit).map_or((CONTENT, 0), |v| (FIXED, room(v))),
                (Size::Auto, true, Some(v)) => (FIXED, room(v)),
                (Size::Auto | Size::Fit, _, _) => limit.map_or((CONTENT, 0), |v| (AT_MOST, room(v))),
            };
            vec![u64::from(kind), value]
        }
    }
}

/// What the Rust gives for one stack: the gap across the main axis and the gap
/// along it, as the bits of numbers.
pub fn answer_stack(stack: &Stack) -> [u32; 2] {
    let classes: Vec<Json<'_>> = stack.classes.iter().map(|class| Json::Str(class)).collect();
    let mut scratch_bytes = vec![0; 4096];
    let mut scratch = inuit_core::scratch::Scratch::new(&mut scratch_bytes);
    let screen = inuit_core::read_view_ir(br#"{"version":7,"root":[{"kind":"stack","axis":"column"}]}"#, None, 1.0, &mut scratch).unwrap();
    let base = screen.nodes[0];
    let node = inuit_core::tree::Node { spacing: f32::from_bits(stack.spacing), classes: &classes, ..base };
    let (across, along) = stack_gaps(&node, f32::from_bits(stack.scale));
    [across.to_bits(), along.to_bits()]
}

/// The numbers at the edges.
pub const EDGES: [u32; 28] = [
    0x0000_0000, 0x8000_0000, 0x3f80_0000, 0xbf80_0000, 0x3f00_0000, 0xbf00_0000, 0x4020_0000, 0xc020_0000, 0x3dcc_cccd,
    0x3eff_ffff, 0x4b00_0000, 0x4b80_0000, 0x0000_0001, 0x8000_0001, 0x0080_0000, 0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000,
    0xff80_0000, 0x7fc0_0000, 0xffc0_0000, 0x42c8_8000, 0xc2c6_0000, 0x4eff_ffff, 0x4f00_0000, 0xcf00_0000, 0xcf00_0001,
    0x4b7f_ffff,
];

/// True when the two numbers are a zero of each sign.
fn mixed_zeroes(a: u32, b: u32) -> bool {
    a & 0x7fff_ffff == 0 && b & 0x7fff_ffff == 0 && a != b
}

/// The letters, digits and signs that the names of the classes use.
const ALPHABET: &[u8; 32] = b"abdefghilmnoprstuxy01234589-.[]+";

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
    let mut given = 0;
    let mut numbers = [0u32; 12];
    numbers.copy_from_slice(&[0, 0x8000_0000, 0x3f80_0000, 0x4000_0000, 0x3f00_0000, 0x3dcc_cccd, 0x4b80_0000, 0x0000_0001, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 0x3e4c_cccd]);
    // A size has four kinds and a constraint three; nothing else is compared.
    for kind in 0..4u8 {
        for number in EDGES {
            visit(&Ask::Fixed(kind, number));
            if kind < 3 {
                visit(&Ask::LimitOf(kind, number));
            }
            given += 1 + usize::from(kind < 3);
        }
    }
    for bound in [0x7fc0_0000, 0xff81_2345] {
        for content in [0x3f80_0000, 0xffc0_0012, 0x7f81_2345] {
            visit(&Ask::Sized(AUTO, 0, None, Some(bound), content));
            given += 1;
        }
    }
    for kind in [AUTO, POINTS, FILL, FIT] {
        for number in EDGES {
            for first in [None, Some(numbers[2]), Some(numbers[8])] {
                for second in [None, Some(numbers[3]), Some(EDGES[9]), Some(0), Some(0x8000_0000)] {
                    for content in EDGES {
                        visit(&Ask::Sized(kind, number, first, second, content));
                        given += 1;
                    }
                }
            }
        }
    }
    for direction in [COLUMN, ROW] {
        for first in EDGES {
            for second in EDGES {
                visit(&Ask::Along(first, second, direction));
                visit(&Ask::Across(first, second, direction));
                given += 2;
            }
        }
        for main_kind in [FIXED, AT_MOST, CONTENT] {
            for cross_kind in [FIXED, AT_MOST, CONTENT] {
                // The size of the content has no number, so none is given for it.
                for main in numbers {
                    for cross in EDGES {
                        let cross = if cross_kind == CONTENT { 0 } else { cross };
                        let main = if main_kind == CONTENT { 0 } else { main };
                        visit(&Ask::WidthOf(direction, main_kind, main, cross_kind, cross));
                        visit(&Ask::HeightOf(direction, main_kind, main, cross_kind, cross));
                        given += 2;
                    }
                }
            }
        }
    }
    // A negative zero is not compared for a limit, since the Rust does not say
    // which zero `max` gives.
    for count in 0..=3000u64 {
        visit(&Ask::Gaps(count));
        given += 1;
    }
    // Both sides of a halfway case expose double rounding through f64.
    for exponent in 24..63 {
        let halfway = (1u64 << exponent) + (1u64 << (exponent - 24));
        for count in halfway - 1..=halfway + 1 {
            visit(&Ask::Gaps(count));
            given += 1;
        }
    }
    // Rectangles on a small set of corners and sizes, with a clip and without.
    let places = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0xbf80_0000, 0x4280_0000, 0x3f00_0000];
    let sizes = [0x0000_0000, 0x8000_0000, 0x3f80_0000, 0x3f00_0000, 0x4280_0000, 0xbf80_0000, 0x7f80_0000, 0x7fc0_0000];
    let mut rectangles = Vec::new();
    for x in places {
        for y in places {
            for w in sizes {
                for h in sizes {
                    rectangles.push([x, y, w, h]);
                }
            }
        }
    }
    for rect in &rectangles {
        visit(&Ask::Clipped(None, *rect));
        given += 1;
    }
    for outer in &rectangles {
        for rect in &rectangles {
            // Two rectangles out of this many pairs would make a long file, so
            // one pair in `every` is given.
            if random.below(every as u64) != 0 {
                continue;
            }
            let meets = (0..4).all(|side| !mixed_zeroes(outer[side], rect[side]));
            visit(&Ask::Clipped(meets.then_some(*outer), *rect));
            given += 1;
        }
    }
    // Patterns of bits.
    for seen in 0..200_000u64 {
        if seen % every as u64 != 0 {
            random.next();
            continue;
        }
        let pattern = |random: &mut Gen| if random.below(3) == 0 { EDGES[random.below(28) as usize] } else { random.next() as u32 };
        let kind = random.below(4) as u8;
        let number = pattern(&mut random);
        let first = if random.below(2) == 0 { None } else { Some(pattern(&mut random)) };
        let second = if random.below(2) == 0 { None } else { Some(pattern(&mut random)) };
        let content = pattern(&mut random);
        visit(&Ask::Sized(kind, number, first, second, content));
        visit(&Ask::Gaps(random.next() & 0x7fff_ffff_ffff_ffff));
        let outer = [pattern(&mut random), pattern(&mut random), pattern(&mut random), pattern(&mut random)];
        let rect = [pattern(&mut random), pattern(&mut random), pattern(&mut random), pattern(&mut random)];
        let meets = (0..4).all(|side| !mixed_zeroes(outer[side], rect[side]));
        visit(&Ask::Clipped(meets.then_some(outer), rect));
        visit(&Ask::LimitOf(random.below(3) as u8, pattern(&mut random)));
        given += 4;
    }
    // The tokens a gap class can name: every short string, alone and in square
    // brackets with and without a unit, and decimals drawn from the seed.
    let mut token = String::new();
    for length in 0..=3usize {
        for mut remaining in 0..32usize.pow(length as u32) {
            token.clear();
            for _ in 0..length {
                token.push(ALPHABET[remaining % 32] as char);
                remaining /= 32;
            }
            for class in [token.clone(), format!("[{token}]"), format!("[{token}px]"), format!("[{token}rem]")] {
                visit(&Ask::Gap(class));
                given += 1;
            }
        }
    }
    for _ in 0..40_000 {
        let decimal = decimal(&mut random);
        for class in [decimal.clone(), format!("[{decimal}]"), format!("[{decimal}px]"), format!("[{decimal}rem]"), format!("[{decimal}]px")] {
            visit(&Ask::Gap(class));
            given += 1;
        }
    }
    given += for_each_stack(every, |stack| visit(&Ask::Stack(stack.clone())));
    for (room, used, gap, count) in [(73.25, 9.5, 1.25, 4), (1., 3., 7., 1), (0., 0., 1., 0), (32., 0., f32::MAX, 3)] {
        for margins in [-1.25, 0., 5.75, 90.] {
            for flags in 0..8 {
                visit(&Ask::ChildRoom(room, used, gap, count, margins, flags & 1 != 0, flags & 2 != 0, flags & 4 != 0));
                given += 1;
            }
        }
    }
    for padding in [[0.; 4], [1.25, 7., 3.5, 11.75], [-0., -2.5, 16_777_216., f32::MAX]] {
        for borders in [[0.; 4], [0.75; 4], [8., 0.125, 4.75, 2.], [-0., 2.5, 1., f32::MAX]] {
            visit(&Ask::Inset(padding, borders));
            given += 1;
        }
    }
    visit(&Ask::Inset([1., f32::NAN, 3., 4.], [0.25, 0.5, 0.75, 1.]));
    visit(&Ask::Inset([1., 2., 3., 4.], [0.25, 0.5, f32::NAN, 1.]));
    given += 2;
    for [min_w, min_h, max_w, max_h] in [
        [2.25, 5.5, 31.75, 19.], [12., 23., 7., 9.], [-8., -5., -1., 15.],
        [f32::NAN, 3., 17., f32::NAN], [0., -1., f32::INFINITY, f32::MAX],
    ] {
        for w in [f32::NEG_INFINITY, -0., 2.25, 8.5, 31.75, f32::INFINITY, f32::NAN] {
            for h in [-7., 0., 5.5, 13.25, 19., 27., f32::NAN] {
                visit(&Ask::BoxSize([w, h, min_w, min_h, max_w, max_h]));
                given += 1;
            }
        }
    }
    let neg_qnan = f32::from_bits(0xffc0_0012);
    for fit in [false, true] {
        for fixed in [None, Some(-3.5), Some(-0.), Some(0.), Some(8.25), Some(f32::INFINITY), Some(neg_qnan)] {
            for padded in [-9.25, -0., 0., 8.25f32.next_down(), 8.25, 8.25f32.next_up(),
                           f32::NEG_INFINITY, f32::from_bits(0x7f81_2345)] {
                visit(&Ask::Outer(fit, fixed, padded));
                given += 1;
            }
        }
    }
    for outer in [-0., 0., 8.25, f32::MAX, f32::INFINITY, f32::NEG_INFINITY, neg_qnan] {
        for inset in [-0., 0., 8.25f32.next_down(), 8.25, 8.25f32.next_up(), -f32::MAX,
                      f32::INFINITY, f32::NEG_INFINITY, f32::from_bits(0x7f81_2345)] {
            visit(&Ask::InnerRoom(outer, inset));
            given += 1;
        }
    }
    let pos_qnan = f32::from_bits(0x7fc0_0000);
    let stack_pairs = [
        (5.5f32, 41.25f32),
        (32., 14.5),
        (-12., -3.5),
        (-0., 0.),
        (0., f32::INFINITY),
        (f32::NEG_INFINITY, f32::MAX),
        (f32::NAN, 19.),
        (6., f32::NAN),
        (neg_qnan, pos_qnan),
    ];
    let stack_values = [
        f32::NEG_INFINITY, -6., -0., 0., 5.5, 20.25, 48., f32::MAX, f32::INFINITY, neg_qnan,
    ];
    for (min, max) in stack_pairs {
        for inset in [-4.5f32, -0., 0., 6.25, 32., f32::INFINITY, f32::NAN] {
            visit(&Ask::StackBounds(None, None, min, max, inset));
            given += 1;
        }
        for value in stack_values {
            for inset in [-4.5f32, 0., 6.25, f32::INFINITY, f32::NAN] {
                visit(&Ask::StackBounds(None, Some(value), min, max, inset));
                visit(&Ask::StackBounds(Some(value), None, min, max, inset));
                given += 2;
            }
        }
    }
    // Fixed takes precedence over limit, and explicit signed-zero / NaN / inf-inf controls.
    for (min, max) in [(5.5f32, 41.25f32), (32., 14.5), (f32::NAN, pos_qnan)] {
        for fixed in [-6., -0., 5.5, 20.25, 48., f32::INFINITY, neg_qnan] {
            for inset in [0., 12.5, f32::NEG_INFINITY, f32::INFINITY] {
                visit(&Ask::StackBounds(Some(fixed), Some(9.25), min, max, inset));
                given += 1;
            }
        }
    }
    for case in [
        Ask::StackBounds(None, Some(0.), 0., -0., 0.),
        Ask::StackBounds(None, Some(-0.), 0., 0., -0.),
        Ask::StackBounds(None, Some(0.), 0., -0., -5.),
        Ask::StackBounds(None, Some(f32::from_bits(0x7f81_2345)), 0., neg_qnan, 4.),
        Ask::StackBounds(Some(f32::NEG_INFINITY), None, f32::NEG_INFINITY, 10., f32::NEG_INFINITY),
        Ask::StackBounds(Some(f32::MAX), None, 0., f32::INFINITY, -f32::MAX),
        Ask::Overflows(1., f32::NAN),
    ] {
        visit(&case);
        given += 1;
    }
    // Distinguish an unbounded line from a line with no space for its contents.
    for (limit, min, max) in [
        (None, 3., f32::INFINITY), (None, 3., f32::NEG_INFINITY), (None, 3., neg_qnan),
        (None, 3., 0.), (None, 3., 12.75), (None, 18., 12.75), (None, 0., f32::MAX),
        (Some(-0.), -0., 17.), (Some(4.5), 9.25, 18.), (Some(0.), -0., f32::INFINITY),
        (Some(8.25), neg_qnan, 12.), (Some(neg_qnan), 4.75, pos_qnan),
        (Some(f32::INFINITY), 3., f32::INFINITY), (Some(f32::NEG_INFINITY), 3., 17.),
        (Some(4.5), f32::INFINITY, 17.),
    ] {
        for inset in [-1.25, 0., 18., f32::NAN] {
            visit(&Ask::WrapRoom(limit, min, max, inset));
            given += 1;
        }
    }
    for room in [-0.25f32, 0., 8.25, 8388608., f32::MAX] {
        let edge = room + 0.5;
        for content in [edge.next_down(), edge, edge.next_up(), f32::NAN] {
            visit(&Ask::Overflows(content, room));
            given += 1;
        }
    }
    for (used, gap) in [
        (-0., -0.), (-0., 0.), (0., -0.), (7.25, 1.5), (-0.3, 0.1), (f32::MAX, f32::MAX),
        (f32::INFINITY, 1.), (f32::NEG_INFINITY, f32::INFINITY), (1., f32::NEG_INFINITY),
        (neg_qnan, 1.), (1., f32::from_bits(0x7f81_2345)), (neg_qnan, pos_qnan),
    ] {
        // Conversion to f32 precedes the subtraction of one gap.
        for count in [0, 1, 2, 4, 16_777_215, 16_777_216, 16_777_217] {
            visit(&Ask::Extent(used, gap, count));
            given += 1;
        }
    }
    for row in [false, true] {
        for size in [
            (8.25f32.next_down(), 8.25f32.next_up()), (8.25, 2.), (-0., 0.), (f32::MAX, 1.),
            (f32::INFINITY, f32::NEG_INFINITY), (neg_qnan, 12.), (17., pos_qnan), (3., 11.),
        ] {
            for (margins, current) in [(-0., 0.), (0., 8.25), (-3., 7.), (f32::INFINITY, 4.), (neg_qnan, 9.)] {
                visit(&Ask::CrossExtent(size, row, margins, current));
                visit(&Ask::MainExtent(size, row, margins, current));
                given += 2;
            }
            for (before, after, gap, cursor) in [
                (-0., -0., -0., -0.), (1.25, -3., 0.5, -7.), (neg_qnan, 1., 0., 2.),
                (1., f32::NEG_INFINITY, f32::INFINITY, 0.), (0., 0., 1., f32::INFINITY),
            ] {
                visit(&Ask::Advance(size, row, before, after, gap, cursor));
                given += 1;
            }
        }
    }
    // Placement rounds each margin separately and adds the cursor last.
    visit(&Ask::Advance((16_777_216., 2.), true, 1., 1., 0., -16_777_216.));
    visit(&Ask::Advance((2., 1.), false, 0., 0., 1., 16_777_216.));
    given += 2;
    // Adding each unit separately to 2^24 would lose both.
    visit(&Ask::MainExtent((1., 2.), true, 1., 16_777_216.));
    visit(&Ask::MainExtent((1., -0.), false, -0., -0.));
    given += 2;
    // A negative zero balance stays negative only with a positive zero gap.
    for gap in [0., -0.] {
        visit(&Ask::Balance(-0., 0., gap, 1));
        given += 1;
    }
    for (content, room) in [(0., 0.), (8., 12.), (12., 12.), (12.5, 8.25), (f32::MAX, 0.), (f32::INFINITY, f32::INFINITY)] {
        for request in [-2., -0., 0., 0.125, 4.25, 4.2500005, f32::INFINITY, f32::NAN] {
            visit(&Ask::Scroll([content, room, request]));
            given += 1;
        }
    }
    // Every combination reaches both host and guest, including overflowing
    // content, overflowing gap products, fractional lengths and rounded counts.
    for room in [-12., 0., 0.25, 33., 1023.5, f32::MAX] {
        for used in [0., 0.125, 12.75, 33., 1100., f32::MAX] {
            for gap in [0., 0.1, 2.5, 40., f32::MAX] {
                for count in [0, 1, 2, 3, 7, 16_777_217] {
                    visit(&Ask::Balance(room, used, gap, count));
                    given += 1;
                    for mode in 0..=4 {
                        visit(&Ask::Justify(room, used, gap, count, mode));
                        given += 1;
                    }
                }
            }
        }
    }
    for (kind, points) in [(AUTO, 0_f32), (POINTS, 0.), (POINTS, 13.75), (POINTS, f32::MAX), (FILL, 0.), (FIT, 0.)] {
        for stretch in [false, true] {
            for fixed in [None, Some(0.), Some(31.25), Some(f32::MAX)] {
                for limit in [None, Some(0.), Some(7.5), Some(64.75)] {
                    for margins in [-f32::MAX, -1.25, 0., 0.1, 7.5, 83.5] {
                        visit(&Ask::Cross(kind, points.to_bits(), stretch, fixed, limit, margins));
                        given += 1;
                    }
                }
            }
        }
    }
    for size in [(0., 17.), (19.25, 0.), (35.75, 7.125), (0.1, 1024.)] {
        for row in [false, true] {
            for room in [0., 3.25, 19.25, 65.5, 2048.] {
                for (near, far) in [(-0., 0.), (1., 7.5), (4.25, -2.), (-1.5, 3.25)] {
                    for mode in 0..=2 {
                        visit(&Ask::Align(size, row, room, near, far, mode));
                        given += 1;
                    }
                }
            }
        }
    }
    for width in [-12., 0., 0.25, 33., 1023.5] {
        for height in [-4., 0., 1., 17.75] {
            for align in 0..=2 {
                for (rtl, multiline) in [(false, false), (true, false), (false, true), (true, true)] {
                    visit(&Ask::Origin(width, height, align, rtl, multiline));
                    given += 1;
                }
            }
        }
    }
    for line in [0.5, 15.75, 24.] {
        let rows = [0., line, 2. * line, 7. * line];
        for caret in rows {
            for anchor in rows {
                for (start, end) in [(caret, caret), (0., line), (line, 3. * line), (5. * line, 2. * line)] {
                    for height in [0., line / 2., line, line * 2., line * 2.5, line * 8.] {
                        visit(&Ask::Rows([caret, anchor, start, end, line, height]));
                        given += 1;
                    }
                }
            }
        }
    }
    for (pen, left) in [(-8., 2.), (-4., 4.), (-3.75, 4.), (-0.5, 0.),
        (0., 0.), (0.5, 1.), (34.75, 2.), (35., 0.), (36., 4.), (72., 8.), (100.25, 0.)] {
        for width in [-1., 0., 0.5, 36., 72.] {
            for padding in [0., 0.5, 1., 2., 8.] {
                for bar in [1., 2., 3.] {
                    visit(&Ask::Caret([pen, width, left, padding, bar]));
                    given += 1;
                }
            }
        }
    }
    given
}

/// The classes that the groups on stacks draw from.
const GAP_CLASSES: [&str; 24] = [
    "", "flex", "gap", "gap-", "gap-px", "gap-4", "gap-x", "gap-y", "gap-x-", "gap-y-", "gap-x-2", "gap-y-px", "gap-[2px]",
    "gap-x-[1.5rem]", "gap-y-[1e-40]", "gap-[-1]", "gap-[1e38]", "gap-x-inf", "gap--1", "gap-foo", "gap-x-y-2", "gap-0",
    "gap-y-nan", "gap-[0.5]",
];

/// Gives stacks to `visit` and says how many it gave.
pub fn for_each_stack(every: usize, mut visit: impl FnMut(&Stack)) -> usize {
    let mut random = Gen(0x243F_6A88_85A3_08D3);
    let mut given = 0;
    let numbers = [0u32, 0x8000_0000, 0x3f80_0000, 0x4000_0000, 0x3f00_0000, 0x3dcc_cccd, 0x4b80_0000, 0x0000_0001, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 0x3e4c_cccd];
    for spacing in numbers {
        for scale in numbers {
            for first in GAP_CLASSES {
                for second in GAP_CLASSES {
                    visit(&Stack { classes: vec![first.to_owned(), second.to_owned()], spacing, scale });
                    given += 1;
                }
            }
        }
    }
    for seen in 0..60_000u64 {
        if seen % every as u64 != 0 {
            random.next();
            continue;
        }
        let classes = (0..1 + random.below(5) as usize)
            .map(|_| {
                if random.below(2) == 0 {
                    let body = decimal(&mut random);
                    match random.below(4) {
                        0 => format!("gap-{body}"),
                        1 => format!("gap-x-[{body}rem]"),
                        2 => format!("gap-y-[{body}px]"),
                        _ => format!("gap-[{body}]"),
                    }
                } else {
                    let mut class = String::new();
                    if random.below(4) != 0 {
                        class.push_str("gap-");
                    }
                    for _ in 0..random.below(9) as usize {
                        class.push(ALPHABET[random.below(32) as usize] as char);
                    }
                    class
                }
            })
            .collect();
        visit(&Stack { classes, spacing: numbers[random.below(12) as usize], scale: numbers[random.below(12) as usize] });
        given += 1;
    }
    given
}

/// A decimal drawn from the seed: digits with a point and an exponent, with
/// about one in ten far out, and about one in sixteen a word that is not a
/// number.
fn decimal(random: &mut Gen) -> String {
    if random.below(16) == 0 {
        return ["", "inf", "nan", "-inf", "px", "rem"][random.below(6) as usize].to_owned();
    }
    let mut text = String::new();
    if random.below(3) != 0 {
        text.push(['+', '-', '+'][random.below(3) as usize]);
    }
    let digits = 1 + random.below(7) as usize;
    let point = random.below(digits as u64 + 2) as usize;
    for i in 0..digits {
        if i == point {
            text.push('.');
        }
        text.push((b'0' + random.below(10) as u8) as char);
    }
    if point == digits {
        text.push('.');
    }
    if random.below(3) != 0 {
        text.push('e');
        let far = random.below(10) == 0;
        let exponent = if far { random.below(81) as i64 - 50 } else { random.below(21) as i64 - 10 };
        text.push_str(&exponent.to_string());
    }
    text
}
