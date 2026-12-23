//! Run with `sh scripts/inuit-gles-test.sh`. Only the generated test binary links GLES.
use super::{Output, Source, pack, vk};
use inuit_scene::{DrawRecord, op};
use inuit_text::{MaskPage, RgbaPage};
use std::ffi::CString;

unsafe extern "C" {
    #[link_name = "gles-dispatch"]
    fn dispatch(request: *const usize, state: *mut usize) -> usize;
}

#[test]
fn retained_parity() {
    let shader = CString::new(
        include_str!("../../src/paint.comp")
            .replacen("#version 450", "#version 310 es\nprecision highp float;\nprecision highp int;", 1)
            .replacen("set = 0, ", "", 1),
    )
    .unwrap();
    let attrs = [0x3098i32, 3, 0x30fb, 1, 0x3038];
    let mut state = [0usize; 3]; // display, context, allocated bytes
    let mut previous = Vec::<u8>::new();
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
        let mut expected = vec![0; (width * height * 4) as usize];
        let mut scratch = vec![0; inuit_soft::scratch_bytes(&records)];
        inuit_soft::paint_with_scratch(
            &records,
            &(source.masks, source.pictures),
            &mut inuit_soft::Target { width, height, stride: width as usize * 4, pixels: &mut expected },
            &mut scratch,
        )
        .unwrap();
        if index == 1 {
            // The first picture texel and middle mask sample must both change.
            for pixel in [17 + 1, 10 * 17 + 6] {
                let bytes = pixel * 4..pixel * 4 + 4;
                assert_ne!(previous[bytes.clone()], expected[bytes]);
            }
        }
        let output = Output { width, height, transform: vk::SurfaceTransformFlagsKHR::IDENTITY };
        let mut frame = pack(&source, output, 32 << 20).unwrap();
        assert_eq!(!frame.passes.is_empty(), width == 37);
        let start = frame.words.len();
        frame.words.resize(start + expected.len() / 4, 0xa5a5a5a5);
        let mut request = [
            shader.as_ptr() as usize,
            attrs.as_ptr() as usize,
            frame.words.as_mut_ptr() as usize,
            frame.bytes as usize,
            width.div_ceil(8) as usize,
            height.div_ceil(8) as usize,
            start * 4,
            expected.len(),
            frame.passes.as_ptr() as usize,
            frame.passes.len(),
            0,
        ];
        // SAFETY: shader, attributes, input/output and passes stay live and unmoved
        // through both synchronous calls. The same thread owns the three state words.
        if index == 4 {
            request[10] = usize::MAX; // negative glBufferSubData offset
            assert_eq!(unsafe { dispatch(request.as_ptr(), state.as_mut_ptr()) }, 0x501);
            assert_eq!(state, [0; 3]);
            assert!(frame.words[start..].iter().all(|&word| word == 0xa5a5a5a5));
            request[10] = 0;
        }
        let before = state;
        assert_eq!(unsafe { dispatch(request.as_ptr(), state.as_mut_ptr()) }, 0, "frame {index}");
        assert!(state.iter().all(|&word| word != 0));
        if before[0] != 0 {
            assert_eq!(state[..2], before[..2]);
        }
        assert_eq!(state[2], before[2].max(frame.bytes as usize));
        let actual = frame.words[start..].iter().flat_map(|word| word.to_le_bytes());
        let differences = actual.zip(&expected).filter(|(a, b)| a != *b).count();
        assert_eq!(differences, 0, "frame {index} differing bytes");
        eprintln!(
            "{width}x{height}: {} dispatches, {} bytes retained, exact match",
            frame.passes.len().max(1),
            state[2]
        );
        previous = expected;
    }
    // SAFETY: a null request releases the session on the owning thread.
    assert_eq!(unsafe { dispatch(std::ptr::null(), state.as_mut_ptr()) }, 0);
    assert_eq!(state, [0; 3]);
}
