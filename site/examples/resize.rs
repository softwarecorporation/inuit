//! Draw the downloadable screen through the freestanding guest interface.
use inuit_abi::{
    OK, PaintRequest, RenderReport, RenderRequest, SceneExport, inuit_export_scene, inuit_paint,
    inuit_render,
};
use inuit_scene::{DrawRecord, op, split_effects};
use std::{cell::RefCell, ptr};

const VIEW: &[u8] = include_bytes!("../target/solstice.ir");
const GEIST: &[u8] = include_bytes!("../../examples/fonts/Geist-Regular.ttf");

thread_local! {
    static SCRATCH: RefCell<Vec<u8>> = RefCell::new(vec![0; 1024 * 1024]);
    static IMAGE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn resize(width: u32, height: u32, separate: bool) -> *const u8 {
    if !(224..=760).contains(&width) || !(224..=440).contains(&height) {
        return ptr::null();
    }
    IMAGE.with_borrow_mut(|image| {
        let stride = width * 2 * 4;
        let bytes = (stride * height * 2) as usize;
        image.resize(if separate { 3 * bytes } else { bytes }, 0);
        let drawn = SCRATCH.with_borrow_mut(|scratch| {
            let mut request = RenderRequest {
                view_ir: VIEW.as_ptr(),
                view_ir_len: VIEW.len() as u32,
                context: ptr::null(),
                context_len: 0,
                width: width as f32,
                height: height as f32,
                scale: 2.,
                font: GEIST.as_ptr(),
                font_len: GEIST.len() as u32,
                font_index: 0,
                scratch: scratch.as_mut_ptr(),
                scratch_len: scratch.len() as u32,
                pixels: ptr::null_mut(),
                stride,
            };
            if separate {
                // SAFETY: the same scratch, view and font as the full render.
                return unsafe { draw_layers(&request, image) };
            }
            request.pixels = image.as_mut_ptr();
            let mut report = RenderReport::default();
            // SAFETY: the two exclusive buffers are disjoint, cover the 2× frame and
            // scratch lengths above, and remain borrowed until the call returns.
            let code = unsafe { inuit_render(&request, &mut report) };
            code == OK && report.warnings == 0
        });
        if !drawn {
            return ptr::null();
        }
        for pixel in image.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            if !separate {
                pixel[3] = 255;
            }
        }
        image.as_ptr()
    })
}

// Solstice draws paper, a gradient, rectangles and finally the glyph masks.
// Keep the guest's positions, clips, mask pages and gradient table intact.
unsafe fn draw_layers(request: &RenderRequest, image: &mut [u8]) -> bool {
    // SAFETY: SceneExport holds only integers and floats. The caller keeps the
    // template, font and exclusive scratch buffer live for the entire export.
    let mut scene: SceneExport = unsafe { std::mem::zeroed() };
    if unsafe { inuit_export_scene(request, &mut scene) } != OK || scene.warnings != 0 {
        return false;
    }
    // SAFETY: the successful export placed these aligned records in scratch.
    let records = unsafe {
        std::slice::from_raw_parts(
            request
                .scratch
                .add(scene.record_offset as usize)
                .cast::<DrawRecord>(),
            scene.records as usize,
        )
    };
    let (draws, effects) = split_effects(records);
    let Some((paper, content)) = draws.split_first() else {
        return false;
    };
    let bytes = image.len() / 3;
    let mut selected = vec![*paper];
    for (operation, dst) in [op::EFFECT, op::RECT, op::BLIT]
        .into_iter()
        .zip(image.chunks_exact_mut(bytes))
    {
        selected.extend(content.iter().filter(|r| r.operation() == operation));
        selected.extend_from_slice(effects);
        let paint = PaintRequest {
            records: selected.as_ptr().cast(),
            records_len: std::mem::size_of_val(selected.as_slice()) as u32,
            pages: request
                .scratch
                .wrapping_add(scene.page_offset as usize)
                .cast(),
            masks: scene.masks,
            pictures: scene.pictures,
            base: request.scratch,
            base_len: request.scratch_len,
            pixels: dst.as_mut_ptr(),
            stride: request.stride,
            width: scene.width,
            height: scene.height,
        };
        // SAFETY: selected and the unmodified pages remain live. Each disjoint
        // destination holds one full 2× render, just like the original request.
        if unsafe { inuit_paint(&paint, ptr::null_mut()) } != OK {
            return false;
        }
        selected.truncate(selected.len() - effects.len());
    }
    // The painter blends into BGRX. Keep only the pixels each pass changed,
    // including the paper-colored strip that hides the bottom of the sun.
    let [r, g, b, _] = paper.color.to_be_bytes();
    let (sun, rest) = image.as_chunks_mut::<4>().0.split_at_mut(bytes / 4);
    let (water, time) = rest.split_at_mut(bytes / 4);
    for ((s, w), t) in sun.iter_mut().zip(water).zip(time) {
        s[3] = if s[..3] == [b, g, r] { 0 } else { 255 };
        w[3] = if w[..3] == s[..3] { 0 } else { 255 };
        t[3] = if t[..3] == w[..3] { 0 } else { 255 };
    }
    true
}

#[test]
fn the_three_sheets_reassemble_the_unmodified_guest_frame() {
    let count = 1520 * 600;
    let flat = resize(760, 300, false);
    assert!(!flat.is_null());
    // SAFETY: copy the 2× RGBA output before the next call reuses the buffer.
    let expected = unsafe { std::slice::from_raw_parts(flat.cast::<[u8; 4]>(), count) }.to_vec();
    let layers = resize(760, 300, true);
    assert!(!layers.is_null());
    // SAFETY: the three adjacent outputs remain live for this comparison.
    let pixels = unsafe { std::slice::from_raw_parts(layers.cast::<[u8; 4]>(), count * 3) };
    let (sun, rest) = pixels.split_at(count);
    let (water, clock) = rest.split_at(count);
    assert!(
        sun.iter()
            .zip(water)
            .any(|(s, w)| s[3] == 255 && w[3] == 255)
    );
    for (i, pixel) in expected.into_iter().enumerate() {
        let visible = [clock[i], water[i], sun[i]]
            .into_iter()
            .find(|p| p[3] == 255);
        assert_eq!(visible.unwrap_or([17, 17, 22, 255]), pixel, "pixel {i}");
    }
}
