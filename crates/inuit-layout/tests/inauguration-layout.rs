//! Compares the small helpers of the layout as the Rust does them and as
//! Inauguration does them.
//!
//! `inaug/layout/layout.in` holds `fixed`, `sized`, `along`, `across`, `width_of`,
//! `height_of`, `limit_of`, `gaps` and `clipped` of this crate, written in
//! Inauguration with `f32` lengths, and
//! `inaug/layout/style.in`, which it imports, holds `gap_points` and `stack_gaps`. When
//! the libraries are built, they are linked here and each function is called
//! through C on the same numbers and classes as the Rust, over the cases of
//! `common/layout.rs`. Only clipped NaNs may differ in encoding. The gaps of a
//! stack are also read through the binding that the layout of a screen calls,
//! `stack_gaps_of`, which lends the classes as they are. Without the libraries
//! the test prints one line and passes.

#[path = "../../inuit-core/tests/common/arithmetic.rs"]
mod arithmetic;
#[path = "common/layout.rs"]
mod layout;

/// What the words lent to the functions hold before the call.
const MARK: usize = 0xa5a5_a5a5_a5a5_a5a5;

/// Checks a function that writes one word or none, and gives what it wrote.
fn read_one(code: isize, out: &[usize; 4], expected: &[u64], ask: &layout::Ask) -> Vec<u64> {
    assert_eq!(code, isize::from(!expected.is_empty()), "{ask:?}");
    if expected.is_empty() {
        assert_eq!(out[0], MARK, "the word lent, which nothing was written to: {ask:?}");
        return vec![];
    }
    vec![out[0] as u64]
}

fn main_check() {
    let (Some(inaug), Some(style)) = (inuit_inaug::layout(), inuit_inaug::style()) else {
        println!("inauguration: the library of inaug/layout/layout.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };

    let mut work = [MARK; 64];
    let mut cases = 0;
    let mut out = [MARK; 4];
    layout::for_each(1, |ask| {
        let expected = layout::answer(ask);
        // SAFETY: every function is lent only the words that `out` and `work` hold.
        let given: Vec<u64> = unsafe {
            out.fill(MARK);
            match ask {
                layout::Ask::Fixed(kind, number) => {
                    let code = (inaug.fixed)(*kind as usize, *number as usize, out.as_mut_ptr());
                    read_one(code, &out, &expected, ask)
                }
                layout::Ask::Sized(kind, number, fixed, limit, content) => vec![(inaug.sized)(
                    *kind as usize,
                    *number as usize,
                    usize::from(fixed.is_some()),
                    fixed.map_or(0, |bits| bits as usize),
                    usize::from(limit.is_some()),
                    limit.map_or(0, |bits| bits as usize),
                    *content as usize,
                ) as u64],
                layout::Ask::Along(first, second, direction) => vec![(inaug.along)(*first as usize, *second as usize, *direction as usize) as u64],
                layout::Ask::Across(first, second, direction) => vec![(inaug.across)(*first as usize, *second as usize, *direction as usize) as u64],
                layout::Ask::WidthOf(direction, main_kind, main, cross_kind, cross) => {
                    (inaug.width_of)(*direction as usize, *main_kind as usize, *main as usize, *cross_kind as usize, *cross as usize, out.as_mut_ptr());
                    out[..2].iter().map(|word| *word as u64).collect()
                }
                layout::Ask::HeightOf(direction, main_kind, main, cross_kind, cross) => {
                    (inaug.height_of)(*direction as usize, *main_kind as usize, *main as usize, *cross_kind as usize, *cross as usize, out.as_mut_ptr());
                    out[..2].iter().map(|word| *word as u64).collect()
                }
                layout::Ask::LimitOf(kind, number) => {
                    let code = (inaug.limit_of)(*kind as usize, *number as usize, out.as_mut_ptr());
                    read_one(code, &out, &expected, ask)
                }
                layout::Ask::Gaps(count) => vec![(inaug.gaps)(*count as usize) as u64],
                layout::Ask::Caret([pen, width, left, right, bar]) => {
                    let shift = inuit_inaug::field_shift_of(*pen, *width, *left, *right, *bar).unwrap();
                    vec![u64::from(shift.to_bits())]
                }
                layout::Ask::Rows([caret, anchor, start, end, line, height]) => {
                    let shift = inuit_inaug::row_shift_of(*caret, *anchor, (*start, *end), *line, *height).unwrap();
                    vec![u64::from(shift.to_bits())]
                }
                layout::Ask::Origin(w, h, align, rtl, multiline) => {
                    let (x, y) = inuit_inaug::text_origin_of(*w, *h, *align, *rtl, *multiline).unwrap();
                    vec![u64::from(x.to_bits()), u64::from(y.to_bits())]
                }
                layout::Ask::Balance(room, used, gap, count) => {
                    vec![inuit_inaug::stack_balance_of(*room, *used, *gap, *count).unwrap().to_bits().into()]
                }
                layout::Ask::Extent(used, gap, count) => {
                    vec![inuit_inaug::stack_extent_of(*used, *gap, *count).unwrap().to_bits().into()]
                }
                layout::Ask::Outer(fit, fixed, padded) => {
                    vec![inuit_inaug::outer_of(*fit, *fixed, *padded).unwrap().to_bits().into()]
                }
                layout::Ask::Advance(size, row, before, after, gap, cursor) => {
                    let next = inuit_inaug::advance_of(*size, *row, *before, *after, *gap, *cursor).unwrap();
                    vec![next.to_bits().into()]
                }
                layout::Ask::MainExtent(size, row, margins, used) => {
                    vec![inuit_inaug::main_extent_of(*size, *row, *margins, *used).unwrap().to_bits().into()]
                }
                layout::Ask::CrossExtent(size, row, margins, current) => {
                    vec![inuit_inaug::cross_extent_of(*size, *row, *margins, *current).unwrap().to_bits().into()]
                }
                layout::Ask::Inset(padding, borders) => inuit_inaug::inset_of(*padding, *borders).unwrap()
                    .map(|v| u64::from(v.to_bits())).to_vec(),
                layout::Ask::BoxSize([w, h, min_w, min_h, max_w, max_h]) => {
                    let (width, height) = inuit_inaug::box_size_of(*w, *h, *min_w, *min_h, *max_w, *max_h).unwrap();
                    vec![width.to_bits().into(), height.to_bits().into()]
                }
                layout::Ask::StackBounds(fixed, limit, min, max, inset) => {
                    match inuit_inaug::stack_bounds_of(*fixed, *limit, *min, *max, *inset).unwrap() {
                        (None, None, None, None) => vec![0],
                        (None, Some(outer), Some(inner), None) => {
                            vec![1, outer.to_bits().into(), inner.to_bits().into()]
                        }
                        (Some(outer), Some(limit_out), Some(inner), Some(stack_out)) => {
                            assert_eq!(limit_out.to_bits(), outer.to_bits(), "{ask:?}");
                            assert_eq!(stack_out.to_bits(), inner.to_bits(), "{ask:?}");
                            vec![2, outer.to_bits().into(), inner.to_bits().into()]
                        }
                        other => panic!("unexpected stack bounds {other:?} for {ask:?}"),
                    }
                }
                layout::Ask::WrapRoom(limit, min, max, inset) => {
                    let room = inuit_inaug::wrap_room_of(*limit, *min, *max, *inset).unwrap();
                    vec![room.map_or(1 << 32, |w| u64::from(w.to_bits()))]
                }
                layout::Ask::Overflows(content, room) => vec![u64::from(inuit_inaug::overflows_of(*content, *room).unwrap())],
                layout::Ask::InnerRoom(outer, inset) => vec![u64::from(inuit_inaug::inner_room_of(*outer, *inset).unwrap().to_bits())],
                layout::Ask::Scroll([content, room, request]) => {
                    let (offset, limit) = inuit_inaug::scroll_bounds_of(*content, *room, *request).unwrap();
                    vec![offset.to_bits().into(), limit.to_bits().into()]
                }
                layout::Ask::ChildRoom(room, used, gap, count, margins, wrap, shrink, fills) => {
                    let room = inuit_inaug::child_room_of(*room, *used, *gap, *count, *margins, *wrap, *shrink, *fills).unwrap();
                    vec![room.to_bits().into()]
                }
                layout::Ask::Justify(room, used, gap, count, mode) => {
                    let (cursor, gap) = inuit_inaug::justify_of(*room, *used, *gap, *count, *mode).unwrap();
                    vec![u64::from(cursor.to_bits()), u64::from(gap.to_bits())]
                }
                layout::Ask::Align(size, row, room, near, far, mode) => {
                    let offset = inuit_inaug::align_of(*size, *row, *room, *near, *far, *mode).unwrap();
                    vec![u64::from(offset.to_bits())]
                }
                layout::Ask::Cross(kind, number, stretch, fixed, limit, margins) => {
                    let (kind, bits) = inuit_inaug::cross_of(*kind as usize, *number as usize, *stretch, *fixed, *limit, *margins)
                        .unwrap_or_else(|| panic!("no cross-axis constraint for {ask:?}"));
                    vec![kind as u64, bits as u64]
                }
                layout::Ask::Clipped(clip, rect) => {
                    let clip_words = clip.unwrap_or([0; 4]).map(|bits| bits as usize);
                    let rect_words = rect.map(|bits| bits as usize);
                    (inaug.clipped)(usize::from(clip.is_some()), clip_words.as_ptr(), rect_words.as_ptr(), out.as_mut_ptr());
                    out.iter().map(|word| *word as u64).collect()
                }
                layout::Ask::Gap(token) => {
                    work.fill(MARK);
                    let code = (style.gap_points)(token.as_ptr(), token.len(), out.as_mut_ptr(), work.as_mut_ptr(), 40);
                    read_one(code, &out, &expected, ask)
                }
                layout::Ask::Stack(stack) => {
                    let mut classes = Vec::with_capacity(stack.classes.len() * 2);
                    for class in &stack.classes {
                        classes.push(class.as_ptr() as usize);
                        classes.push(class.len());
                    }
                    work.fill(MARK);
                    let code = (style.stack_gaps)(classes.as_ptr(), stack.classes.len(), stack.spacing as usize, stack.scale as usize, out.as_mut_ptr(), work.as_mut_ptr(), 40);
                    assert_eq!(code, 1, "{ask:?}");
                    // The binding that the layout of a screen calls lends the
                    // classes as they are and eight words of room. Where the
                    // reader needs more, it gives `None` and the Rust is called.
                    let names: Vec<&str> = stack.classes.iter().map(String::as_str).collect();
                    let lent = style.stack_gaps_of(&names, f32::from_bits(stack.spacing), f32::from_bits(stack.scale));
                    work.fill(MARK);
                    let code = (style.stack_gaps)(classes.as_ptr(), stack.classes.len(), stack.spacing as usize, stack.scale as usize, out.as_mut_ptr(), work.as_mut_ptr(), 8);
                    assert_eq!(lent.is_some(), code == 1, "{ask:?}");
                    if let Some((across, along)) = lent {
                        assert_eq!([across.to_bits(), along.to_bits()], [expected[0] as u32, expected[1] as u32], "{ask:?}");
                    }
                    out[..2].iter().map(|word| *word as u64).collect()
                }
            }
        };
        match ask {
            layout::Ask::Clipped(Some(_), _) => {
                assert_eq!(given.len(), expected.len(), "{ask:?}");
                for (&got, &want) in given.iter().zip(&expected) {
                    assert!(arithmetic::same_f32(got, want), "{ask:?}: {got:08x} != {want:08x}");
                }
            }
            _ => assert_eq!(given, expected, "{ask:?}"),
        }
        assert!(work[40..].iter().all(|word| *word == MARK), "the words beyond the room lent: {ask:?}");
        cases += 1;
    });
    println!("{cases} layout helper calls compared.");
}

#[test]
fn helpers_of_the_layout_in_inauguration_match_rust() {
    main_check();
}

#[test]
fn stack_gap_wrapper_matches_rust_with_a_directional_override() {
    let Some(style) = inuit_inaug::style() else {
        println!("inauguration: style.in is not linked; stack gap wrapper not compared");
        return;
    };
    let classes = ["gap-4", "gap-x-2"];
    let (spacing, scale) = (3.0f32, 1.5f32);
    let stack = layout::Stack {
        classes: classes.map(String::from).into(),
        spacing: spacing.to_bits(),
        scale: scale.to_bits(),
    };
    let [x, y] = layout::answer_stack(&stack).map(f32::from_bits);
    assert_eq!(style.stack_gaps_of(&classes, spacing, scale), Some((x, y)));
}
