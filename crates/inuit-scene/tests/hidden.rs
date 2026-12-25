//! Only solid coverage of the whole screen can hide its background.

use inuit_core::read_view_ir;
use inuit_core::scratch::Scratch;
use inuit_core::theme::SCREEN_BACKGROUND;
use inuit_layout::layout;
use inuit_scene::{DrawRecord, ImageSource, build, build_cached, op};
use inuit_text::{Face, ScratchMasks, SingleFace};

const SCREEN: [f32; 4] = [0.0, 0.0, 64.0, 48.0];

struct NoPictures;

impl ImageSource for NoPictures {
    fn image(&mut self, _name: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

fn draw(fields: &str) -> Vec<DrawRecord> {
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column",{fields}}}]}}"#);
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(ir.as_bytes(), None, 1.0, &mut scratch).unwrap();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let layout = layout(&screen, 64.0, 48.0, &mut SingleFace(&face), &mut scratch).unwrap();
    let mut masks = ScratchMasks::new(&face, &mut scratch).unwrap();
    let mut records = vec![DrawRecord::fill([0.0; 4], [0.0; 4], 0); 4];
    let count = build(
        &screen,
        &layout,
        &mut masks,
        &mut NoPictures,
        &mut scratch,
        &mut records,
    )
    .unwrap();
    records.truncate(count);
    records
}

fn background() -> DrawRecord {
    DrawRecord::fill(SCREEN, SCREEN, SCREEN_BACKGROUND)
}

fn cover() -> DrawRecord {
    DrawRecord::fill(SCREEN, SCREEN, 0x123456ff)
}

#[test]
fn a_cover_can_return_to_the_rightmost_origin_after_a_leftward_step() {
    let tile = |x, color| DrawRecord::fill([x, 0., 8., 8.], SCREEN, color);
    let mut records = [tile(0., 1), tile(16., 2), tile(8., 3), tile(16., 0x123456ff)];
    let mut starts = [0, 1, 2, 3];
    let count = inuit_scene::compact(&mut records, &mut starts);
    assert_eq!(&records[..count], &[tile(0., 1), tile(8., 3), tile(16., 0x123456ff)]);
    assert_eq!(starts, [0, 1, 1, 2]);
}

#[test]
fn a_reverse_cover_can_end_exactly_on_both_earliest_edges() {
    let first = DrawRecord::fill([8., 8., 8., 8.], SCREEN, 0x123456ff);
    let other = DrawRecord::fill([24., 24., 8., 8.], SCREEN, 0x234567ff);
    let glyph = DrawRecord { op: op::BLIT, ..first };
    for (width, height, kept) in [(15., 16., 4), (16., 15., 4), (16., 16., 3)] {
        let last = DrawRecord::fill([0., 0., width, height], SCREEN, 0x345678ff);
        let mut records = [first, other, last, glyph];
        let mut starts = [0, 1, 2, 3];
        let count = inuit_scene::compact(&mut records, &mut starts);
        assert_eq!(count, kept);
        assert_eq!(&records[..count], &[first, other, last, glyph][4 - kept..]);
        assert_eq!(starts[3], kept - 1);
    }
}

#[test]
fn a_transparent_input_emits_only_its_visible_border() {
    let plain = draw(
        r#""children":[{"kind":"input","bind":"query","style":{"width":50,"height":32,"backgroundColor":"transparent"}}]"#,
    );
    assert_eq!(plain, [background()]);
    let framed = draw(
        r##""children":[{"kind":"input","bind":"query","style":{"width":50,"height":32,"backgroundColor":"#12345600","borderColor":"#ff0000ff","borderWidth":1}}]"##,
    );
    assert_eq!(framed.len(), 2);
    assert_eq!(framed[1].border, 1.0);
    assert_eq!(framed[1].extra, 0xff0000ff);
}

#[test]
fn a_sheet_hides_only_whole_glyphs_and_moving_it_restores_them() {
    use inuit_core::math::Rect;
    let ir = br##"{"version":7,"root":[{"kind":"text","content":"HH"},
        {"kind":"stack","axis":"column","style":{"height":10,"backgroundColor":"#123456ff"}}]}"##;
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, None, 1.0, &mut scratch).unwrap();
    let face = Face::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf"),
        0,
        400,
    )
    .unwrap();
    let laid = layout(&screen, 64.0, 48.0, &mut SingleFace(&face), &mut scratch).unwrap();
    let mut masks = ScratchMasks::new(&face, &mut scratch).unwrap();
    let mut draw = |clip, previous: Option<&[DrawRecord]>| {
        let mut nodes = laid.nodes.to_vec();
        nodes[2].rect = Rect::new(0., 0., 64., 48.);
        nodes[2].clip = Some(clip);
        let mut records = [background(); 4];
        let mut starts = [0; 3];
        let n = build_cached(
            &screen,
            &inuit_layout::Layout {
                nodes: &nodes,
                ..laid
            },
            &mut masks,
            &mut NoPictures,
            &mut scratch,
            &mut records,
            &[None, previous, None],
            &mut starts,
        )
        .unwrap();
        assert_eq!(records[n - 1].color, cover().color);
        records[starts[1]..starts[2]].to_vec()
    };
    let aside = Rect::new(60., 0., 4., 48.);
    let both = draw(aside, None);
    assert_eq!(both.len(), 2);
    assert!(both.iter().all(|r| r.op == op::BLIT));
    let [x, y, w, h] = both[0].rect;
    assert_eq!(draw(Rect::new(x, y, w - 1., h), None), both);
    let one = draw(Rect::new(x, y, w, h), None);
    assert_eq!(one, [both[1]]);
    assert_eq!(draw(aside, Some(&one)), both);
    assert!(draw(Rect::new(0., 0., 64., 48.), None).is_empty());
}

#[test]
fn an_opaque_cover_drops_the_screen_background() {
    let records = draw(r##""style":{"width":64,"height":48,"backgroundColor":"#123456ff"}"##);
    assert_eq!(records, [cover()]);
}

#[test]
fn a_cached_background_returns_when_the_cover_moves() {
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"width":64,"height":48,"backgroundColor":"#123456ff"}}]}"##;
    let mut bytes = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, None, 1.0, &mut scratch).unwrap();
    let face = Face::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf"),
        0,
        400,
    )
    .unwrap();
    let mut laid = layout(&screen, 64.0, 48.0, &mut SingleFace(&face), &mut scratch).unwrap();
    let mut masks = ScratchMasks::new(&face, &mut scratch).unwrap();
    let mut starts = [0; 2];
    let mut records = [background(); 2];
    let n = build_cached(
        &screen,
        &laid,
        &mut masks,
        &mut NoPictures,
        &mut scratch,
        &mut records,
        &[],
        &mut starts,
    )
    .unwrap();
    assert_eq!(&records[..n], &[cover()]);
    assert_eq!(starts, [0, 0]);

    let mut nodes = laid.nodes.to_vec();
    nodes[1].rect.x += 1.0;
    laid.nodes = &nodes;
    let previous = [Some(&records[starts[0]..starts[1]]), None];
    let mut next = [cover(); 2];
    let n = build_cached(
        &screen,
        &laid,
        &mut masks,
        &mut NoPictures,
        &mut scratch,
        &mut next,
        &previous,
        &mut starts,
    )
    .unwrap();
    assert_eq!(n, 2);
    assert_eq!(starts, [0, 1]);
    assert_eq!(next[0], background());
    assert_eq!(next[1].rect[0], 1.0);
}

#[test]
fn a_partial_cover_keeps_the_background() {
    let records = draw(r##""style":{"width":63,"height":48,"backgroundColor":"#123456ff"}"##);
    let mut partial = cover();
    partial.rect[2] = 63.0;
    assert_eq!(records, [background(), partial]);
}

#[test]
fn a_translucent_cover_keeps_the_background() {
    let records = draw(r##""style":{"width":64,"height":48,"backgroundColor":"#123456fe"}"##);
    let mut translucent = cover();
    translucent.color = 0x123456fe;
    assert_eq!(records, [background(), translucent]);
}

#[test]
fn a_narrower_clip_keeps_the_background() {
    let records = draw(
        r##""style":{"width":32,"height":48,"overflowHidden":true},
        "children":[{"kind":"stack","axis":"column","style":{"width":64,"height":48,"backgroundColor":"#123456ff"}}]"##,
    );
    let mut clipped = cover();
    clipped.clip[2] = 32.0;
    assert_eq!(records, [background(), clipped]);
}

#[test]
fn a_rounded_cover_keeps_the_background() {
    let records = draw(
        r##""style":{"width":64,"height":48,
        "backgroundColor":"#123456ff","cornerRadius":4}"##,
    );
    let mut rounded = cover();
    rounded.detail = [4.0; 4];
    assert_eq!(records, [background(), rounded]);
}

#[test]
fn a_bordered_cover_keeps_the_background() {
    let records = draw(
        r##""style":{"width":64,"height":48,
        "backgroundColor":"#123456ff","borderWidth":2,"borderColor":"#cc3333ff"}"##,
    );
    let mut bordered = cover();
    bordered.border = 2.0;
    bordered.extra = 0xcc3333ff;
    assert_eq!(records, [background(), bordered]);
}

#[test]
fn a_fractional_cover_keeps_the_background() {
    let records = draw(r##""style":{"width":64.5,"height":48,"backgroundColor":"#123456ff"}"##);
    let mut fractional = cover();
    fractional.rect[2] = 64.5;
    assert_eq!(records, [background(), fractional]);
}

#[test]
fn two_panels_can_hide_a_background_but_not_across_a_one_pixel_gap() {
    let left = DrawRecord::fill([0., 0., 21., 48.], SCREEN, 0x765432ff);
    let mut right = DrawRecord::fill([21., 0., 43., 48.], SCREEN, 0x123456ff);
    let mut records = [background(), left, right];
    assert_eq!(inuit_scene::compact(&mut records, &mut []), 2);
    assert_eq!(records[..2], [left, right]);
    right.rect = [22., 0., 42., 48.];
    let mut records = [background(), left, right];
    assert_eq!(inuit_scene::compact(&mut records, &mut []), 3);
    assert_eq!(records, [background(), left, right]);
}
