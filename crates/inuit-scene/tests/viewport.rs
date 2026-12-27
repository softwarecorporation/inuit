use inuit_core::math::Rect;
use inuit_core::scratch::{Full, Scratch};
use inuit_core::tree::Family;
use inuit_core::{Screen, read_view_ir};
use inuit_layout::{Layout, layout};
use inuit_scene::{DrawRecord, ImageSource, build_viewport as build, build_viewport_cached as build_cached,
    op, viewport_record_buffer as record_buffer, validate_effects};
use inuit_text::{Face, GlyphMask, MaskSource, Placed, SingleFace};

struct NoPictures;

impl ImageSource for NoPictures {
    fn image(&mut self, _: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

#[derive(Default)]
struct Masks(usize);

impl<'a> MaskSource<'a> for Masks {
    fn mask(&mut self, glyph: u16, _: f32, _: u16, _: Family, _: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        self.0 += 1;
        Ok(GlyphMask {
            page: u32::from(glyph), x: 0, y: 0, width: 4, height: 4,
            left: if glyph == 2 { -80 } else { 0 }, top: 4,
        })
    }
}

fn paragraph<'a>(scratch: &mut Scratch<'a>, glyphs: &'a [Placed]) -> (Screen<'a>, Layout<'a>) {
    let ir = br#"{"version":7,"root":[{"kind":"text","content":"X"}]}"#;
    let screen = read_view_ir(ir, None, 1., scratch).unwrap();
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let laid = layout(&screen, 64., 32., &mut SingleFace(&face), scratch).unwrap();
    let nodes = scratch.put_slice_mut(laid.nodes).unwrap();
    nodes[1].text.as_mut().unwrap().glyphs = glyphs;
    nodes[1].text_origin = (0., 0.);
    (screen, Layout { nodes, ..laid })
}

fn placed(glyph: u16, x: f32, baseline: f32) -> Placed {
    Placed { glyph, fallback: 0, x, baseline }
}

#[test]
fn zero_width_ink_obeys_the_clip_without_drawing_a_box() {
    let ir = br##"{"version":7,"root":[{"kind":"text","content":"X","style":{
        "classes":["zero-width-ink"],"backgroundColor":"#ff0000"}}]}"##;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let glyphs = [placed(1, 7., 9.), placed(2, 18., 9.)];
    for (clip, count) in [(None, 1), (Some(Rect::ZERO), 0), (Some(Rect::new(20., 0., 8., 16.)), 0)] {
        let mut bytes = vec![0; 65536];
        let mut scratch = Scratch::new(&mut bytes);
        let screen = read_view_ir(ir, None, 1., &mut scratch).unwrap();
        let mut laid = layout(&screen, 64., 32., &mut SingleFace(&face), &mut scratch).unwrap();
        let nodes = scratch.put_slice_mut(laid.nodes).unwrap();
        nodes[1].text.as_mut().unwrap().glyphs = &glyphs;
        nodes[1].rect = Rect::new(0., 0., 0., 1.);
        nodes[1].clip = clip;
        laid.nodes = nodes;
        let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
        let n = build(&screen, &laid, &mut Masks::default(), &mut NoPictures, &mut scratch, out).unwrap();
        assert_eq!(n, 1 + count);
        if count == 1 {
            assert_eq!((out[1].operation(), out[1].rect[0]), (op::BLIT, 7.));
        }
    }
}

#[test]
fn transparent_fills_need_no_slots_but_their_borders_do() {
    let ir = br##"{"version":7,"root":[
        {"kind":"stack","axis":"row","style":{"height":8,"backgroundColor":"#12345600"}},
        {"kind":"stack","axis":"row","style":{"height":8,"backgroundColor":"transparent","borderWidth":1,"borderColor":"#ff0000ff"}},
        {"kind":"stack","axis":"row","style":{"height":8,"backgroundColor":"transparent","borderWidth":1,"borderColor":"#ff000080"}},
        {"kind":"stack","axis":"row","style":{"height":8,"backgroundColor":"#12345601"}}
    ]}"##;
    let mut bytes = vec![0; 65536];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, None, 1., &mut scratch).unwrap();
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let laid = layout(&screen, 64., 32., &mut SingleFace(&face), &mut scratch).unwrap();
    for viewport in [false, true] {
        let reserve = if viewport { record_buffer } else { inuit_scene::record_buffer };
        let out = reserve(&screen, &laid, &mut scratch).unwrap();
        assert_eq!(out.len(), 4);
        let draw = if viewport { build } else { inuit_scene::build };
        assert_eq!(draw(&screen, &laid, &mut Masks::default(), &mut NoPictures, &mut scratch, out).unwrap(), 4);
        assert_eq!((out[1].extra, out[2].extra, out[3].color), (0xff0000ff, 0xff000080, 0x12345601));
    }
}

#[test]
fn transparent_text_keeps_its_width_without_requesting_masks() {
    let ir = br##"{"version":7,"root":[
        {"kind":"text","content":"XYZ","style":{"foregroundColor":"#11223300"}},
        {"kind":"text","style":{"id":"route","foregroundColor":"transparent"},"parts":[
            {"kind":"literal","value":"invisible","link":"one","onClick":"/one","style":{"foregroundColor":"#abcdef00"}},
            {"kind":"literal","value":" ink","style":{}}]},
        {"kind":"text","content":"A","style":{"foregroundColor":"#11223301"}},
        {"kind":"input","bind":"q","placeholder":"B","placeholderColor":"#ff0000","style":{"foregroundColor":"transparent","backgroundColor":"transparent"}},
        {"kind":"text","style":{"foregroundColor":"transparent"},"parts":[
            {"kind":"literal","value":"X","style":{}},
            {"kind":"literal","value":"C","style":{"foregroundColor":"#00ff00"}}]}
    ]}"##;
    let mut bytes = vec![0; 65536];
    let mut scratch = Scratch::new(&mut bytes);
    let data = br#"{"inuit":{"focus":{"screen/route/one":{}}}}"#;
    let screen = read_view_ir(ir, Some(data), 1., &mut scratch).unwrap();
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let laid = layout(&screen, 128., 128., &mut SingleFace(&face), &mut scratch).unwrap();
    assert!(laid.nodes[1].rect.w > 0.);
    assert_eq!(laid.nodes[1].text.unwrap().glyphs.len(), 3);
    assert!(screen.nodes[2].inline[0].focused);
    assert!(laid.nodes[2].rect.w > 0.);
    for viewport in [false, true] {
        let reserve = if viewport { record_buffer } else { inuit_scene::record_buffer };
        let out = reserve(&screen, &laid, &mut scratch).unwrap();
        let draw = if viewport { build } else { inuit_scene::build };
        let mut masks = Masks::default();
        let count = draw(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out).unwrap();
        assert_eq!((masks.0, count, out.len()), (3, 4, 4));
        assert_eq!((out[1].color, out[2].color, out[3].color), (0x11223301, 0xff0000ff, 0x00ff00ff));
    }
}

#[test]
fn default_builders_keep_the_full_run_and_its_scratch_requirement() {
    let glyphs = vec![placed(1, 8., 900.); 10_000];
    let mut bytes = vec![0; 1024 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut short = vec![0; 10_000 * core::mem::size_of::<DrawRecord>()];
    assert!(inuit_scene::record_buffer(&screen, &laid, &mut Scratch::new(&mut short)).is_err());
    let out = inuit_scene::record_buffer(&screen, &laid, &mut scratch).unwrap();
    assert_eq!(out.len(), 10_001);
    let mut masks = Masks::default();
    let n = inuit_scene::build(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out).unwrap();
    assert_eq!((n, masks.0), (10_001, 10_000));
    let mut starts = [0; 2];
    let n = inuit_scene::build_cached(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out, &[], &mut starts).unwrap();
    assert_eq!((n, starts, masks.0), (10_001, [0, 1], 20_000));
}

#[test]
fn full_runs_keep_extreme_bearings_offscreen_without_wrapping() {
    let glyphs = [placed(2, -3e9, 8.), placed(1, 5., -3e9), placed(1, 7.5, 8.5)];
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let out = inuit_scene::record_buffer(&screen, &laid, &mut scratch).unwrap();
    let n = inuit_scene::build(&screen, &laid, &mut Masks::default(), &mut NoPictures, &mut scratch, out).unwrap();
    assert_eq!(n, 4);
    assert_eq!(out[1].rect, [i32::MIN as f32, 4., 4., 4.]);
    assert_eq!(out[2].rect, [5., i32::MIN as f32, 4., 4.]);
    assert_eq!(out[3].rect, [8., 5., 4., 4.]);
}

#[test]
fn a_distant_unclipped_row_needs_no_reservation_or_masks() {
    let glyphs = [placed(1, 8., 4.); 6000];
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut nodes = laid.nodes.to_vec();
    nodes[1].rect.y = 900.;
    nodes[1].text_origin.1 = 900.;
    nodes[1].clip = None;
    let laid = Layout { nodes: &nodes, ..laid };
    let mut masks = Masks::default();
    let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
    let n = build(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out).unwrap();
    assert_eq!((out.len(), n, masks.0), (1, 1, 0));
}

#[test]
fn overflowing_ink_must_cross_the_clip_not_just_touch_it() {
    let glyphs = [placed(1, 4., 8.), placed(1, 5., 8.), placed(1, 15., 8.), placed(1, 16., 8.),
        placed(1, 8., 4.), placed(1, 8., 12.)];
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut nodes = laid.nodes.to_vec();
    nodes[1].rect.y = 900.;
    nodes[1].clip = Some(Rect::new(8., 4., 8., 4.));
    let laid = Layout { nodes: &nodes, ..laid };
    let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
    let n = build(&screen, &laid, &mut Masks::default(), &mut NoPictures, &mut scratch, out).unwrap();
    assert_eq!(n, 3);
    assert_eq!(out[1].rect, [5., 4., 4., 4.]);
    assert_eq!(out[2].rect, [15., 4., 4., 4.]);
}

#[test]
fn a_saved_empty_run_skips_masks_until_the_ink_moves_into_view() {
    let glyphs = [placed(1, 90., 8.)];
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut starts = [0; 2];
    let mut masks = Masks::default();
    let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
    let n = build_cached(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out, &[], &mut starts,
        |starts, draws| assert!(draws[starts[1]..].is_empty())).unwrap();
    assert_eq!((n, masks.0), (1, 1));
    let runs: [Option<&[DrawRecord]>; 2] = [None, Some(&[])];
    let cached = inuit_scene::viewport_record_buffer_cached(&screen, &laid, &mut scratch, &runs).unwrap();
    let count = build_cached(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, cached, &runs,
        &mut starts, |_, _| {}).unwrap();
    assert_eq!((cached.len(), count, starts, masks.0), (1, 1, [0, 1], 1));
    assert_eq!(cached, &out[..n]);

    let mut nodes = laid.nodes.to_vec();
    nodes[1].text_origin.0 = -80.;
    let moved = Layout { nodes: &nodes, ..laid };
    let out = inuit_scene::viewport_record_buffer_cached(&screen, &moved, &mut scratch, &[None, None]).unwrap();
    let n = build_cached(&screen, &moved, &mut masks, &mut NoPictures, &mut scratch, out, &[None, None],
        &mut starts, |_, _| {}).unwrap();
    assert_eq!((n, masks.0, out[1].rect[0]), (2, 2, 10.));
}

#[test]
fn only_visible_ink_needs_output_slots_and_scrolling_rebuilds_a_partial_run() {
    let glyphs: Vec<_> = (0..6000).map(|i| placed(1, 8., 4. + i as f32 * 8.)).collect();
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut masks = Masks::default();
    let mut out = [DrawRecord::end(); 5];
    let mut starts = [0; 2];
    let mut previous = Vec::new();
    let n = build_cached(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, &mut out, &[], &mut starts,
        |starts, draws| previous.extend_from_slice(&draws[starts[1]..])).unwrap();
    assert_eq!((n, starts, masks.0), (5, [0, 1], 1));
    assert_eq!(out[1].rect, [8., 0., 4., 4.]);
    let runs = [None, Some(previous.as_slice())];
    let cached = inuit_scene::viewport_record_buffer_cached(&screen, &laid, &mut scratch, &runs).unwrap();
    assert_eq!(cached.len(), n);
    let count = build_cached(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, cached,
        &runs, &mut starts, |_, _| {}).unwrap();
    assert_eq!((count, starts, masks.0), (5, [0, 1], 1));
    assert_eq!(cached, &out);

    let mut nodes = laid.nodes.to_vec();
    nodes[1].text_origin.1 = -801.;
    nodes[1].clip = Some(Rect::new(0., 5., 64., 8.));
    let scrolled = Layout { nodes: &nodes, ..laid };
    let n = build_cached(&screen, &scrolled, &mut masks, &mut NoPictures, &mut scratch, &mut out,
        &[None, None], &mut starts, |_, _| {}).unwrap();
    assert_eq!(n, 2);
    assert_eq!(out[1].rect, [8., 7., 4., 4.]);
}

#[test]
fn a_nonempty_run_with_a_different_clip_is_rebuilt_in_both_directions() {
    let glyphs = [placed(1, 4., 8.), placed(1, 32., 8.)];
    let mut bytes = vec![0; 65536];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut prior = Vec::new();
    let narrow = Some(Rect::new(0., 0., 16., 32.));
    for clip in [None, narrow, None, Some(Rect::ZERO)] {
        let mut nodes = laid.nodes.to_vec();
        nodes[1].clip = clip;
        let view = Layout { nodes: &nodes, ..laid };
        let runs = [None, (!prior.is_empty()).then_some(prior.as_slice())];
        let cached = inuit_scene::viewport_record_buffer_cached(&screen, &view, &mut scratch, &runs).unwrap();
        let mut saved = Vec::new();
        let count = build_cached(&screen, &view, &mut Masks::default(), &mut NoPictures, &mut scratch,
            cached, &runs, &mut [0; 2], |starts, draws| saved.extend_from_slice(&draws[starts[1]..])).unwrap();
        let fresh = record_buffer(&screen, &view, &mut scratch).unwrap();
        let n = build(&screen, &view, &mut Masks::default(), &mut NoPictures, &mut scratch, fresh).unwrap();
        assert_eq!(cached[..count], fresh[..n]);
        assert_eq!(saved.len(), if clip.is_none() { 2 } else { usize::from(clip == narrow) });
        prior = saved;
    }
}

#[test]
fn a_saved_glyph_uses_the_current_rounded_clip_table() {
    let glyphs = [placed(1, 8., 8.)];
    let mut bytes = vec![0; 65536];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut starts = [0; 2];
    let mut glyph = Vec::new();
    let mut masks = Masks::default();
    let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
    build_cached(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out, &[], &mut starts,
        |starts, draws| glyph.extend_from_slice(&draws[starts[1]..])).unwrap();
    assert_eq!(glyph[0].clip_index(), 0);

    let mut tree = screen.nodes.to_vec();
    tree[0].style.clip = true;
    tree[0].style.corner_radius = 4.;
    let rounded = Screen { nodes: &tree, ..screen };
    let runs = [None, Some(glyph.as_slice())];
    let cached = inuit_scene::viewport_record_buffer_cached(&rounded, &laid, &mut scratch, &runs).unwrap();
    let count = build_cached(&rounded, &laid, &mut masks, &mut NoPictures, &mut scratch, cached,
        &runs, &mut starts, |_, _| {}).unwrap();
    assert_eq!((cached[starts[1]].clip_index(), masks.0), (1, 1));
    let fresh = record_buffer(&rounded, &laid, &mut scratch).unwrap();
    let n = build(&rounded, &laid, &mut masks, &mut NoPictures, &mut scratch, fresh).unwrap();
    assert_eq!(cached[..count], fresh[..n]);
}

#[test]
fn a_pen_and_its_box_can_both_be_outside_while_ink_overhangs_the_edge() {
    let glyphs = [placed(2, 0., 4.), placed(2, 1., 4.), placed(1, 0., 4.)];
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut nodes = laid.nodes.to_vec();
    nodes[1].rect.x = 143.;
    nodes[1].text_origin.0 = 143.;
    let laid = Layout { nodes: &nodes, ..laid };
    let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
    let n = build(&screen, &laid, &mut Masks::default(), &mut NoPictures, &mut scratch, out).unwrap();
    assert_eq!(n, 2);
    assert_eq!(out[1].rect, [63., 0., 4., 4.]);
}

#[test]
fn an_empty_clip_needs_neither_a_mask_nor_paragraph_storage() {
    let glyphs = [placed(1, 0., 8.); 6000];
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut nodes = laid.nodes.to_vec();
    nodes[1].clip = Some(Rect::ZERO);
    let laid = Layout { nodes: &nodes, ..laid };
    let mut masks = Masks::default();
    let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
    assert_eq!(out.len(), 1);
    let n = build(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out).unwrap();
    assert_eq!((n, masks.0), (1, 0));
}

#[test]
fn transformed_text_uses_local_bounds_and_its_group_obeys_the_outer_clip() {
    let glyphs = [placed(1, 100., 8.), placed(1, 140., 8.)];
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let (screen, laid) = paragraph(&mut scratch, &glyphs);
    let mut tree = screen.nodes.to_vec();
    tree[1].style.scale = [0.5, 1.];
    tree[1].style.origin = [0., 0.];
    let screen = Screen { nodes: &tree, ..screen };
    let mut nodes = laid.nodes.to_vec();
    nodes[1].rect = Rect::new(0., 0., 160., 32.);
    for clipped in [false, true] {
        nodes[0].clip = clipped.then_some(Rect::ZERO);
        let laid = Layout { nodes: &nodes, paint_indices: &[0, 1], ..laid };
        let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
        let mut masks = Masks::default();
        let n = build(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out).unwrap();
        validate_effects(&out[..n]).unwrap();
        if clipped {
            assert!(out.len() <= 1);
            assert_eq!(masks.0, 0);
            assert!(!out[..n].iter().any(|r| r.operation() == op::BEGIN));
        } else {
            assert_eq!(n, 4);
            assert_eq!(out[2].operation(), op::BLIT);
            assert_eq!(out[2].rect, [100., 4., 4., 4.]);
        }
    }
}

#[test]
fn a_clipped_list_branch_does_not_consume_the_next_siblings_run() {
    let ir = br#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"height":12,"overflowHidden":true},
         "children":[{"kind":"text","content":"X"}]},
        {"kind":"text","content":"Y"}
    ]}"#;
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, None, 1., &mut scratch).unwrap();
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let laid = layout(&screen, 64., 64., &mut SingleFace(&face), &mut scratch).unwrap();
    let mut nodes = laid.nodes.to_vec();
    let child = screen.nodes[1].first_child as usize;
    nodes[1].clip = Some(Rect::new(0., -40., 64., 12.));
    nodes[child].clip = nodes[1].clip;
    let laid = Layout { nodes: &nodes, ..laid };
    let out = record_buffer(&screen, &laid, &mut scratch).unwrap();
    let mut starts = [0; 4];
    let mut masks = Masks::default();
    let n = build_cached(&screen, &laid, &mut masks, &mut NoPictures, &mut scratch, out, &[], &mut starts, |_, _| {}).unwrap();
    assert_eq!((n, masks.0, out.len()), (2, 1, 2));
    assert_eq!(out[1].operation(), op::BLIT);
    assert_eq!(starts[child], starts.get(child + 1).copied().unwrap_or(n));
}
