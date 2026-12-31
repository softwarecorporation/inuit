//! Compare the freestanding x86_64 object of `inaug/layout/layout.in` with the small
//! helpers of the layout in the Rust.
//!
//! `inaug/layout/layout.in` holds `fixed`, `sized`, `along`, `across`, `width_of`,
//! `height_of`, `limit_of`, `gaps` and `clipped`, and imports `inaug/layout/style.in`,
//! which holds `gap_points` and `stack_gaps`. All are compiled into one object. The
//! harness calls each function on the same numbers and tokens as the Rust, over
//! the cases of `inauguration-layout.rs` in `inuit-layout`, which calls the
//! library on the host. Every result word must be the same, and a word that is
//! not written must stay as it was. The guest reads every edge case and one
//! in fifty of those drawn from the seed. Without the compiler
//! `in`, without `clang` or without QEMU or a runtime of x86_64 the test prints
//! one line and passes.

/// The cases of the host test `inauguration-layout.rs` in `inuit-layout`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-layout/tests/common/layout.rs"]
mod layout;

#[path = "../../inuit-layout/tests/common/grid_space.rs"]
mod grid_space;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in fifty.
const EVERY: usize = 50;

/// What the words lent hold before a call.
const MARK: u64 = 0xa5a5_a5a5_a5a5_a5a5;

/// The cases of kind 19 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(19u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    // A helper that may write nothing gives a code and then a word, which keeps
    // the mark when the code is 0.
    let code = |expected: &[u64]| -> Vec<u64> {
        if expected.is_empty() {
            vec![0, MARK]
        } else {
            let mut words = vec![1];
            words.extend_from_slice(expected);
            words
        }
    };
    layout::for_each(EVERY, |ask| {
        let expected = layout::answer(ask);
        let (helper, mut words, results): (u64, Vec<u64>, Vec<u64>) = match ask {
            layout::Ask::Fixed(kind, number) => (0, vec![u64::from(*kind), u64::from(*number)], code(&expected)),
            layout::Ask::Sized(kind, number, fixed, limit, content) => (
                1,
                vec![
                    u64::from(*kind),
                    u64::from(*number),
                    u64::from(fixed.is_some()),
                    fixed.map_or(0, |bits| u64::from(bits)),
                    u64::from(limit.is_some()),
                    limit.map_or(0, |bits| u64::from(bits)),
                    u64::from(*content),
                ],
                expected,
            ),
            layout::Ask::Along(first, second, direction) => (2, vec![u64::from(*first), u64::from(*second), u64::from(*direction)], expected),
            layout::Ask::Across(first, second, direction) => (3, vec![u64::from(*first), u64::from(*second), u64::from(*direction)], expected),
            layout::Ask::WidthOf(direction, main_kind, main, cross_kind, cross) => (
                4,
                vec![u64::from(*direction), u64::from(*main_kind), u64::from(*main), u64::from(*cross_kind), u64::from(*cross)],
                expected,
            ),
            layout::Ask::HeightOf(direction, main_kind, main, cross_kind, cross) => (
                5,
                vec![u64::from(*direction), u64::from(*main_kind), u64::from(*main), u64::from(*cross_kind), u64::from(*cross)],
                expected,
            ),
            layout::Ask::LimitOf(kind, number) => (6, vec![u64::from(*kind), u64::from(*number)], code(&expected)),
            layout::Ask::Gaps(count) => (7, vec![*count], expected),
            layout::Ask::Caret(values) => (11, values.map(|v| u64::from(v.to_bits())).to_vec(), expected),
            layout::Ask::Rows(values) => (12, values.map(|v| u64::from(v.to_bits())).to_vec(), expected),
            layout::Ask::Origin(w, h, align, rtl, multiline) => (13, vec![
                w.to_bits().into(), h.to_bits().into(), (*align).into(), (*rtl).into(), (*multiline).into(),
            ], expected),
            layout::Ask::Balance(room, used, gap, count) => (31, vec![
                room.to_bits().into(), used.to_bits().into(), gap.to_bits().into(), *count as u64,
            ], expected),
            layout::Ask::Extent(used, gap, count) => (39, vec![
                used.to_bits().into(), gap.to_bits().into(), *count as u64,
            ], expected),
            layout::Ask::Outer(fit, fixed, padded) => (43, vec![
                (*fit).into(), fixed.map_or(1 << 32, |v| u64::from(v.to_bits())), padded.to_bits().into(),
            ], expected),
            layout::Ask::Advance((w, h), row, before, after, gap, cursor) => (42, vec![
                w.to_bits().into(), h.to_bits().into(), (*row).into(), before.to_bits().into(),
                after.to_bits().into(), gap.to_bits().into(), cursor.to_bits().into(),
            ], expected),
            layout::Ask::MainExtent((w, h), row, margins, used) => (41, vec![
                w.to_bits().into(), h.to_bits().into(), (*row).into(), margins.to_bits().into(), used.to_bits().into(),
            ], expected),
            layout::Ask::CrossExtent((w, h), row, margins, current) => (40, vec![
                w.to_bits().into(), h.to_bits().into(), (*row).into(), margins.to_bits().into(), current.to_bits().into(),
            ], expected),
            layout::Ask::Scroll(values) => (32, values.map(|v| u64::from(v.to_bits())).to_vec(), expected),
            layout::Ask::Overflows(content, room) => (33, vec![content.to_bits().into(), room.to_bits().into()], expected),
            layout::Ask::InnerRoom(outer, inset) => (38, vec![outer.to_bits().into(), inset.to_bits().into()], expected),
            layout::Ask::BoxSize(values) => (34, values.map(|v| u64::from(v.to_bits())).to_vec(), expected),
            layout::Ask::Inset(padding, borders) => (35, padding.iter().chain(borders).map(|v| u64::from(v.to_bits())).collect(), expected),
            layout::Ask::StackBounds(fixed, limit, min, max, inset) => (
                36,
                vec![
                    u64::from(fixed.is_some()),
                    u64::from(fixed.map_or(0, f32::to_bits)),
                    u64::from(limit.is_some()),
                    u64::from(limit.map_or(0, f32::to_bits)),
                    u64::from(min.to_bits()),
                    u64::from(max.to_bits()),
                    u64::from(inset.to_bits()),
                ],
                if expected == [0] { vec![0, MARK, MARK] } else { expected },
            ),
            layout::Ask::WrapRoom(limit, min, max, inset) => (37, vec![
                limit.map_or(1 << 32, |w| u64::from(w.to_bits())), min.to_bits().into(), max.to_bits().into(), inset.to_bits().into(),
            ], expected),
            layout::Ask::ChildRoom(room, used, gap, count, margins, wrap, shrink, fills) => (30, vec![
                room.to_bits().into(), used.to_bits().into(), gap.to_bits().into(), *count as u64,
                margins.to_bits().into(), (*wrap).into(), (*shrink).into(), (*fills).into(),
            ], expected),
            layout::Ask::Justify(room, used, gap, count, mode) => (14, vec![
                room.to_bits().into(), used.to_bits().into(), gap.to_bits().into(), *count as u64, (*mode).into(),
            ], expected),
            layout::Ask::Align((w, h), row, room, near, far, mode) => (16, vec![
                w.to_bits().into(), h.to_bits().into(), (*row).into(), room.to_bits().into(),
                near.to_bits().into(), far.to_bits().into(), (*mode).into(),
            ], expected),
            layout::Ask::Cross(kind, number, stretch, fixed, limit, margins) => (
                15,
                vec![
                    u64::from(*kind),
                    u64::from(*number),
                    u64::from(*stretch),
                    u64::from(fixed.is_some()),
                    u64::from(fixed.map_or(0, f32::to_bits)),
                    u64::from(limit.is_some()),
                    u64::from(limit.map_or(0, f32::to_bits)),
                    u64::from(margins.to_bits()),
                ],
                code(&expected),
            ),
            layout::Ask::Clipped(clip, rect) => {
                let mut words = vec![u64::from(clip.is_some())];
                words.extend(clip.unwrap_or([0; 4]).iter().map(|bits| u64::from(*bits)));
                words.extend(rect.iter().map(|bits| u64::from(*bits)));
                (8, words, expected)
            }
            layout::Ask::Gap(token) => (9, vec![token.len() as u64], code(&expected)),
            layout::Ask::Stack(stack) => {
                let mut words = vec![u64::from(stack.spacing), u64::from(stack.scale)];
                words.extend(stack.classes.iter().map(|class| class.len() as u64));
                (10, words, code(&expected))
            }
        };
        bytes.extend(helper.to_le_bytes());
        bytes.extend((words.len() as u64).to_le_bytes());
        for word in words.drain(..) {
            bytes.extend(word.to_le_bytes());
        }
        let mut write_token = |token: &str| {
            bytes.extend(token.as_bytes());
            let padding = (8 - token.len() % 8) % 8;
            bytes.resize(bytes.len() + padding, 0);
        };
        match ask {
            layout::Ask::Gap(token) => write_token(token),
            layout::Ask::Stack(stack) => {
                for class in &stack.classes {
                    write_token(class);
                }
            }
            _ => {}
        }
        bytes.extend((results.len() as u64).to_le_bytes());
        for word in results {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    });
    grid_space::singles(|size, weight, request, expected| {
        let bits = |n: f32| u64::from(n.to_bits());
        for word in [26, 3, bits(size), bits(weight), bits(request), 1, bits(expected)] {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    });
    grid_space::contributions(|values, fractions, autos, expected| {
        let bits = |n: f32| u64::from(n.to_bits());
        let tail = [fractions.into(), bits(autos as f32), 1, bits(expected)];
        for word in [25, 6].into_iter().chain(values.map(bits)).chain(tail) {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    });
    // The host checks these same outputs against the Rust fallback.
    if inuit_inaug::layout().is_some() {
        grid_space::cases(|totals, fixed, limit, minimum, wrap| {
            let bits = |n: f32| u64::from(n.to_bits());
            let optional = |n: Option<f32>| n.map_or(1u64 << 32, bits);
            let (spare, shrink, extra) = inuit_inaug::grid_space_of(totals, fixed, limit, minimum, wrap).unwrap();
            let args = [optional(fixed), optional(limit), bits(minimum), wrap.into()];
            let results = [3, bits(spare), optional(shrink), bits(extra)];
            for word in [17, 9].into_iter().chain(totals.map(bits)).chain(args).chain(results) {
                bytes.extend(word.to_le_bytes());
            }
            count += 1;
        });
    }
    for top in [0_f32, 33.416, 1024.125] {
        for size in [10_f32, 18.25, 36.] {
            for (height, ascent) in [(1.25_f32, 0.875_f32), (1.1640625, 0.92822266)] {
                let natural = height * size;
                for minimum in [0_f32, 22., natural, 60.] {
                    let row = minimum.max(natural);
                    let expected = [top + ascent * size + (row - natural) * 0.5, top + row].map(f32::to_bits);
                    let (baseline, bottom) = inuit_inaug::inline_row_of(top, size, height, ascent, minimum);
                    assert_eq!([baseline, bottom].map(f32::to_bits), expected);
                    let args = [top, size, height, ascent, minimum].map(f32::to_bits);
                    for word in [18, 5].into_iter().chain(args).chain([2]).chain(expected) {
                        bytes.extend(u64::from(word).to_le_bytes());
                    }
                    count += 1;
                }
            }
        }
    }
    let mut check_ink = |text: &[u8], ink: u64, printable: Option<usize>| {
        assert_eq!(inuit_inaug::ink_count_of(text), ink as usize);
        assert_eq!(inuit_inaug::printable_ink_of(text), printable);
        for word in [23, 1, text.len() as u64] { bytes.extend(word.to_le_bytes()); }
        bytes.extend(text);
        bytes.resize(bytes.len().next_multiple_of(8), b'!');
        bytes.extend(1_u64.to_le_bytes());
        bytes.extend(printable.map_or(u64::MAX, |n| n as u64).to_le_bytes());
        count += 1;
    };
    for (text, ink) in [("", 0), (" \t ", 0), ("$12", 3), ("fi", 2), (" a\tb ", 2), ("Read more", 8)] {
        check_ink(text.as_bytes(), ink, Some(ink as usize));
    }
    for byte in 0..=u8::MAX {
        let ink = if matches!(byte, b' ' | b'\t') { 2 } else { 3 };
        let printable = (byte.is_ascii_graphic() || ink == 2).then_some(ink as usize);
        check_ink(&[b'A', byte, b'B'], ink, printable);
    }
    for (text, at, run) in [
        ("", 0, 0_i64), ("$", 1, 0), ("$", usize::MAX, 0), ("$", 0, -1),
        ("+3", 0, -1), ("1-", 1, -1), ("1+2", 1, 1), ("4-5", 1, 1),
        ("1,234", 1, 1), ("12.3", 2, 1), ("1..2", 1, -1), ("1..2", 2, -1),
        ("#42", 0, 1), ("$%#12", 0, 3), ("א$%# 1", 2, -3), ("1%%", 1, 2),
        ("2$$4", 1, 2), ("2 $$$$$$$$$א", 2, -9), ("$$$$$$$$$1", 0, 9),
        ("₪12", 0, 3), ("1£$€%", 1, 7), ("א₪£€", 2, -8), ("1−2", 1, 3),
        ("−12", 0, -3), ("1−", 1, -3), ("₪−2", 0, -3), ("1€−2", 1, 3),
    ] {
        let actual = inuit_inaug::number_run_of(text.as_bytes(), at);
        assert_eq!(actual, (run.unsigned_abs() as usize, run > 0), "{text} at {at}");
        for word in [22, 2, text.len() as u64, at as u64] { bytes.extend(word.to_le_bytes()); }
        bytes.extend(text.as_bytes());
        bytes.resize(bytes.len().next_multiple_of(8), b'0');
        bytes.extend(1_u64.to_le_bytes());
        bytes.extend(run.to_le_bytes());
        count += 1;
    }
    // Unicode combining classes with HarfRust's Hebrew reordering, by code point.
    let classes: [u8; 56] = [
        230, 220, 230, 230, 230, 230, 220, 230, 230, 230, 222, 220, 230, 230, 230, 230,
        230, 230, 220, 220, 220, 220, 220, 220, 230, 230, 220, 230, 230, 222, 228, 230,
        22, 15, 16, 17, 23, 18, 19, 20, 21, 14, 14, 24, 12, 25, 230, 13,
        230, 10, 11, 230, 230, 220, 230, 21,
    ];
    for (ch, expected) in ('\u{590}'..='\u{5c7}').zip(classes).chain([('\u{301}', 230), ('\u{5c8}', 230)]) {
        assert_eq!(inuit_inaug::hebrew_class_of(ch), expected, "{ch:?}");
        for word in [21, 1, ch as u64, 1, u64::from(expected)] {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    }
    for (x, advance, gap, marker) in [
        (0_f32, 11.664_f32, 0_f32, 0_f32), (22.375, 11.79, -1., 11.79),
        (12.125, 9.875, 2., 13.25), (0., 0., -1., 11.79), (24., 0., 0., 0.),
        (0.1, 0.2, -0.3, 0.), (40.01, 0., 0., 0.), (0., 65.5, 0., 0.),
    ] {
        let edge = x + advance + gap;
        let width = edge + marker;
        for limit in [width.next_down(), width, width.next_up(), 40. + 0.01, f32::INFINITY] {
            let fits = width <= limit;
            let actual = inuit_inaug::line_end_of(x, advance, gap, marker, limit);
            assert_eq!((actual.0.to_bits(), actual.1), (edge.to_bits(), fits));
            let args = [x, advance, gap, marker, limit].map(f32::to_bits);
            for word in [24, 5].into_iter().chain(args).chain([2, edge.to_bits(), fits.into()]) {
                bytes.extend(u64::from(word).to_le_bytes());
            }
            count += 1;
        }
    }
    // The letter has to fit with its kern and at least one legal ending.
    for (advance, alone, next) in [(4.68_f32, 4.88_f32, 5_f32), (9., 15., 2.), (12., 11., 7.), (0., 0., 0.)] {
        for tracking in [-2_f32, -0., 0., 0.000001, 0.1, 2.] {
            let mut x = 0_f32;
            let mut pens = Vec::new();
            for _ in 0..17 {
                x += tracking;
                pens.push(inuit_inaug::Shaped { x, ..Default::default() });
                let edge = x + advance;
                let needed = edge.max((x + alone).min(edge + tracking + next));
                for limit in [needed.next_down(), needed, needed.next_up(), f32::INFINITY] {
                    let metrics = [advance, alone, tracking, next, limit];
                    for (width, remaining) in [(1, 17), (3, 2), (4, 17)] {
                        let copies = pens.iter().rev().step_by(width).take(remaining).take_while(|p| {
                            let edge = p.x + advance;
                            tracking <= 0. || edge.max((p.x + alone).min(edge + tracking + next)) > limit
                        }).count();
                        assert_eq!(inuit_inaug::gap_rows(&pens, width, remaining as u32, metrics), copies);
                        for word in [28, 8].into_iter().chain(metrics.map(f32::to_bits))
                            .chain([width as u32, remaining as u32, pens.len() as u32])
                            .chain(pens.iter().map(|p| p.x.to_bits())).chain([1, copies as u32]) {
                            bytes.extend(u64::from(word).to_le_bytes());
                        }
                        count += 1;
                    }
                }
            }
        }
    }
    // A tab starts a run but not a paragraph. A wrapped letter supplies
    // Latin only if the stack was leading or the letter stayed on its row.
    for before in [b'\n', b'\t', b'a', b'!', 0x80] {
        for after in (0..=127).map(char::from).chain(['א', 'é']) {
            for same in [false, true] {
                use inuit_inaug::GapScript::*;
                let expected = match inuit_inaug::gap_script_of(Some(&before), Some(after), same) {
                    Blocked => 0, Common => 1, Latin => 2, CheckFeatures => 3,
                };
                for word in [29_u64, 3, before.into(), after.into(), same.into(), 1, expected] {
                    bytes.extend(word.to_le_bytes());
                }
                count += 1;
            }
        }
    }
    // Odd negative halves truncate towards zero. Below marks never move up.
    for (advance, left, right, x) in [(501, -120, 80, 270), (10, -3, 12, 1), (0, -32768, 32767, 1)] {
        for (edge, near, em, above, y) in [
            (520, 470, 1000, true, 112), (500, 569, 1000, true, -4),
            (-170, -50, 2048, false, -248), (-100, -300, 2048, false, 0),
            (71000, -32768, 16384, true, 104792),
        ] {
            assert_eq!(inuit_inaug::free_mark_of(advance, (left, right), edge, near, em, above), (x, y));
            for word in [27_i64, 7, advance.into(), left.into(), right.into(), edge.into(), near.into(),
                         em.into(), above.into(), 2, x.into(), y.into()] {
                bytes.extend(word.to_le_bytes());
            }
            count += 1;
        }
    }
    for (x, baseline, parent_x, parent_y, mark_x, mark_y) in [
        (12.25_f32, 47.5_f32, 7.75_f32, -9.5_f32, -3.25_f32, 14.75_f32),
        (-31.875, 5.0625, -18.25, 29.5, 4.75, -6.125),
        (3.5, -8.75, 11.25, -17.5, 11.25, -17.5),
        (-0., 0., -0., 0., 0., -0.),
        (f32::MAX, f32::MIN, 0., 0., -1., 1.),
        (0., 0., f32::MIN, f32::MAX, f32::MAX, f32::MIN),
        (
            f32::MIN_POSITIVE, -f32::MIN_POSITIVE,
            2. * f32::MIN_POSITIVE, -3. * f32::MIN_POSITIVE,
            f32::MIN_POSITIVE, -f32::MIN_POSITIVE,
        ),
        (0.1, -0.2, 123.456, -78.91, -0.03125, 0.0625),
    ] {
        for scale in [18_f32 / 2048., 24. / 1000., 0.5, 0.75, 1., 1.25, 1.5, 2.625] {
            let expected = [
                x + (parent_x - mark_x) * scale,
                baseline + (mark_y - parent_y) * scale,
            ].map(f32::to_bits);
            let (mark_left, mark_baseline) = inuit_inaug::mark_origin_of(
                (x, baseline), (parent_x, parent_y), (mark_x, mark_y), scale,
            );
            assert_eq!(
                [mark_left, mark_baseline].map(f32::to_bits), expected,
                "mark origin ({x:?}, {baseline:?}), parent ({parent_x:?}, {parent_y:?}), mark ({mark_x:?}, {mark_y:?}), scale {scale:?}",
            );
            let args = [x, baseline, parent_x, parent_y, mark_x, mark_y, scale].map(f32::to_bits);
            for word in [20, 7].into_iter().chain(args).chain([2]).chain(expected) {
                bytes.extend(u64::from(word).to_le_bytes());
            }
            count += 1;
        }
    }
    // Keep the original floating-point addition: even the neighbour below
    // the first half-step rounds to one when 0.5 is added.
    let half = 0.5 / 65536.0;
    let max = f64::from(i32::MAX) / 65536.0;
    let edges = [half, 3. * half, 90. - half, 90., max, max + half, 32768.];
    let neighbours = edges.into_iter().flat_map(|x| [x.next_down(), x, x.next_up()]);
    for value in neighbours.chain([0., f64::MAX]).flat_map(|x| [x, -x]) {
        let n = value * 65536.0;
        let fixed = (n + if n < 0.0 { -0.5 } else { 0.5 }) as i64;
        for slant in [false, true] {
            let valid = if slant { fixed > -(90 << 16) && fixed < 90 << 16 } else { fixed > 0 };
            let expected = i32::try_from(fixed).ok().filter(|_| valid);
            assert_eq!(inuit_inaug::font_axis_of(value, slant), expected, "{value:?}, slant={slant}");
            let result = expected.map_or(1 << 31, |v| v as u64);
            for word in [19, 2, value.to_bits(), slant.into(), 1, result] {
                bytes.extend(word.to_le_bytes());
            }
            count += 1;
        }
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

fn wrap_cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(54u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    let bits = |x: f32| x.to_bits() as usize;
    // At 0.69, (0.1 + 0.1) + 0.5 fits exactly, while 0.1 + (0.1 + 0.5) breaks.
    for room in [0., 0.69f32.next_down(), 0.69, 0.69f32.next_up(), 8., 21.5, 1000.] {
        for gap in [0., 0.1, 2.5] {
            let mut state = [0usize; 5];
            let mut start = 0;
            let (mut used, mut tallest, mut widths, mut widest, mut heights) = (0f32, 0f32, 0f32, 0f32, 0f32);
            for n in [0, 1, 16, 0, 16, 3] {
                let mut items: Vec<_> = (start..start + n).map(|i| {
                    let width = [0.1, 0.5, 0., 9.1, 2.125, 7.25, 0.][i % 7];
                    [bits(width), bits((i % 5) as f32 * 1.1), MARK as usize]
                }).collect();
                let mut expected = items.clone();
                let mut closed = 0;
                for (i, &[w, h, _]) in items.iter().enumerate() {
                    let width = f32::from_bits(w as u32);
                    if start + i != 0 {
                        if used + gap + width > room + 0.01 {
                            expected[closed] = [start + i, bits(tallest), bits(widths)];
                            closed += 1;
                            widest = widest.max(used);
                            heights += tallest;
                            (used, tallest, widths) = (0., 0., 0.);
                        } else {
                            used += gap;
                        }
                    }
                    used += width;
                    widths += width;
                    tallest = tallest.max(f32::from_bits(h as u32));
                }
                let carry = [used, tallest, widths, widest, heights].map(bits);
                for word in [n, start, bits(room), bits(gap)].into_iter()
                    .chain(items.iter().flatten().copied()).chain([MARK as usize]).chain(state)
                    .chain([MARK as usize, closed]).chain(expected.iter().flatten().copied())
                    .chain([MARK as usize]).chain(carry).chain([MARK as usize]) {
                    bytes.extend((word as u64).to_le_bytes());
                }
                if let Some(wrap) = inuit_inaug::wrap_planner() {
                    assert_eq!(wrap(&mut items, start, room, gap, &mut state), closed);
                    assert_eq!(items, expected);
                    assert_eq!(state, carry);
                }
                state = carry;
                start += n;
                count += 1;
            }
        }
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

#[test]
fn guest_layout_helpers_match_rust() {
    guest::compare("layout", std::iter::once_with(cases).chain(std::iter::once_with(wrap_cases)));
}
