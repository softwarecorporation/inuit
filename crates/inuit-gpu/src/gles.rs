//! Explicit Vulkan and opt-in desktop GLES on x86-64 Linux.
use crate::{Picture, Source, compute::{Frame, Output, Renderer as Vulkan, pack}};
use std::{ffi::CString, sync::{Mutex, mpsc::{SyncSender, sync_channel}}, thread};

/// Owns one synchronous renderer. Explicit construction always selects Vulkan.
pub struct Renderer(Backend);

enum Backend {
    Vulkan(Box<Vulkan>),
    Gles(Worker),
}

impl Renderer {
    /// Load the system Vulkan driver, including CPU drivers.
    pub fn new() -> Result<Self, String> {
        Vulkan::new().map(|device| Self(Backend::Vulkan(Box::new(device))))
    }

    #[doc(hidden)]
    pub fn for_desktop() -> Option<Self> {
        if std::env::var_os("INUIT_GLES").as_deref() == Some("1".as_ref()) {
            return Worker::start().map(|worker| Self(Backend::Gles(worker)));
        }
        Vulkan::for_desktop().map(|device| Self(Backend::Vulkan(Box::new(device))))
    }

    /// Return tightly packed BGRX rows.
    pub fn render(&mut self, source: &Source<'_>, width: u32, height: u32) -> Result<Picture, String> {
        let worker = match &mut self.0 {
            Backend::Vulkan(device) => return device.render(source, width, height),
            Backend::Gles(worker) => worker,
        };
        if width.div_ceil(8) > 65535 || height.div_ceil(8) > 65535 {
            return Err("GLES dispatch too large".into());
        }
        let output = Output { width, height, transform: ash::vk::SurfaceTransformFlagsKHR::IDENTITY };
        let frame = pack(source, output, 32 << 20)?;
        if width == 0 || height == 0 || source.records.is_empty() {
            return Ok(Picture { width, height, pixels: vec![0; (width * height * 4) as usize] });
        }
        let (reply, result) = sync_channel(0);
        worker.send.send(Some((frame, output, reply))).map_err(|_| "GLES worker stopped")?;
        result.recv().map_err(|_| "GLES worker stopped")?
    }
}

// Keep EGL current on one thread even when a caller moves the renderer.
// Only owned packed words cross threads. Never queue another frame behind one.
type Job = (Frame, Output, SyncSender<Result<Picture, String>>);
struct Worker {
    send: SyncSender<Option<Job>>,
    thread: Option<thread::JoinHandle<()>>,
}

unsafe extern "C" {
    #[link_name = "gles-dispatch"]
    fn dispatch(request: *const usize, state: *mut usize) -> usize;
}

impl Worker {
    fn start() -> Option<Self> {
        let (send, receive) = sync_channel::<Option<Job>>(0);
        let thread = thread::Builder::new().spawn(move || {
            // eglTerminate affects all contexts on the same surfaceless display.
            static DISPLAY: Mutex<()> = Mutex::new(());
            let Ok(_display) = DISPLAY.try_lock() else { return };
            let shader = CString::new(include_str!("paint.comp")
                .replacen("#version 450", "#version 310 es", 1)
                .replacen("set = 0, ", "", 1)).unwrap();
            let mut state = [0usize; 5];
            let mut previous = Vec::new();
            while let Ok(Some((frame, output, reply))) = receive.recv() {
                // The prefix includes extent, addressing, records and all used page bytes.
                // The packer derives filter passes from those same records and extent.
                let repeat = std::mem::take(&mut previous) == frame.words;
                let result = paint(&frame, output, &shader, &mut state, repeat);
                if result.is_ok() && frame.words.capacity() * 4 <= 2 << 20 {
                    previous = frame.words;
                }
                let _ = reply.send(result);
            }
            // SAFETY: a null request releases this thread's session.
            unsafe { dispatch(std::ptr::null(), state.as_mut_ptr()) };
        }).ok()?;
        Some(Self { send, thread: Some(thread) })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.send.send(None);
        let _ = self.thread.take().unwrap().join();
    }
}

fn paint(frame: &Frame, output: Output, shader: &CString, state: &mut [usize; 5], repeat: bool) -> Result<Picture, String> {
    let Output { width, height, .. } = output;
    let attrs = [0x3098i32, 3, 0x30fb, 1, 0x3038];
    let format = [0x3033i32, 1, 0x3040, 0x40, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3038];
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let request = [
        shader.as_ptr() as usize, attrs.as_ptr() as usize, frame.words.as_ptr() as usize,
        frame.bytes as usize, width.div_ceil(8) as usize, height.div_ceil(8) as usize,
        frame.words.len() * 4, pixels.len(), frame.passes.as_ptr() as usize, frame.passes.len(), 0, format.as_ptr() as usize,
        pixels.as_mut_ptr() as usize, repeat as usize,
        c"GL_EXT_gpu_shader5".as_ptr() as usize, c"GL_OES_gpu_shader5".as_ptr() as usize,
    ];
    // SAFETY: the input slices and separate writable pixel buffer outlive dispatch.
    let status = unsafe { dispatch(request.as_ptr(), state.as_mut_ptr()) };
    if status != 0 {
        return Err(format!("GLES dispatch failed: {status:#x}"));
    }
    Ok(Picture { width, height, pixels })
}
