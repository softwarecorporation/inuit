//! Run in release mode from the workspace root, passing the companion IR path.
//! Render, export and paint time the C calls. For the split inside export,
//! replay its stages with a clock around each mask request (including lookup).
use inuit_abi::*;
use inuit_core::scratch::{Full, Scratch};
use inuit_scene::{DrawRecord, ImageSource};
use inuit_text::{Face, GlyphMask, MaskSource, ScratchMasks, SingleFace};
use std::{
    fs,
    hint::black_box,
    time::{Duration, Instant},
};

struct Timed<'a, 'f>(ScratchMasks<'a, 'f>, Duration);
impl<'a> MaskSource<'a> for Timed<'a, '_> {
    fn mask(&mut self, g: u16, px: f32, w: u16, _: inuit_core::tree::Family, s: &mut Scratch<'a>) -> Result<GlyphMask, Full> {
        let t = Instant::now();
        let mask = self.0.mask(g, px, w, inuit_core::tree::Family::Sans, s);
        self.1 += t.elapsed();
        mask
    }
}
struct NoImages;
impl ImageSource for NoImages {
    fn image(&mut self, _: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

fn main() {
    let font = fs::read("/System/Library/Fonts/Supplemental/Arial.ttf").unwrap();
    let companion = std::env::args().nth(1).expect("path to companion IR");
    let data = "examples/companion/context.json";
    for (name, path, ctx, w, h, scale, from, to) in [
        ("companion", companion.as_str(), data, 390, 844, 2, "Remind me", "Remind me!"),
        ("replacement", companion.as_str(), data, 390, 844, 2, "Next track", "Last track"),
        ("keycap", "examples/keycap/keycap.v7.json", "examples/keycap/selected.json", 64, 24, 1, "Ctrl", "Alt"),
    ] {
        let ir = fs::read(path).unwrap();
        let context = fs::read(ctx).unwrap();
        let changed = std::str::from_utf8(&context).unwrap().replace(from, to);
        assert_ne!(context, changed.as_bytes());
        let mut retained = vec![0; 2 << 20];
        let mut cache = RenderCache { data: retained.as_mut_ptr(), len: retained.len() as u32, ..Default::default() };
        if std::env::args().any(|arg| arg == "--immutable-font") {
            cache.font_revision = 1;
        }
        let mut targets = [vec![0; w * h * scale * scale * 4], vec![0; w * h * scale * scale * 4]];
        let mut memory = vec![0; 16 << 20];
        let mut pixels = vec![0; w * h * scale * scale * 4];
        let mut replay = pixels.clone();
        let mut samples = Vec::new();
        for frame in 0..36 {
            pixels.fill(0);
            replay.fill(0);
            let mut req = RenderRequest {
                view_ir: ir.as_ptr(),
                view_ir_len: ir.len() as u32,
                context: context.as_ptr(),
                context_len: context.len() as u32,
                width: w as f32,
                height: h as f32,
                scale: scale as f32,
                font: font.as_ptr(),
                font_len: font.len() as u32,
                font_index: 0,
                scratch: memory.as_mut_ptr(),
                scratch_len: memory.len() as u32,
                pixels: pixels.as_mut_ptr(),
                stride: (4 * w * scale) as u32,
            };
            // SAFETY: zero is valid for all numeric fields. All pointed-to buffers
            // live through their calls and output buffers are disjoint.
            let mut report: RenderReport = unsafe { std::mem::zeroed() };
            let mut scene: SceneExport = unsafe { std::mem::zeroed() };
            let t = Instant::now();
            assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
            let render = t.elapsed();
            let t = Instant::now();
            assert_eq!(unsafe { inuit_export_scene(&req, &mut scene) }, OK);
            let export = t.elapsed();
            assert_eq!(scene.pictures, 0);
            let paint = PaintRequest {
                records: memory[scene.record_offset as usize..].as_ptr(),
                records_len: scene.records * 64,
                pages: memory[scene.page_offset as usize..].as_ptr().cast(),
                masks: scene.masks,
                pictures: 0,
                base: memory.as_ptr(),
                base_len: req.scratch_len,
                pixels: replay.as_mut_ptr(),
                stride: req.stride,
                width: scene.width,
                height: scene.height,
            };
            let mut count = 0;
            let t = Instant::now();
            assert_eq!(unsafe { inuit_paint(&paint, &mut count) }, OK);
            let paint = t.elapsed();
            assert!(count > 0 && count == report.records && pixels == replay);
            // Alternate targets to force a complete repaint with warm text.
            let cached = &mut targets[frame % 2];
            req.pixels = cached.as_mut_ptr();
            let t = Instant::now();
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
            let warm = t.elapsed();
            assert!(cache.reused == 0 && *cached == pixels);
            if frame != 0 {
                assert_eq!((cache.rasterized, cache.measured), (0, 0));
            }
            let t = Instant::now();
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
            let hit = t.elapsed();
            assert!(cache.reused == 1 && *cached == pixels);
            req.context = changed.as_ptr();
            req.context_len = changed.len() as u32;
            let t = Instant::now();
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
            let change = t.elapsed();
            assert!(cache.reused == 0 && cache.repainted > 0 && *cached != pixels);
            let area = cache.repainted;
            pixels.fill(0);
            req.pixels = pixels.as_mut_ptr();
            assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
            assert!(*cached == pixels);
            let s = &mut Scratch::new(&mut memory);
            let t = Instant::now();
            let screen = inuit_core::read_view_ir(&ir, Some(&context), req.scale, s).unwrap();
            let read = t.elapsed();
            let face = Face::new(&font, 0, 400).unwrap();
            let t = Instant::now();
            let laid =
                inuit_layout::layout(&screen, scene.width as f32, scene.height as f32, &mut SingleFace(&face), s)
                    .unwrap();
            let layout = t.elapsed();
            let records = s.filled(screen.nodes.len() * 32 + 64, DrawRecord::fill([0.0; 4], [0.0; 4], 0)).unwrap();
            let mut masks = Timed(ScratchMasks::new(&face, s).unwrap(), Duration::ZERO);
            let t = Instant::now();
            let n = inuit_scene::build(&screen, &laid, &mut masks, &mut NoImages, s, records).unwrap();
            let build = t.elapsed() - masks.1;
            assert_eq!(n, count as usize);
            black_box(&records[..n]);
            black_box(masks.0.pages());
            // Time the painter alone with stable mask indices and flat lists.
            let next = inuit_core::read_view_ir(&ir, Some(changed.as_bytes()), req.scale, s).unwrap();
            let layout2 = inuit_layout::layout(&next, laid.width, laid.height, &mut SingleFace(&face), s).unwrap();
            let out = s.filled(records.len(), DrawRecord::fill([0.0; 4], [0.0; 4], 0)).unwrap();
            let m = inuit_scene::build(&next, &layout2, &mut masks.0, &mut NoImages, s, out).unwrap();
            let mut target = inuit_soft::Target { pixels: &mut replay, stride: req.stride as usize, width: scene.width, height: scene.height };
            let t = Instant::now();
            let painted = inuit_soft::repaint(Some(&records[..n]), &out[..m], &(masks.0.pages(), &[][..]), &mut target);
            let repaint = t.elapsed();
            if n == m { assert_eq!(area, painted); }
            assert!(replay == pixels);
            samples.push([read, layout, build, masks.1, paint, export, render, warm, hit, change, repaint]);
            if frame == 35 {
                let bytes = capacity(&mut req, &mut report, &mut cache, &mut retained, &context, changed.as_bytes());
                println!("{name} cache={bytes} bytes, damage={area} pixels, flat={painted}");
            }
        }
        print!("{name} median us (31 samples):");
        let samples = &mut samples[5..];
        for (i, label) in
            ["read", "layout", "records", "masks", "paint", "export", "render", "warm", "hit", "change", "flat-repaint"].iter().enumerate()
        {
            samples.sort_unstable_by_key(|row| row[i]);
            print!(" {label}={:.3}", samples[15][i].as_secs_f64() * 1e6);
        }
        println!();
    }
}

// Find a working capacity outside the timed samples, including the edit.
fn capacity(req: &mut RenderRequest, report: &mut RenderReport, cache: &mut RenderCache, bytes: &mut [u8], before: &[u8], after: &[u8]) -> u32 {
    let (mut low, mut high) = (0, cache.len);
    while low < high {
        cache.len = low + (high - low) / 2;
        bytes[..cache.len as usize].fill(0);
        let fits = [before, after].into_iter().all(|ctx| {
            req.context = ctx.as_ptr();
            req.context_len = ctx.len() as u32;
            // SAFETY: all original buffers are live, with a shorter cache.
            match unsafe { inuit_render_cached(req, report, cache) } {
                OK => true,
                NO_ROOM if cache.needed > cache.len && cache.needed == report.needed => false,
                code => panic!("unexpected result {code}, needed {}", report.needed),
            }
        });
        if fits { high = cache.len; } else { low = cache.len + 1; }
    }
    high
}
