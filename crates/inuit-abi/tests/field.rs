//! An input that names a transparent background draws no fill, so its text and
//! its placeholder can be told from the dark surface around them.

use inuit_abi::{inuit_render, RenderReport, RenderRequest, OK};

const SCREEN: &str = include_str!("../../../examples/dark-field/Search.v7.json");

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");

/// Draws the screen, 300 by 80 points at scale 2, with `query` as the text of
/// the input, and gives the pixels: blue, green and red for each.
fn draw(query: &str) -> (u32, RenderReport, Vec<u8>) {
    let context = format!(r#"{{"query":"{query}"}}"#);
    let mut scratch = vec![0u8; 256 * 1024];
    let mut pixels = vec![0u8; 600 * 160 * 4];
    let request = RenderRequest {
        view_ir: SCREEN.as_ptr(),
        view_ir_len: SCREEN.len() as u32,
        context: context.as_ptr(),
        context_len: context.len() as u32,
        width: 300.0,
        height: 80.0,
        scale: 2.0,
        font: FONT.as_ptr(),
        font_len: FONT.len() as u32,
        font_index: 0,
        scratch: scratch.as_mut_ptr(),
        scratch_len: scratch.len() as u32,
        pixels: pixels.as_mut_ptr(),
        stride: 600 * 4,
    };
    let mut report = RenderReport::default();
    // SAFETY: every buffer is alive and as long as its length says.
    let code = unsafe { inuit_render(&request, &mut report) };
    (code, report, pixels)
}

/// Blue, green and red of one pixel.
fn colour(pixels: &[u8], x: usize, y: usize) -> [u8; 3] {
    let at = (y * 600 + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

#[test]
fn an_input_with_no_fill_keeps_its_text_apart_from_a_dark_surface() {
    // The input in device pixels: 16 points of padding around it, 268 points
    // wide and 38 points tall.
    const LEFT: usize = 32;
    const TOP: usize = 32;
    const RIGHT: usize = 568;
    const BOTTOM: usize = 108;
    const SURFACE: [u8; 3] = [0x2e, 0x1e, 0x1e];

    // The query is drawn in its own colour. The placeholder is drawn fainter,
    // and must still be lighter than the surface.
    for (query, lightest_at_least) in [("files", 0xe0), ("", 0x50)] {
        let (code, report, pixels) = draw(query);
        assert_eq!((code, report.code, report.warnings), (OK, OK, 0));
        assert_eq!(colour(&pixels, 4, 4), SURFACE, "the surface is `#1e1e2e`");
        // A pixel of the input where no glyph is shows the surface: no fill
        // was drawn over it.
        assert_eq!(colour(&pixels, 540, 70), SURFACE, "the input has no fill");

        let mut apart = 0;
        let mut lightest = 0;
        for y in TOP..BOTTOM {
            for x in LEFT..RIGHT {
                let pixel = colour(&pixels, x, y);
                if pixel == SURFACE {
                    continue;
                }
                apart += 1;
                lightest = lightest.max(pixel[0]).max(pixel[1]).max(pixel[2]);
            }
        }
        let shown = if query.is_empty() { "the placeholder" } else { "the query" };
        assert!(apart > 300, "{shown}: only {apart} pixels of the input differ from the surface");
        assert!(
            lightest >= lightest_at_least,
            "{shown}: its lightest pixel is {lightest:#x}, under {lightest_at_least:#x}"
        );
    }
}
