//! `sh scripts/inuit-gles-test.sh window` runs on a private 24-bit Xvfb display.
use super::{DrawRecord, Output, Source, compute_shader, pack, vk};
use std::process::Command;

unsafe extern "C" {
    #[link_name = "window-present"]
    fn present(request: *const usize, state: *mut usize) -> usize;
    #[link_name = "window-drop-surface"]
    fn drop_surface(state: *mut usize) -> usize;
    #[link_name = "window-drop-context"]
    fn drop_context(state: *mut usize) -> usize;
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
    check_frames("frame", &[(390, 844)], Replacement::None);
}

#[test]
fn present_resize() {
    check_frames(
        "resize",
        &[(331, 613), (390, 844), (331, 613)],
        Replacement::None,
    );
}

#[test]
fn replace_surface() {
    check_frames("replace", &[(390, 844)], Replacement::Surface);
}

#[test]
fn replace_context() {
    check_frames("context", &[(390, 844)], Replacement::Context);
}

#[derive(PartialEq)]
enum Replacement {
    None,
    Surface,
    Context,
}

fn check_frames(prefix: &str, sizes: &[(usize, usize)], replace: Replacement) {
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
    // Undo the edit on the warm replacement context to catch a stale swap.
    let per_size = if replace == Replacement::Context {
        3
    } else {
        2
    };
    for index in 0..per_size * sizes.len() {
        let (width, height) = sizes[index / per_size];
        let stable = index % per_size != 0;
        let context = if index % per_size == 1 {
            &second
        } else {
            first
        };
        let (w, h) = (width as f32, height as f32);
        let frame = host
            .frame(ir.as_bytes(), context.as_bytes(), w, h, 1.)
            .unwrap();
        let mut records = frame.records.to_vec();
        let screen = [0., 0., w, h];
        records.push(DrawRecord::fill([0., 0., 31., 7.], screen, 0xe53924ff));
        records.push(DrawRecord::fill(
            [w - 9., h - 23., 9., 23.],
            screen,
            0x246bcfff,
        ));
        let source = Source {
            records: &records,
            masks: &frame.pages,
            pictures: &frame.images,
            marks: &frame.marks,
        };
        let output = Output {
            width: width as u32,
            height: height as u32,
            transform: vk::SurfaceTransformFlagsKHR::IDENTITY,
        };
        let mut packed = pack(&source, output, 32 << 20).unwrap();
        let offset = packed.words.len();
        // Guard the input tail: presentation must not perform a CPU readback.
        packed.words.resize(offset + width * height, 0xa5a5a5a5);
        let request = [
            shader.as_ptr() as usize,
            attrs.as_ptr() as usize,
            packed.words.as_mut_ptr() as usize,
            packed.bytes as usize,
            width.div_ceil(8),
            height.div_ceil(8),
            offset * 4,
            width * height * 4,
            packed.passes.as_ptr() as usize,
            packed.passes.len(),
            0,
            format.as_ptr() as usize,
            VERTEX.as_ptr() as usize,
            FRAGMENT.as_ptr() as usize,
            width,
            height,
            usize::from(index > 0 && !stable),
        ];
        let before = state;
        let recreate = replace == Replacement::Context && index == 1;
        if recreate {
            // SAFETY: the first frame opened this session on the same thread.
            assert_eq!(unsafe { drop_context(state.as_mut_ptr()) }, 0x3006); // EGL_BAD_CONTEXT
            assert_eq!(state[1..3], [0, 0]);
            assert_eq!(state[7..9], [0, 0]);
            eprintln!("destroyed context rejected with EGL_BAD_CONTEXT before replacement");
        } else if replace == Replacement::Surface && index == 1 {
            // SAFETY: the first frame opened this session on the same thread.
            assert_eq!(unsafe { drop_surface(state.as_mut_ptr()) }, 0x300d); // EGL_BAD_SURFACE
            assert_eq!(state[6], 0);
        }
        // SAFETY: the request and all its borrowed data live until the swap completes.
        let status = unsafe { present(request.as_ptr(), state.as_mut_ptr()) };
        if status != 0 {
            // SAFETY: release even a partially opened session on its owner thread.
            let cleanup = unsafe { present(std::ptr::null(), state.as_mut_ptr()) };
            panic!("frame {index}: presentation failed ({status:#x}), cleanup {cleanup:#x}");
        }
        assert_eq!(state[3] - before[3], packed.passes.len().max(1));
        assert!(packed.words[offset..].iter().all(|&v| v == 0xa5a5a5a5));
        assert!(state[1] != 0 && state[7] != 0 && state[8] != 0);
        assert_eq!(
            state[2],
            if recreate {
                request[3]
            } else {
                before[2].max(request[3])
            }
        );
        if index > 0 {
            assert_eq!(state[0], before[0]);
            assert_eq!(state[4..6], before[4..6]);
            assert_eq!(state[9], before[9]);
            if !recreate {
                assert_eq!(state[1], before[1]);
                assert_eq!(state[7..9], before[7..9]);
            }
            assert_ne!(state[6], 0);
            if replace != Replacement::Surface {
                assert_eq!(state[6], before[6]);
            }
        }
        let xid = format!("{:#x}", state[5]);
        let target = if sizes.len() == 1 { "root" } else { &xid };
        let capture = Command::new("import")
            .args(["-window", target, "-depth", "8", "rgb:-"])
            .output()
            .unwrap();
        assert!(
            capture.status.success(),
            "{}",
            String::from_utf8_lossy(&capture.stderr)
        );
        let rgb = capture.stdout;
        assert_eq!(rgb.len(), width * height * 3);
        if let Ok(dir) = std::env::var("INUIT_X11_CAPTURES") {
            std::fs::write(format!("{dir}/{prefix}-{index}.rgb"), &rgb).unwrap();
        }
        let software = inuit::software(&frame);
        let mut changed = 0;
        for (i, p) in rgb.chunks_exact(3).enumerate() {
            let (x, y) = (i % width, i / width);
            let expected = if x < 31 && y < 7 {
                [229, 57, 36]
            } else if x >= width - 9 && y >= height - 23 {
                [36, 107, 207]
            } else {
                [software[4 * i + 2], software[4 * i + 1], software[4 * i]]
            };
            assert_eq!(p, expected, "frame {index}, ({x},{y})");
            if stable && p != &previous[i * 3..i * 3 + 3] {
                changed += 1;
            }
        }
        eprintln!(
            "{prefix} {index}: {width}x{height}, XID {:#x}, dispatch total {}, {} X11 pixels matched, {changed} changed",
            state[5],
            state[3],
            rgb.len() / 3
        );
        if stable {
            assert!(changed > 0);
        }
        previous = rgb;
    }
    // SAFETY: a null request releases this test thread's session.
    assert_eq!(unsafe { present(std::ptr::null(), state.as_mut_ptr()) }, 0);
    assert_eq!(state, [0; 10]);
}
