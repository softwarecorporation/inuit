//! Draw the downloadable screen through the freestanding guest interface.
use inuit_abi::{OK, RenderReport, RenderRequest, inuit_render};
use std::{cell::RefCell, ptr};

const VIEW: &[u8] = include_bytes!("../target/solstice.ir");
const GEIST: &[u8] = include_bytes!("../../examples/fonts/Geist-Regular.ttf");

thread_local! {
    static SCRATCH: RefCell<Vec<u8>> = RefCell::new(vec![0; 1024 * 1024]);
    static IMAGE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn resize(width: u32, height: u32) -> *const u8 {
    if !(224..=760).contains(&width) || !(224..=440).contains(&height) {
        return ptr::null();
    }
    IMAGE.with_borrow_mut(|image| {
        let stride = width * 2 * 4;
        image.resize((stride * height * 2) as usize, 0);
        let mut report = RenderReport::default();
        let code = SCRATCH.with_borrow_mut(|scratch| {
            let request = RenderRequest {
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
                pixels: image.as_mut_ptr(),
                stride,
            };
            // SAFETY: the two exclusive buffers are disjoint, cover the 2× frame and
            // scratch lengths above, and remain borrowed until the call returns.
            unsafe { inuit_render(&request, &mut report) }
        });
        if code != OK || report.warnings != 0 {
            return ptr::null();
        }
        for pixel in image.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        image.as_ptr()
    })
}
