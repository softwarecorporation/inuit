//! Only a solid rectangle covering the whole screen can hide its background.

use inuit_core::read_view_ir;
use inuit_core::scratch::Scratch;
use inuit_core::theme::SCREEN_BACKGROUND;
use inuit_layout::layout;
use inuit_scene::{DrawRecord, ImageSource, build, build_cached};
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
