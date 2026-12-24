//! Register a compiled waveform and replay its records on the host and guest.
#![cfg_attr(target_os = "none", no_std)]

use core::cell::RefCell;
use inuit_core::{
    math::Rect,
    read_view_ir,
    scratch::{Full, Scratch},
};
use inuit_layout::{Layout, layout};
use inuit_scene::{
    self as scene, DrawRecord,
    control::{self, Control, Registered, Registration},
    path::Command,
};
use inuit_soft::{Target, paint};
use inuit_text::{Face, MaskPage, ScratchMasks, TextLayout, TextMeasurer};

const W: usize = 240;
const H: usize = 96;
const VIEW: &[u8] = br##"{"version":7,"root":[
  {"kind":"stack","axis":"overlay","style":{"width":240,"height":96,"backgroundColor":"#eeeae1"},"children":[
    {"kind":"stack","axis":"overlay","style":{"width":224,"height":80,"marginLeft":8,"marginTop":8,
      "backgroundColor":"#112c32","cornerRadius":18,"overflowHidden":true},"children":[
      {"kind":"stack","axis":"row","style":{"width":224,"height":2,"marginTop":39,"backgroundColor":"#416064"}},
      {"kind":"button","style":{"padding":0,"backgroundColor":"#00000000","cornerRadius":0},"children":[
        {"kind":"image","src":"path:v1:M 0 40 L 224 40","style":{"id":"trace","maxWidth":224,
          "foregroundColor":"#70f2c1","classes":["[stroke-width:4px]"]}}
      ]}
    ]},
    {"kind":"stack","axis":"row","style":{"width":4,"height":88,"marginLeft":118,"marginTop":4,"backgroundColor":"#ff7846","cornerRadius":2}}
  ]}
]}"##;

unsafe extern "C" {
    #[link_name = "trace-invert"]
    fn invert(samples: *mut i64, count: usize);
    #[link_name = "trace-size"]
    fn trace_size(count: usize, out: *mut usize) -> usize;
    #[link_name = "trace-path"]
    fn trace_path(
        samples: *const i64,
        count: usize,
        width: i64,
        height: i64,
        path: *mut Command,
    ) -> usize;
}

struct NoText;

impl TextMeasurer for NoText {
    fn measure<'a>(
        &mut self,
        _: &str,
        _: f32,
        _: u16,
        _: inuit_core::tree::Family,
        _: f32,
        _: &mut Scratch<'a>,
    ) -> Result<TextLayout<'a>, Full> {
        unreachable!("the waveform has no text")
    }
}

struct Trace<'a>(&'a RefCell<[i64]>);

impl Trace<'_> {
    fn registration(&mut self, image: u32) -> Registration<'_> {
        Registration {
            image,
            name: "Invert waveform",
            event: "invert",
            control: self,
        }
    }
}

impl Control for Trace<'_> {
    fn measure(&self) -> (f32, f32) {
        let mut size = [0; 2];
        // SAFETY: trace-size writes at most two native words.
        let measured = unsafe { trace_size(self.0.borrow().len(), size.as_mut_ptr()) };
        if measured == 1 {
            (size[0] as f32, size[1] as f32)
        } else {
            (0., 0.)
        }
    }

    fn draw<'a>(&self, rect: Rect, scratch: &mut Scratch<'a>) -> Result<&'a [Command], Full> {
        assert_eq!((rect.x, rect.y, rect.w, rect.h), (8., 8., 224., 80.));
        let samples = self.0.borrow();
        assert!(samples.len() >= 2);
        let path = scratch.init_with(samples.len(), |_| Command::move_to(0, 0))?;
        // SAFETY: both slices contain one entry per sample and do not overlap.
        let n = unsafe {
            trace_path(
                samples.as_ptr(),
                samples.len(),
                rect.w as i64,
                rect.h as i64,
                path.as_mut_ptr(),
            )
        };
        assert_eq!(n, samples.len());
        for (i, sample) in samples.iter().enumerate() {
            let x = i as i64 * 896 / (samples.len() - 1) as i64;
            let y = 160 - sample * 152 / 100;
            assert_eq!(
                path[i],
                if i == 0 {
                    Command::move_to(x, y)
                } else {
                    Command::line_to(x, y)
                }
            );
        }
        Ok(path)
    }

    fn press(&mut self) {
        let mut samples = self.0.borrow_mut();
        // SAFETY: the caller lends the entire writable sample array.
        unsafe { invert(samples.as_mut_ptr(), samples.len()) };
    }
}

struct NoPictures;
impl scene::ImageSource for NoPictures {
    fn image(&mut self, _: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

// The replay owns the coverage as well as the records. No borrowed command,
// path producer, layout or scratch pointer survives construction.
struct Replay {
    draws: [DrawRecord; 12],
    len: usize,
    mask: [u8; 224 * 80],
}

impl Replay {
    fn build(
        &mut self,
        registered: &Registered<'_, '_, '_>,
        laid: &Layout,
        face: &Face,
        bytes: &mut [u8],
    ) -> Result<usize, Full> {
        let viewport = cfg!(not(target_os = "none"));
        let mut arena = Scratch::new(bytes);
        let frame = registered.draw(laid, &mut arena)?;
        assert_eq!(frame.paths[0].0, frame.find("trace").unwrap());
        let mut masks = ScratchMasks::new(face, &mut arena)?;
        let out = if viewport {
            scene::viewport_record_buffer(&frame, laid, &mut arena)?
        } else {
            scene::record_buffer(&frame, laid, &mut arena)?
        };
        let build = if viewport {
            scene::build_viewport
        } else {
            scene::build
        };
        let n = build(&frame, laid, &mut masks, &mut NoPictures, &mut arena, out)?;
        scene::validate_effects(&out[..n]).unwrap();
        assert_eq!(masks.pages().len(), 1);
        let page = masks.pages()[0];
        assert_eq!((page.width, page.height), (224, 80));
        self.mask.copy_from_slice(page.pixels);
        self.draws[..n].copy_from_slice(&out[..n]);
        self.len = n;
        Ok(arena.used())
    }
}

fn run() {
    let mut input = [0; 128 * 1024];
    let mut scratch = Scratch::new(&mut input);
    let screen = read_view_ir(VIEW, None, 1., &mut scratch).unwrap();
    let face = Face::new(
        include_bytes!("../../../../../examples/fonts/Geist-Regular.ttf"),
        0,
        400,
    )
    .unwrap();
    let original: [i64; 25] = [
        100, 100, 0, 0, 22, -36, 65, -86, 50, -24, 0, 0, 0, 0, 28, -44, 78, -63, 18, 0, 0, 0, -36,
        -100, -100,
    ];
    let image = screen.find("trace").unwrap();
    let index = image as usize;
    assert_eq!(screen.nodes[index].src, "path:v1:M 0 40 L 224 40");
    let mut bytes = [0; 32768];
    for (mut trace, expected) in [
        (Trace(&RefCell::new([0; 1])), (0., 0.)),
        (Trace(&RefCell::new([0; 13])), (120., 80.)),
    ] {
        let mut arena = Scratch::new(&mut bytes);
        let mut registrations = [trace.registration(image)];
        let registered = control::register(&screen, &mut registrations, &mut arena).unwrap();
        let short = layout(
            registered.screen(),
            W as f32,
            H as f32,
            &mut NoText,
            &mut arena,
        )
        .unwrap();
        let rect = short.nodes[index].rect;
        assert_eq!((rect.w, rect.h), expected);
    }
    let samples = RefCell::new(original);
    let mut trace = Trace(&samples);
    let mut registrations = [trace.registration(image)];
    #[cfg(not(target_os = "none"))]
    let before = scratch.used();
    let mut registered = control::register(&screen, &mut registrations, &mut scratch).unwrap();
    #[cfg(not(target_os = "none"))]
    eprintln!("{} registration bytes", scratch.used() - before);
    let screen = registered.screen();
    let laid = layout(screen, W as f32, H as f32, &mut NoText, &mut scratch).unwrap();
    assert!(laid.warnings.is_empty() && screen.warnings.is_empty());
    let button = screen.nodes[index].parent;
    let control = screen.nodes[button as usize];
    assert_eq!(control.role, inuit_core::tree::Role::Button);
    assert_eq!(control.name, "Invert waveform");
    assert_eq!(control.event, "invert");
    assert_eq!(laid.hit_pressable(screen, 9., 10.), None);
    assert_eq!(laid.hit_pressable(screen, 120., 48.), None);
    let path_bytes = core::mem::size_of_val(screen.paths);
    assert!(!registered.press(&laid, 9., 10.));
    assert!(!registered.press(&laid, 120., 48.));
    let mut frame = Replay {
        draws: [DrawRecord::fill([0.; 4], [0.; 4], 0); 12],
        len: 0,
        mask: [0; 224 * 80],
    };
    for sign in [1i64, -1] {
        assert_eq!(*samples.borrow(), original.map(|v| v * sign));
        let used = frame.build(&registered, &laid, &face, &mut bytes).unwrap();
        let previous = (frame.mask, frame.draws, frame.len);
        assert!(registered.press(&laid, 110., 48.));
        assert_eq!(*samples.borrow(), original.map(|v| -v * sign));
        for cap in [0, used - 1] {
            let err = frame
                .build(&registered, &laid, &face, &mut bytes[..cap])
                .unwrap_err();
            assert_eq!(err.needed, if cap == 0 { path_bytes } else { used });
            assert!(
                frame.mask == previous.0 && frame.draws == previous.1 && frame.len == previous.2
            );
        }
        assert!(registered.press(&laid, 110., 48.));
        assert_eq!(
            frame.build(&registered, &laid, &face, &mut bytes[..used]),
            Ok(used)
        );
        bytes.fill(0xa5);
        let draws = &frame.draws[..frame.len];
        let stroke = draws
            .iter()
            .position(|d| d.operation() == scene::op::BLIT)
            .unwrap();
        assert_eq!(draws[stroke].clip, [8., 8., 224., 80.]);
        assert_eq!(draws[stroke].op >> 8, 1);
        assert_eq!(draws[stroke - 1].color, 0x416064ff);
        assert_eq!(draws[stroke + 1].color, 0xff7846ff);
        let mut pixels = [0; W * H * 4];
        let page = MaskPage {
            width: 224,
            height: 80,
            pixels: &frame.mask,
        };
        paint(
            draws,
            &[page],
            &[],
            &mut Target {
                pixels: &mut pixels,
                width: W as u32,
                height: H as u32,
                stride: W * 4,
            },
        );
        let at = |x: usize, y: usize| &pixels[(y * W + x) * 4..][..4];
        let corner = if sign == 1 { 2 } else { 78 };
        assert_eq!(frame.mask[corner * 224 + 1], 255);
        assert_eq!(at(9, 8 + corner), [225, 234, 238, 255]);
        assert_eq!(at(110, 48), [193, 242, 112, 255]);
        assert_eq!(at(120, 48), [70, 120, 255, 255]);
        assert_eq!(at(120, 6), [70, 120, 255, 255]);
        #[cfg(not(target_os = "none"))]
        eprintln!(
            "{sign}: {used} scene bytes, {} draws including table",
            draws.len()
        );
        emit(&used.to_le_bytes());
        // SAFETY: repr(C) DrawRecord is exactly sixteen initialized 32-bit words.
        emit(unsafe {
            core::slice::from_raw_parts(draws.as_ptr().cast(), core::mem::size_of_val(draws))
        });
        emit(&frame.mask);
        emit(&pixels);
        let hit = laid.hit_pressable(registered.screen(), 110., 48.).unwrap();
        assert_eq!(hit, button);
        assert!(registered.press(&laid, 110., 48.));
    }
    assert_eq!(*samples.borrow(), original);
}

#[cfg(not(target_os = "none"))]
fn emit(bytes: &[u8]) {
    use std::io::Write;
    std::io::stdout().write_all(bytes).unwrap();
}
#[cfg(not(target_os = "none"))]
fn main() {
    run()
}

#[cfg(target_os = "none")]
fn emit(bytes: &[u8]) {
    for &b in bytes {
        // SAFETY: QEMU's debug console is mapped to port e9 in this image.
        unsafe { core::arch::asm!("out 0xe9, al", in("al") b) }
    }
}
#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { core::arch::asm!("out 0xf4, eax",in("eax") 1u32) }
    loop {
        core::hint::spin_loop()
    }
}
#[cfg(target_os = "none")]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
extern "C" fn boot() -> u32 {
    run();
    0
}
