//! Run with `sh scripts/inuit-gles-test.sh` to inject errors below the desktop entry.
use super::{Output, Source, pack, vk};
use inuit_scene::{DrawRecord, op};
use inuit_text::{MaskPage, RgbaPage};
use std::ffi::CString;
use std::io::Write;

#[path = "../parity.rs"]
mod shared;
#[cfg(inuit_gles_window)]
#[path = "window.rs"]
mod window;

unsafe extern "C" {
    #[link_name = "gles-dispatch"]
    fn dispatch(request: *const usize, state: *mut usize) -> usize;
}

#[test]
fn retained_parity() {
    scenes(8, 0);
}

#[test]
fn refused_context() {
    const EGL_BAD_MATCH: usize = 0x3009;
    scenes(8, EGL_BAD_MATCH);
}

#[test]
fn missing_format() {
    // Mesa has no pbuffer config with 32 bits per colour component.
    const NO_MATCHING_CONFIG: usize = 15;
    scenes(32, NO_MATCHING_CONFIG);
}

fn compute_shader() -> CString {
    CString::new(
        include_str!("../../src/paint.comp")
            .replacen("#version 450", "#version 310 es", 1)
            .replacen("set = 0, ", "", 1),
    )
    .unwrap()
}

fn scenes(bits: i32, expected_status: usize) {
    let expect_refusal = expected_status != 0;
    let mut pixels = std::fs::File::create_new(std::env::var_os("INUIT_GLES_PIXELS").unwrap()).unwrap();
    let shader = compute_shader();
    let attrs = [0x3098i32, 3, 0x30fb, 1, 0x3038];
    // EGL_PBUFFER_BIT, EGL_OPENGL_ES3_BIT, then minimum R, G, B, A sizes.
    let format = [0x3033, 1, 0x3040, 0x40, 0x3024, bits, 0x3023, bits, 0x3022, bits, 0x3021, bits, 0x3038];
    let mut state = [0usize; 5]; // display, context, allocated bytes, dispatch count, precise
    let mut probe_precision = true;
    let mut render = |source: &Source<'_>, width: u32, height: u32, retry: bool| {
        let bytes = (width * height * 4) as usize;
        let output = Output { width, height, transform: vk::SurfaceTransformFlagsKHR::IDENTITY };
        let frame = pack(source, output, 32 << 20).unwrap();
        let draws = inuit_scene::split_effects(source.records).0;
        assert_eq!(!frame.passes.is_empty(), draws.iter().any(|r| r.operation() == op::BEGIN && r.extra != 0));
        let mut pixels = vec![0xa5u8; bytes];
        let mut request = [
            shader.as_ptr() as usize,
            attrs.as_ptr() as usize,
            frame.words.as_ptr() as usize,
            frame.bytes as usize,
            width.div_ceil(8) as usize,
            height.div_ceil(8) as usize,
            frame.words.len() * 4,
            bytes,
            frame.passes.as_ptr() as usize,
            frame.passes.len(),
            0,
            format.as_ptr() as usize,
            pixels.as_mut_ptr() as usize,
            0,
            c"GL_EXT_gpu_shader5".as_ptr() as usize,
            c"GL_OES_gpu_shader5".as_ptr() as usize,
        ];
        // SAFETY: shader, attributes, input/output and passes stay live and unmoved
        // through synchronous calls. The same thread owns all five state words.
        if probe_precision && draws.iter().any(|r| r.operation() == op::MESH) {
            // Simulate a context without either precise extension, then retry
            // on a fresh context with the actual extension names.
            probe_precision = false;
            let dispatched = state[3];
            assert_eq!(unsafe { dispatch(std::ptr::null(), state.as_mut_ptr()) }, 0);
            let mut unsupported = request;
            unsupported[14..].fill(c"GL_MISSING_gpu_shader5".as_ptr() as usize);
            assert_eq!(unsafe { dispatch(unsupported.as_ptr(), state.as_mut_ptr()) }, 17);
            assert_eq!(state, [0, 0, 0, dispatched, 0]);
            assert!(pixels.iter().all(|&byte| byte == 0xa5));
        }
        if retry {
            let dispatched = state[3];
            request[10] = usize::MAX; // negative glBufferSubData offset
            assert_eq!(unsafe { dispatch(request.as_ptr(), state.as_mut_ptr()) }, 0x501);
            assert_eq!(state, [0, 0, 0, dispatched, 0]);
            assert!(pixels.iter().all(|&byte| byte == 0xa5));
            request[10] = 0;
            request[13] = 1; // A lost context must still repaint.
        }
        let before = state;
        let status = unsafe { dispatch(request.as_ptr(), state.as_mut_ptr()) };
        assert_eq!(status, expected_status, "{width}x{height}");
        if expect_refusal {
            assert_eq!(state, [0; 5]);
            assert!(pixels.iter().all(|&byte| byte == 0xa5));
            return None;
        }
        assert_eq!(state[3] - before[3], frame.passes.len().max(1));
        assert!(state[..4].iter().all(|&word| word != 0));
        if before[0] != 0 {
            assert_eq!(state[..2], before[..2]);
        }
        assert_eq!(state[2], before[2].max(frame.bytes as usize));
        eprintln!("{width}x{height}: {} dispatches, {} bytes retained", state[3] - before[3], state[2]);
        // A repeat reads the existing result even if a fresh upload would fail.
        let mut replay = vec![0xa5u8; bytes];
        request[10] = usize::MAX;
        request[12] = replay.as_mut_ptr() as usize;
        request[13] = 1;
        let retained = state;
        assert_eq!(unsafe { dispatch(request.as_ptr(), state.as_mut_ptr()) }, 0);
        assert_eq!(state, retained);
        assert!(replay == pixels);
        Some(crate::Picture { width, height, pixels })
    };
    // Change pages at the same size, grow for a blur, shrink, fail and retry.
    for (index, width) in [17u32, 17, 37, 17, 37, 17].into_iter().enumerate() {
        let height = 13;
        let screen = [0., 0., width as f32, height as f32];
        let tint = (index * 43) as u8;
        let fill = DrawRecord::fill(screen, screen, 0x284060ff);
        let mut records = vec![fill];
        if width == 37 {
            records.push(DrawRecord { op: op::BEGIN, extra: 1, border: 1., ..DrawRecord::fill(screen, screen, 1) });
        }
        records.push(DrawRecord { op: op::IMAGE, rect: [1., 1., 14., 8.], detail: [0., 0., 2., 1.], ..fill });
        records.push(DrawRecord {
            op: op::BLIT,
            color: 0xffcc44ff,
            rect: [4., 10., 5., 1.],
            detail: [0., 0., 5., 1.],
            ..fill
        });
        if width == 37 {
            records.push(DrawRecord::end());
        }
        let source = Source {
            records: &records,
            marks: &[],
            masks: &[MaskPage { width: 5, height: 1, pixels: &[255, 120, tint, 211, 255] }],
            pictures: &[RgbaPage { width: 2, height: 1, pixels: &[tint, 100, 200, 255, 0, 250, 127, 119] }],
        };
        let bytes = (width * height * 4) as usize;
        let picture = render(&source, width, height, !expect_refusal && index == 4);

        // On refusal this is the destination, not an oracle painted before the attempt.
        let mut software = vec![0x5a; bytes];
        let mut scratch = vec![0; inuit_soft::scratch_bytes(&records)];
        inuit_soft::paint_with_scratch(
            &records,
            &(source.masks, source.pictures),
            &mut inuit_soft::Target { width, height, stride: width as usize * 4, pixels: &mut software },
            &mut scratch,
        )
        .unwrap();
        // The opaque fill reaches every pixel. Even after three radius-one blur
        // passes, (4,4) samples only the first opaque picture texel.
        assert!(software.chunks_exact(4).all(|p| p[3] == 255));
        assert_eq!(&software[bytes - 4..], &[96, 64, 40, 255]);
        let at = (4 * width as usize + 4) * 4;
        assert_eq!(&software[at..at + 4], &[200, 100, tint, 255]);
        if index < 2 {
            // The middle mask sample covers 0/255 then 43/255 of the fill.
            let mask = (10 * 17 + 6) * 4;
            assert_eq!(software[mask..mask + 4], [[96, 64, 40, 255], [91, 88, 76, 255]][index]);
        }
        if let Some(actual) = picture {
            let differences = actual.pixels.iter().zip(&software).filter(|(a, b)| a != b).count();
            assert_eq!(differences, 0, "frame {index} differing bytes");
            pixels.write_all(&actual.pixels).unwrap();
            eprintln!("{width}x{height}: exact match");
        } else {
            pixels.write_all(&software).unwrap();
            eprintln!("{width}x{height}: refusal {expected_status:#x}, 0 dispatches, software");
        }
    }
    if !expect_refusal {
        mask_replay(|source, w, h, retry| render(source, w, h, retry).unwrap());
        shared::screens(|source, w, h| render(source, w, h, false).unwrap());
        assert!(!probe_precision);
    }
    // SAFETY: a null request releases the session on the owning thread.
    assert_eq!(unsafe { dispatch(std::ptr::null(), state.as_mut_ptr()) }, 0);
    assert_eq!(state[..3], [0; 3]);
}

fn mask_replay(mut render: impl FnMut(&Source<'_>, u32, u32, bool) -> crate::Picture) {
    let screen = [0., 0., 19., 5.];
    let fill = DrawRecord::fill(screen, screen, 0x000000ff);
    let blit = |x, page| DrawRecord {
        op: op::BLIT,
        color: 0xffffffff,
        rect: [x, 1., 5., 3.],
        detail: [0., 0., 5., 3.],
        extra: page,
        ..fill
    };
    let records = [fill, blit(1., 0), blit(7., 1), blit(13., 0)];
    let shared = [0, 64, 128, 192, 255, 11, 22, 33, 44, 55, 90, 80, 70, 60, 50];
    let mut changing = shared;
    // Reuse both slices and the page layout. Change only the last byte in
    // page 1's partial word, then replay that frame on the replacement context.
    for (index, coverage) in [50, 50, 255, 255, 0, 50].into_iter().enumerate() {
        changing[14] = coverage;
        let masks = [
            MaskPage { width: 5, height: 3, pixels: &shared },
            MaskPage { width: 5, height: 3, pixels: &changing },
        ];
        let source = Source { records: &records, masks: &masks, pictures: &[], marks: &[] };
        let actual = render(&source, 19, 5, index == 3);
        let mut cpu = [0u8; 19 * 5 * 4];
        inuit_soft::paint(
            &records,
            &masks,
            &[],
            &mut inuit_soft::Target { width: 19, height: 5, stride: 19 * 4, pixels: &mut cpu },
        );
        for (x, expected) in [(5, 50), (11, coverage), (17, 50)] {
            let at = (3 * 19 + x) * 4;
            assert_eq!(cpu[at..at + 4], [expected, expected, expected, 255]);
        }
        assert_eq!(actual.pixels, cpu, "mask replay {index}");
        eprintln!("mask replay {index}: page 1 tail {coverage}, exact match");
    }
}
