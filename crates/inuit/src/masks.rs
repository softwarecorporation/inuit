//! Rasterize cold outlines in parallel; scene traversal still owns packing.

use inuit_core::{math::Rect, scratch::Scratch, tree::Screen};
use inuit_layout::Layout;
use inuit_text::{Atlas, atlas::{Prepared, RasterJob}};
use std::thread;

const MIN_COLD: usize = 32;

pub(super) fn prepare<'a, 'f>(atlas: &'a mut Atlas<'f>, screen: &Screen<'_>, layout: &Layout<'_>) -> Prepared<'a, 'f> {
    if !atlas.pages().is_empty() { return atlas.prepare(); }
    let mut masks = atlas.prepare();
    let view = Rect::new(0., 0., layout.width, layout.height);
    // Transformed layers have their own viewport. Let the scene handle them.
    if screen.nodes.iter().any(|node| node.style.transformed()) { return masks; }
    for (node, laid) in screen.nodes.iter().zip(layout.nodes) {
        let Some(text) = laid.text else { continue };
        let Some(visible) = view.intersect(laid.clip.unwrap_or(view)) else { continue };
        if visible.intersect(laid.rect).is_none() { continue; }
        let mut cells = text.cells.iter().peekable();
        for (index, glyph) in text.glyphs.iter().enumerate() {
            while cells.peek().is_some_and(|cell| cell.glyph_end <= index) { cells.next(); }
            let style = &node.style;
            let (px, weight, family, axes) = match cells.peek().and_then(|cell| node.inline.get(cell.span)) {
                Some(span) => (span.font_size, span.font_weight, span.family, span.axes),
                None => (style.font_size, style.font_weight, style.family, style.axes),
            };
            let x = laid.text_origin.0 + glyph.x;
            let y = laid.text_origin.1 + glyph.baseline;
            if visible.inflated(px, px).contains(x, y) {
                masks.add(glyph, px, weight, family, axes);
            }
        }
    }
    masks.run(MIN_COLD, parallel);
    masks
}

fn parallel(jobs: &mut [RasterJob<'_, '_>]) {
    if !thread::available_parallelism().is_ok_and(|n| n.get() > 1) { return; }
    let (left, right) = jobs.split_at_mut(jobs.len() / 2);
    thread::scope(|scope| {
        // The caller is the second worker. If spawning fails, leave the
        // batch untouched and the scene will rasterize it normally.
        if let Ok(worker) = thread::Builder::new().spawn_scoped(scope, move || rasterize(left)) {
            rasterize(right);
            if let Err(payload) = worker.join() { std::panic::resume_unwind(payload); }
        }
    });
}

fn rasterize(jobs: &mut [RasterJob<'_, '_>]) {
    let mut buffer = vec![0; 64 * 1024];
    for job in jobs {
        let _ = job.rasterize(&mut Scratch::new(&mut buffer));
    }
}

#[test]
fn cold_batch_matches_serial_pages_and_hot_batch_skips_workers() {
    use inuit_core::tree::{Family, FontAxes};
    use inuit_text::{Face, MaskSource, Placed};

    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let glyphs: Vec<_> = ('!'..='~').map(|ch| Placed {
        glyph: face.glyph(ch), fallback: 0, x: 0., baseline: 0.,
    }).collect();
    let mut atlas = Atlas::new(font, 0, 64);
    let mut serial = Atlas::new(font, 0, 64);
    let mut buffer = vec![0; 64 * 1024];
    for cold in [true, false] {
        let mut masks = atlas.prepare();
        for glyph in &glyphs { masks.add(glyph, 20., 400, Family::Sans, FontAxes::default()); }
        let mut scheduled = false;
        masks.run(MIN_COLD, |jobs| {
            scheduled = true;
            parallel(jobs);
        });
        assert_eq!(scheduled, cold);
        for glyph in glyphs.iter().rev() {
            let expected = serial.placed_mask(glyph, 20., 400, Family::Sans, &mut Scratch::new(&mut buffer)).unwrap();
            let actual = masks.placed_mask(glyph, 20., 400, Family::Sans, &mut Scratch::new(&mut buffer)).unwrap();
            assert_eq!(actual, expected);
        }
        assert_eq!(atlas.pages(), serial.pages());
    }
}
