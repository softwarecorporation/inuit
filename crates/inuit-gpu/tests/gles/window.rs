//! `sh scripts/inuit-gles-test.sh window` runs on a private 24-bit Xvfb display.
use super::{DrawRecord, Output, Source, compute_shader, pack, vk};
use std::process::Command;

unsafe extern "C" {
    #[link_name = "window-present"]
    fn present(request: *const usize, state: *mut usize) -> usize;
}

// One triangle covers the entire window. The packed output starts just past
// the three transform words. Only the display step inverts the row order.
const VERTEX: &std::ffi::CStr = c"#version 310 es
void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(2.0 * p - 1.0, 0.0, 1.0);
}";
const FRAGMENT: &std::ffi::CStr = c"#version 310 es
precision highp float;
precision highp int;
layout(std430, binding = 0) readonly buffer Frame { uint frame[]; };
layout(location = 0) out vec4 color;
void main() {
    uint start = (frame[5] & 0x7fffffffu) + 3u;
    uint y = frame[1] - 1u - uint(gl_FragCoord.y);
    uint pixel = frame[start + y * frame[0] + uint(gl_FragCoord.x)];
    color = vec4(unpackUnorm4x8(pixel).bgr, 1.0);
}";

#[test]
fn present_twice() {
    let shader = compute_shader();
    let attrs = [0x3098i32, 3, 0x30fb, 1, 0x3038];
    let format = [
        0x3033i32, 4, 0x3040, 0x40, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3038,
    ];
    let mut state = [0usize; 10];
    let mut host = inuit::Host::new(
        include_bytes!("../../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    let ir = inuit_crepus::lower_for_inuit(include_str!(
        "../../../../examples/companion/CompanionScreen.inui"
    ))
    .unwrap();
    let first = include_str!("../../../../examples/companion/context.json");
    let second = first.replace("No selection yet", "Lake trail").replace(
        "Choose a route to see the event for that trail.",
        "Request sent.",
    );
    let mut previous = Vec::new();
    for (index, context) in [first, &second].into_iter().enumerate() {
        let frame = host
            .frame(ir.as_bytes(), context.as_bytes(), 390., 844., 1.)
            .unwrap();
        let mut records = frame.records.to_vec();
        let screen = [0., 0., 390., 844.];
        records.push(DrawRecord::fill([0., 0., 31., 7.], screen, 0xe53924ff));
        records.push(DrawRecord::fill([381., 821., 9., 23.], screen, 0x246bcfff));
        let source = Source {
            records: &records,
            masks: &frame.pages,
            pictures: &frame.images,
            marks: &frame.marks,
        };
        let output = Output {
            width: 390,
            height: 844,
            transform: vk::SurfaceTransformFlagsKHR::IDENTITY,
        };
        let mut packed = pack(&source, output, 32 << 20).unwrap();
        let offset = packed.words.len();
        // prepare() can borrow this space for a shader diagnostic on failure.
        packed.words.resize(offset + 390 * 844, 0xa5a5a5a5);
        let request = [
            shader.as_ptr() as usize,
            attrs.as_ptr() as usize,
            packed.words.as_mut_ptr() as usize,
            packed.bytes as usize,
            390usize.div_ceil(8),
            844usize.div_ceil(8),
            offset * 4,
            390 * 844 * 4,
            packed.passes.as_ptr() as usize,
            packed.passes.len(),
            0,
            format.as_ptr() as usize,
            VERTEX.as_ptr() as usize,
            FRAGMENT.as_ptr() as usize,
            390,
            844,
        ];
        let before = state;
        // SAFETY: the request and all its borrowed data live until the swap completes.
        let status = unsafe { present(request.as_ptr(), state.as_mut_ptr()) };
        if status != 0 {
            // SAFETY: release even a partially opened session on its owner thread.
            let cleanup = unsafe { present(std::ptr::null(), state.as_mut_ptr()) };
            panic!("frame {index}: presentation failed ({status:#x}), cleanup {cleanup:#x}");
        }
        assert_eq!(state[3] - before[3], packed.passes.len().max(1));
        assert!(packed.words[offset..].iter().all(|&v| v == 0xa5a5a5a5));
        if index == 1 {
            assert_eq!(state[..2], before[..2]);
            assert_eq!(state[4..9], before[4..9]);
        }
        let capture = Command::new("import")
            .args(["-window", "root", "-depth", "8", "rgb:-"])
            .output()
            .unwrap();
        assert!(
            capture.status.success(),
            "{}",
            String::from_utf8_lossy(&capture.stderr)
        );
        let rgb = capture.stdout;
        assert_eq!(rgb.len(), 390 * 844 * 3);
        if let Ok(dir) = std::env::var("INUIT_X11_CAPTURES") {
            std::fs::write(format!("{dir}/frame-{index}.rgb"), &rgb).unwrap();
        }
        let software = inuit::software(&frame);
        let mut changed = 0;
        for (i, p) in rgb.chunks_exact(3).enumerate() {
            let (x, y) = (i % 390, i / 390);
            let expected = if x < 31 && y < 7 {
                [229, 57, 36]
            } else if x >= 381 && y >= 821 {
                [36, 107, 207]
            } else {
                [software[4 * i + 2], software[4 * i + 1], software[4 * i]]
            };
            assert_eq!(p, expected, "frame {index}, ({x},{y})");
            if index == 1 && p != &previous[i * 3..i * 3 + 3] {
                changed += 1;
            }
        }
        eprintln!(
            "frame {index}: XID {:#x}, dispatch total {}, {} X11 pixels matched, {changed} changed",
            state[5],
            state[3],
            rgb.len() / 3
        );
        if index == 1 {
            assert!(changed > 0);
        }
        previous = rgb;
    }
    // SAFETY: a null request releases this test thread's session.
    assert_eq!(unsafe { present(std::ptr::null(), state.as_mut_ptr()) }, 0);
    assert_eq!(state, [0; 10]);
}
