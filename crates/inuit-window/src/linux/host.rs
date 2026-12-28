use crate::{Frames, Input};
use std::io;
use std::os::{fd::AsRawFd, unix::net::UnixStream};

/// Initial content size in points and window title.
pub struct Options {
    pub size: (f32, f32),
    pub title: String,
}

/// Run one desktop window until the window manager closes it.
pub fn show(options: Options, frames: Box<dyn Frames>) -> Result<(), String> {
    run(options, frames)
}

#[doc(hidden)]
pub trait LinuxFrames: Frames {
    /// Opt in only if a settled window cannot need another frame until an X event.
    fn x11_event_driven(&self) -> bool {
        false
    }

    /// Request vertical wheel metadata, including fractional Wayland detents.
    fn linux_scroll_metadata(&self) -> bool {
        false
    }

    /// Signed detents, if supplied, replace the axis distance at input[index].
    /// Continuous means a Wayland finger or continuous source.
    fn linux_scroll(&mut self, _index: usize, _lines: Option<f32>, _continuous: bool) {}

    fn linux_press(&mut self, index: usize, code: u32, sym: u32, shift: bool, pending: bool, prefix: bool);

    /// Metadata only, before translation of Enter, keypad Enter or Space
    /// (evdev 28, 96, 57). Excludes recognized repeats. A pending Compose
    /// or dead key can consume this press instead of activating a control.
    fn linux_down(&mut self, _index: usize, _code: u32, _sym: u32, _mods: u32, _pending: bool) {}

    /// Raw key up, with the current keysym (zero if unknown) and pre-event
    /// XKB modifier mask. Pair by evdev code with an eligible press: even
    /// consumed prefixes and keys pressed elsewhere can produce releases.
    /// Queue callbacks in order before input[index], including index == len.
    /// Return true to request a frame even when there is no ordinary input.
    fn linux_release(&mut self, _index: usize, _code: u32, _sym: u32, _mods: u32) -> bool {
        false
    }

    /// Cancel pending presses on keyboard focus, seat or layout loss.
    /// Ordering and return value are the same as for linux_release.
    fn linux_cancel(&mut self, _index: usize) -> bool {
        false
    }

    // None is a dead key. Return true to compose it instead of sending a chord.
    fn linux_command(&mut self, _index: usize, _symbol: Option<char>) -> bool {
        false
    }
}

// Select at the window entry point, not by Cargo feature. The two trait
// objects occupy the same space and ordinary windows keep their old vtable.
pub(super) trait WindowFrames: LinuxFrames {
    const ORIGIN: bool;
}

impl WindowFrames for dyn Frames {
    const ORIGIN: bool = false;
}

#[cfg(feature = "linux-key-origin")]
impl WindowFrames for dyn LinuxFrames {
    const ORIGIN: bool = true;
}

impl LinuxFrames for dyn Frames {
    fn linux_press(&mut self, _: usize, _: u32, _: u32, _: bool, _: bool, _: bool) {}
}

#[cfg(feature = "linux-key-origin")]
#[doc(hidden)]
pub fn show_with_origin(options: Options, frames: Box<dyn LinuxFrames>) -> Result<(), String> {
    run(options, frames)
}

fn run<F: WindowFrames + ?Sized>(options: Options, mut frames: Box<F>) -> Result<(), String> {
    let size = (options.size.0.round() as u32, options.size.1.round() as u32);
    extent(size, 1.).map_err(|e| e.to_string())?;
    let mut host = Host {
        size,
        title: options.title,
        input: Vec::new(),
        repeats: Vec::new(),
        origin_pending: false,
        capture: frames.key_capture(),
        frames,
        gpu: inuit_gpu::Renderer::for_desktop(),
        paint: Paint::default(),
    };
    if let Some(display) = std::env::var_os("WAYLAND_DISPLAY") {
        host.frames.wayland_keyboard();
        super::wayland::run(host, display).map_err(|e| format!("Wayland: {e}"))
    } else {
        super::x11::run(host).map_err(|e| format!("X11: {e}"))
    }
}

pub(super) struct Host<F: ?Sized = dyn Frames> {
    pub size: (u32, u32),
    pub title: String,
    pub input: Vec<Input>,
    pub repeats: Vec<usize>,
    origin_pending: bool,
    capture: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    pub(super) frames: Box<F>,
    gpu: Option<inuit_gpu::Renderer>,
    paint: Paint,
}

#[derive(Default)]
struct Paint {
    pixels: Vec<u8>,
    geometry: Option<(u32, u32, f32)>,
    records: Vec<inuit_scene::DrawRecord>,
    masks: Vec<(u64, u32, u32)>,
}

impl Paint {
    fn software(&mut self, source: &inuit_gpu::Source<'_>, width: u32, height: u32, scale: f32) -> io::Result<[u32; 4]> {
        let geometry = (width, height, scale);
        let old = self.geometry.take();
        let stride = width as usize * 4;
        let bytes = stride * height as usize;
        if self.pixels.len() != bytes {
            // Release the old target before allocating its replacement on resize.
            self.pixels = Vec::new();
            self.pixels = vec![0; bytes];
        }
        // The painter leaves invalid scenes untouched, just like a clean frame.
        // Preserve the blank result of painting into a fresh zeroed target.
        if inuit_scene::validate_effects(source.records).is_err() {
            self.pixels.fill(0);
            return Ok([0, 0, width, height]);
        }
        // Bound history to 1 MiB of records and 4 KiB of page identities.
        // Unmarked masks may change in place. Pictures always damage their
        // bounds in repaint_with_scratch, even at a stable address.
        let masks = source.masks.iter().zip(source.marks).map(|(page, &mark)| (mark, page.width, page.height));
        let keep = source.records.len() <= 16_384 && source.masks.len() <= 256
            && masks.len() == source.masks.len() && masks.clone().all(|(mark, _, _)| mark != 0);
        let reuse = keep && old == Some(geometry) && masks.clone().eq(self.masks.iter().copied());
        let mut scratch = vec![0; inuit_soft::scratch_bytes(source.records)];
        let region = inuit_soft::repaint_region_with_scratch(
            reuse.then_some(&self.records), source.records, &(source.masks, source.pictures),
            &mut inuit_soft::Target { width, height, stride, pixels: &mut self.pixels }, &mut scratch,
        ).map_err(|_| io::Error::other("cannot paint screen"))?;
        if keep {
            self.records.clear();
            self.records.reserve_exact(source.records.len());
            self.records.extend_from_slice(source.records);
            self.masks.clear();
            self.masks.reserve_exact(source.masks.len());
            self.masks.extend(masks);
            self.geometry = Some(geometry);
        }
        Ok(region)
    }
}

#[test]
fn software_repaint_recovers_after_invalid_records_and_stride_changes() {
    use inuit_scene::DrawRecord;
    let mut paint = Paint::default();
    let rect = [1., 1., 1., 1.];
    let ink = DrawRecord::fill(rect, rect, 0xff0000ff);
    for (width, height, records) in [
        (4, 2, &[ink][..]), (4, 2, &[DrawRecord::end()]), (4, 2, &[ink]),
        (2, 4, &[ink]), (2, 4, &[]), (2, 2, &[ink]),
    ] {
        let source = inuit_gpu::Source { records, masks: &[], pictures: &[], marks: &[] };
        paint.software(&source, width, height, 1.).unwrap();
        let stride = width as usize * 4;
        let mut fresh = vec![0; stride * height as usize];
        inuit_soft::paint(records, &[], &[], &mut inuit_soft::Target { width, height, stride, pixels: &mut fresh });
        assert_eq!(paint.pixels, fresh);
    }
}

// Match the screen's pixel budget before sizing a pool or a GPU target.
pub(super) fn extent((w, h): (u32, u32), scale: f32) -> io::Result<(u32, u32)> {
    let width = (w as f32 * scale).round() as u32;
    let height = (h as f32 * scale).round() as u32;
    if !(1..=67_108_864).contains(&(u64::from(width) * u64::from(height))) {
        return Err(io::Error::other("invalid window dimensions"));
    }
    Ok((width, height))
}

#[cfg(test)]
impl<F: ?Sized> Host<F> {
    pub(super) fn software(frames: Box<F>) -> Self {
        Self { size: (1, 1), title: String::new(), input: vec![], repeats: vec![], origin_pending: false, capture: None, frames, gpu: None, paint: Paint::default() }
    }
}

#[cfg(feature = "linux-key-origin")]
#[test]
fn release_and_cancel_can_each_wake_an_idle_window_once() {
    struct Probe;
    impl Frames for Probe {
        fn frame(&mut self, _: f32, _: f32, _: f32, input: &[Input], draw: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String> {
            assert!(input.is_empty());
            draw(inuit_gpu::Source { records: &[], masks: &[], pictures: &[], marks: &[] });
            Ok(())
        }
    }
    impl LinuxFrames for Probe {
        fn x11_event_driven(&self) -> bool { true }
        fn linux_press(&mut self, _: usize, _: u32, _: u32, _: bool, _: bool, _: bool) {}
        fn linux_release(&mut self, index: usize, code: u32, sym: u32, mods: u32) -> bool {
            assert_eq!((index, sym, mods), (0, 0xff0d, 1));
            code == 28
        }
        fn linux_cancel(&mut self, index: usize) -> bool {
            assert_eq!(index, 0);
            true
        }
    }
    // The ordinary window entry point must still check for independent deadlines.
    assert!(!Host::<dyn Frames>::software(Box::new(Probe)).x11_can_block());
    let mut host = Host::<dyn LinuxFrames>::software(Box::new(Probe));
    let pending = super::compose::Pending::None;
    assert!(!host.needs_frame());
    assert!(host.x11_can_block());
    host.physical_key(28, false, 0x2101, 0xff0d, &pending);
    assert!(host.needs_frame());
    assert!(!host.x11_can_block());
    host.draw(1.).unwrap();
    assert!(!host.needs_frame());
    assert!(host.x11_can_block());
    host.cancel_keys();
    host.physical_key(96, false, 1, 0xff0d, &pending);
    assert!(host.needs_frame());
    host.draw(1.).unwrap();
    assert!(!host.needs_frame());
}

#[cfg(feature = "linux-key-origin")]
#[test]
fn control_dead_keys_leave_no_repeat_target_but_compose_after_release() {
    struct Logical;
    impl Frames for Logical {
        fn frame(&mut self, _: f32, _: f32, _: f32, _: &[Input], _: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String> {
            unreachable!()
        }
    }
    impl LinuxFrames for Logical {
        fn linux_press(&mut self, _: usize, _: u32, _: u32, _: bool, _: bool, _: bool) {}
        fn linux_command(&mut self, index: usize, symbol: Option<char>) -> bool {
            assert_eq!((index, symbol), (0, None));
            true
        }
    }
    let mut host = Host::<dyn LinuxFrames>::software(Box::new(Logical));
    let mut pending = super::compose::Pending::None;
    for (code, sym, letter, expected) in [(13, 0xfe51, 'e', "é"), (26, 0xfe52, 'e', "ê"), (13, 0xfe51, 'v', "ǘ"), (26, 0xfe52, 'v', "v")] {
        host.input.clear();
        pending.key(&mut host, code, true, 4, sym);
        assert!(host.input.is_empty());
        pending.key(&mut host, code, false, 4, sym);
        pending.key(&mut host, 29, false, 4, 0xffe3);
        pending.key(&mut host, if letter == 'e' { 18 } else { 47 }, true, 0, letter as u32);
        assert_eq!(host.input.last(), Some(&Input::Text(expected.into())));
    }
}

impl<F: WindowFrames + ?Sized> Host<F> {
    pub fn capturing_key(&self) -> bool {
        self.capture.as_ref().is_some_and(|flag| flag.get())
    }

    pub fn key(&mut self, code: u32, pressed: bool, mods: u32) {
        super::keys::key(&mut self.input, code, pressed, mods, self.capture.as_deref());
    }

    pub fn physical_key(&mut self, code: u32, pressed: bool, mods: u32, sym: u32, pending: &super::compose::Pending) {
        if !F::ORIGIN { return; }
        let index = self.input.len();
        let mods = mods & 0xff; // Exclude X11 button and layout group bits.
        if !pressed {
            self.origin_pending |= self.frames.linux_release(index, code, sym, mods);
        } else if matches!(code, 28 | 96 | 57) {
            self.frames.linux_down(index, code, sym, mods, !matches!(pending, super::compose::Pending::None));
        }
    }

    pub fn cancel_keys(&mut self) {
        if F::ORIGIN {
            self.origin_pending |= self.frames.linux_cancel(self.input.len());
        }
    }

    pub fn needs_frame(&self) -> bool {
        !self.input.is_empty() || (F::ORIGIN && self.origin_pending) || self.frames.needs_frame()
    }

    pub fn x11_can_block(&self) -> bool {
        self.frames.x11_event_driven() && !self.needs_frame()
    }

    pub fn draw(&mut self, scale: f32) -> io::Result<(&[u8], [u32; 4])> {
        let (width, height) = extent(self.size, scale)?;
        let full = [0, 0, width, height];
        let mut draws = 0;
        let mut result = Err(io::Error::other("screen gave no drawing records"));
        self.frames
            .frame_with_repeats(self.size.0 as f32, self.size.1 as f32, scale, &self.input, &self.repeats, &mut |source| {
                draws += 1;
                if let Some(gpu) = &mut self.gpu {
                    self.paint.pixels = Vec::new();
                    match gpu.render(&source, width, height) {
                        Ok(picture) => {
                            self.paint.pixels = picture.pixels;
                            result = Ok(full);
                            return;
                        }
                        Err(_) => self.gpu = None,
                    }
                }
                result = self.paint.software(&source, width, height, scale);
            })
            .map_err(io::Error::other)?;
        self.input.clear();
        self.repeats.clear();
        self.origin_pending = false;
        let region = result?;
        // A second draw is relative to an intermediate image never sent.
        Ok((&self.paint.pixels, if draws == 1 { region } else { full }))
    }
}

// Frames can request a redraw without producing a socket event.
pub(super) fn readable(socket: &UnixStream, deadline: Option<std::time::Instant>) -> io::Result<bool> {
    let mut fd = libc::pollfd { fd: socket.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    loop {
        let timeout = deadline.map_or(16, |at| {
            at.saturating_duration_since(std::time::Instant::now()).as_micros().div_ceil(1000).min(16) as i32
        });
        // SAFETY: fd describes a live socket and the array contains one pollfd.
        let n = unsafe { libc::poll(&mut fd, 1, timeout) };
        if n >= 0 {
            return Ok(n != 0);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}
