//! Prepare SVG masks and rasterize cold glyph outlines before replay.

use inuit_core::{color::alpha, math::Rect, scratch::Scratch, tree::Screen};
use inuit_layout::Layout;
use inuit_scene::{DrawRecord, op};
use inuit_text::{Atlas, MaskPage, atlas::{Prepared, RasterJob}};
use std::thread;

/// A caller-owned monochrome SVG at one device scale. Keep it across tint changes.
pub struct SvgMask {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl SvgMask {
    /// Rasterize once, keeping the final alpha after overlapping shapes and groups.
    /// Returns `ImageError::NotSupported` if the mask buffer cannot be reserved.
    pub fn decode(bytes: &[u8], scale: f32, skipped: impl FnMut(&str)) -> Result<Self, inuit_image::ImageError> {
        let inuit_image::Image { width, height, pixels: rgba } = inuit_image::decode_svg(bytes, scale, skipped)?;
        let count = rgba.len() / 4;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(count)
            .map_err(|_| inuit_image::ImageError::NotSupported("SVG mask too large for picture memory"))?;
        pixels.resize(count, 0);
        inuit_inaug::svg_mask(&rgba, &mut pixels);
        Ok(Self { width, height, pixels })
    }

    /// Lend this page for replay. Change its mark when replacing the mask, not the tint.
    pub fn page(&self) -> MaskPage<'_> {
        MaskPage { width: self.width, height: self.height, pixels: &self.pixels }
    }

    /// Draw at an integer device origin with straight 0xRRGGBBAA ink.
    /// `page` indexes the mask pages, not the picture pages.
    pub fn blit(&self, page: u32, [x, y]: [i32; 2], clip: [f32; 4], color: u32) -> DrawRecord {
        let (w, h) = (self.width as f32, self.height as f32);
        DrawRecord { op: op::BLIT, rect: [x as f32, y as f32, w, h], clip, color,
            detail: [0., 0., w, h], extra: page, border: 0. }
    }
}

const MIN_COLD: usize = 32;

pub(super) fn prepare<'a, 'f>(atlas: &'a mut Atlas<'f>, screen: &Screen<'_>, layout: &Layout<'_>) -> Prepared<'a, 'f> {
    if !atlas.pages().is_empty() { return atlas.prepare(); }
    let mut masks = atlas.prepare();
    collect(&mut masks, screen, layout);
    masks.run(MIN_COLD, parallel);
    masks
}

fn collect(masks: &mut Prepared<'_, '_>, screen: &Screen<'_>, layout: &Layout<'_>) {
    let view = Rect::new(0., 0., layout.width, layout.height);
    // Transformed layers have their own viewport. Let the scene handle them.
    if screen.nodes.iter().any(|node| node.style.transformed()) { return; }
    let mut hidden = None;
    for (index, leaving) in inuit_layout::paint_order(screen.nodes, !layout.paint_indices.is_empty()) {
        if leaving {
            if hidden == Some(index) { hidden = None; }
            continue;
        }
        if hidden.is_some() { continue; }
        let node = &screen.nodes[index];
        if node.style.opacity == 0. {
            hidden = Some(index);
            continue;
        }
        let laid = &layout.nodes[index];
        let Some(text) = laid.text else { continue };
        let style = &node.style;
        if node.muted {
            if node.placeholder_color.is_some_and(|color| alpha(color) == 0) { continue; }
        } else if node.inline.is_empty() && alpha(style.color) == 0 { continue; }
        let Some(visible) = view.intersect(laid.clip.unwrap_or(view)) else { continue };
        if visible.intersect(laid.rect).is_none() { continue; }
        let mut cells = text.cells.iter().peekable();
        for (index, glyph) in text.glyphs.iter().enumerate() {
            while cells.peek().is_some_and(|cell| cell.glyph_end <= index) { cells.next(); }
            let (px, weight, family, axes) = match cells.peek().and_then(|cell| node.inline.get(cell.span)) {
                Some(span) if !node.muted && alpha(span.color) == 0 => continue,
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
fn cold_jobs_skip_hidden_ink_but_keep_visible_overrides() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = crate::Host::new(font.to_vec(), 0).unwrap();
    let ir = br##"{"version":7,"root":[
        {"kind":"text","content":"ABC","style":{"foregroundColor":"transparent"}},
        {"kind":"stack","axis":"column","style":{"opacity":0},"children":[{"kind":"text","content":"DEF"}]},
        {"kind":"text","style":{"foregroundColor":"transparent"},"parts":[
            {"kind":"literal","value":"G","style":{}},
            {"kind":"literal","value":"H","style":{"foregroundColor":"#ff000001"}}]},
        {"kind":"input","bind":"q","placeholder":"I","placeholderColor":"#00ff00","style":{"foregroundColor":"transparent"}},
        {"kind":"input","bind":"r","placeholder":"J","placeholderColor":"transparent"}
    ]}"##;
    let frame = host.frame(ir, b"{}", 240., 240., 1.).unwrap();
    let mut atlas = Atlas::new(font, 0, 64);
    let mut masks = atlas.prepare();
    collect(&mut masks, &frame.screen, &frame.layout);
    let mut count = 0;
    masks.run(1, |jobs| count = jobs.len());
    assert_eq!(count, 2, "only the visible span and placeholder need masks");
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
