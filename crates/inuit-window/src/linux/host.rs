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
    fn linux_press(&mut self, index: usize, code: u32, sym: u32, shift: bool, pending: bool, prefix: bool);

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
        capture: frames.key_capture(),
        frames,
        gpu: inuit_gpu::Renderer::for_desktop(),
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
    capture: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    pub(super) frames: Box<F>,
    gpu: Option<inuit_gpu::Renderer>,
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
impl Host {
    pub(super) fn software(frames: Box<dyn Frames>) -> Self {
        Self { size: (1, 1), title: String::new(), input: vec![], repeats: vec![], capture: None, frames, gpu: None }
    }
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
    let frames: Box<dyn LinuxFrames> = Box::new(Logical);
    let mut host = Host { size: (1, 1), title: String::new(), input: vec![], repeats: vec![], capture: None, frames, gpu: None };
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

    pub fn needs_frame(&self) -> bool {
        !self.input.is_empty() || self.frames.needs_frame()
    }

    pub fn draw(&mut self, scale: f32) -> io::Result<Vec<u8>> {
        let (width, height) = extent(self.size, scale)?;
        let mut result = Err(io::Error::other("screen gave no drawing records"));
        self.frames
            .frame_with_repeats(self.size.0 as f32, self.size.1 as f32, scale, &self.input, &self.repeats, &mut |source| {
                if let Some(gpu) = &mut self.gpu {
                    match gpu.render(&source, width, height) {
                        Ok(picture) => {
                            result = Ok(picture.pixels);
                            return;
                        }
                        Err(_) => self.gpu = None,
                    }
                }
                let stride = width as usize * 4;
                let mut pixels = vec![0; stride * height as usize];
                let mut scratch = vec![0; inuit_soft::scratch_bytes(source.records)];
                result = inuit_soft::paint_with_scratch(
                    source.records,
                    &(source.masks, source.pictures),
                    &mut inuit_soft::Target { width, height, stride, pixels: &mut pixels },
                    &mut scratch,
                )
                .map(|_| pixels)
                .map_err(|_| io::Error::other("cannot paint screen"));
            })
            .map_err(io::Error::other)?;
        self.input.clear();
        self.repeats.clear();
        result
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
