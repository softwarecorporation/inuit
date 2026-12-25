//! Win32 owns the client rectangle. Inuit supplies every pixel in it.

mod ime;
mod input;

use crate::Frames;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::Ime::ISC_SHOWUICOMPOSITIONWINDOW, WindowsAndMessaging::*},
};
use windows_sys::core::w;

/// Initial client size in points and window title.
pub struct Options {
    pub size: (f32, f32),
    pub title: String,
}

struct Dpi(DPI_AWARENESS_CONTEXT);

impl Drop for Dpi {
    fn drop(&mut self) {
        // SAFETY: show keeps this guard on the thread that changed its context.
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

struct Window<'a>(HWND, &'a RefCell<ime::Text>);

impl Drop for Window<'_> {
    fn drop(&mut self) {
        // SAFETY: this thread created the window and its presenter is gone.
        unsafe {
            if IsWindow(self.0) != 0 {
                SetWindowLongPtrW(self.0, GWLP_USERDATA, 0);
                DestroyWindow(self.0);
            }
        }
    }
}

// Windows can call back during a resize, capture change or even window creation.
// Keep flags in the window. Never borrow the screen across a callback.
unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: USER32 supplies the window and the suggested outer rectangle for
    // WM_DPICHANGED. The class reserves LONGs at offsets zero and four.
    unsafe {
        match message {
            WM_IME_SETCONTEXT => {
                // Inuit paints the preedit. Leave candidate windows to the IME.
                return DefWindowProcW(
                    hwnd,
                    message,
                    wp,
                    lp & !(ISC_SHOWUICOMPOSITIONWINDOW as isize),
                );
            }
            WM_IME_STARTCOMPOSITION
            | WM_IME_COMPOSITION
            | WM_IME_ENDCOMPOSITION
            | WM_IME_CHAR
            | WM_CHAR
            | WM_KILLFOCUS
            | WM_SETFOCUS => {
                // show installs the shared reference before showing the window
                // and Window clears it before the cell leaves scope.
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<ime::Text>;
                if let Some(text) = ptr.as_ref() {
                    if ime::handle(text, hwnd, message, wp, lp) {
                        return 0;
                    }
                    // DefWindowProc can copy the IME flags into WM_CHAR.
                    // A committed clause is not evidence of a held key.
                    if message == WM_IME_CHAR {
                        return DefWindowProcW(hwnd, message, wp, lp & !input::PREVIOUS_DOWN);
                    }
                }
            }
            WM_CLOSE => {
                // Let run drop the Vulkan surface before DestroyWindow.
                SetWindowLongW(hwnd, 4, 1);
                return 0;
            }
            WM_DPICHANGED => {
                let r = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                SetWindowLongW(hwnd, 0, 1);
            }
            WM_PAINT | WM_SIZE => {
                SetWindowLongW(hwnd, 0, 1);
                // DefWindowProc validates the update region for WM_PAINT.
            }
            _ => {}
        }
        DefWindowProcW(hwnd, message, wp, lp)
    }
}

fn dimensions(width: u32, height: u32) -> Result<(), String> {
    if !(1..=67_108_864).contains(&(u64::from(width) * u64::from(height))) {
        return Err("invalid window dimensions".into());
    }
    Ok(())
}

/// Show a screen on this thread until the window closes or drawing fails.
pub fn show(options: Options, mut frames: Box<dyn Frames>) -> Result<(), String> {
    let title: Vec<u16> = options.title.encode_utf16().chain([0]).collect();
    // SAFETY: both strings are terminated, the class and procedure live for
    // the process, and USER32 copies the title before CreateWindowExW returns.
    unsafe {
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if previous.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let _dpi = Dpi(previous);
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("Inuit.Screen"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpfnWndProc: Some(procedure),
            cbWndExtra: 8, // two LONGs: redraw and close
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let hwnd = CreateWindowExW(
            0,
            class.lpszClassName,
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let text = RefCell::new(ime::Text::default());
        let window = Window(hwnd, &text);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, std::ptr::from_ref(&text) as isize);
        let dpi = GetDpiForWindow(hwnd);
        let scale = dpi as f32 / 96.;
        let width = (options.size.0 * scale).round() as u32;
        let height = (options.size.1 * scale).round() as u32;
        dimensions(width, height)?;
        let mut r = RECT {
            right: width as i32,
            bottom: height as i32,
            ..Default::default()
        };
        if AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi) == 0
            || SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOMOVE | SWP_NOZORDER,
            ) == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        ShowWindow(hwnd, SW_SHOW);
        window.run(frames.as_mut())
    }
}

impl Window<'_> {
    fn run(&self, frames: &mut dyn Frames) -> Result<(), String> {
        let hwnd = self.0;
        // SAFETY: Window outlives this loop and owns the HWND on this thread.
        let mut direct = unsafe {
            inuit_gpu::vulkan::windows::Presenter::new(
                GetModuleHandleW(null()) as isize,
                hwnd as isize,
            )
        }
        .ok();
        let mut gpu = if direct.is_none() {
            inuit_gpu::Renderer::new().ok()
        } else {
            None
        };
        let mut events = input::Events::default();
        let capture = frames.key_capture();
        let mut msg = MSG::default();
        // SAFETY: the message queue and window belong to this thread. Only
        // messages returned by PeekMessageW are translated and dispatched.
        unsafe {
            loop {
                loop {
                    let queued = PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE);
                    // PeekMessage also dispatches sent messages, even when it
                    // returns zero. Drain them before the next key or frame.
                    self.1.borrow_mut().drain_into(&mut events);
                    if queued == 0 {
                        break;
                    }
                    if msg.message == WM_QUIT {
                        PostQuitMessage(msg.wParam as i32);
                        return Ok(());
                    }
                    if msg.hwnd != hwnd || !events.consume(&msg, capture.as_deref()) {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    if IsWindow(hwnd) == 0 || GetWindowLongW(hwnd, 4) != 0 {
                        return Ok(());
                    }
                }
                if IsWindow(hwnd) == 0 || GetWindowLongW(hwnd, 4) != 0 {
                    return Ok(());
                }
                if IsIconic(hwnd) == 0
                    && (SetWindowLongW(hwnd, 0, 0) != 0
                        || !events.input.is_empty()
                        || frames.needs_frame())
                {
                    let mut r = RECT::default();
                    if GetClientRect(hwnd, &mut r) == 0 {
                        return Err(std::io::Error::last_os_error().to_string());
                    }
                    if r.right > 0 && r.bottom > 0 {
                        let (width, height) = (r.right as u32, r.bottom as u32);
                        dimensions(width, height)?;
                        let scale = GetDpiForWindow(hwnd) as f32 / 96.;
                        let mut result = Err("screen gave no drawing records".into());
                        frames.frame_with_repeats(
                            width as f32 / scale,
                            height as f32 / scale,
                            scale,
                            &events.input,
                            &events.repeats,
                            &mut |source| {
                                if let Some(target) = &mut direct {
                                    match target.present(&source, width, height) {
                                        Ok(shown) => {
                                            if !shown {
                                                SetWindowLongW(hwnd, 0, 1);
                                            }
                                            result = Ok(());
                                            return;
                                        }
                                        Err(_) => {
                                            direct = None;
                                            gpu = inuit_gpu::Renderer::new().ok();
                                        }
                                    }
                                }
                                result = paint(&mut gpu, &source, width, height)
                                    .and_then(|pixels| self.present(width, height, &pixels));
                            },
                        )?;
                        events.input.clear();
                        events.repeats.clear();
                        result?;
                    }
                }
                if MsgWaitForMultipleObjectsEx(0, null(), 16, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
                    == WAIT_FAILED
                {
                    return Err(std::io::Error::last_os_error().to_string());
                }
            }
        }
    }

    fn present(&self, width: u32, height: u32, pixels: &[u8]) -> Result<(), String> {
        if pixels.len() != width as usize * height as usize * 4 {
            return Err("wrong window buffer size".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: 32-bit rows are DWORD aligned in length, and the slice
        // holds every requested row until the synchronous transfer returns.
        unsafe {
            let dc = GetDC(self.0);
            if dc.is_null() {
                return Err("no window device context".into());
            }
            let rows = SetDIBitsToDevice(
                dc,
                0,
                0,
                width,
                height,
                0,
                0,
                0,
                height,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
            ReleaseDC(self.0, dc);
            if rows == 0 {
                return Err("SetDIBitsToDevice failed".into());
            }
        }
        Ok(())
    }
}

fn paint(
    gpu: &mut Option<inuit_gpu::Renderer>,
    source: &inuit_gpu::Source<'_>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    if let Some(renderer) = gpu {
        match renderer.render(source, width, height) {
            Ok(picture) => return Ok(picture.pixels),
            Err(_) => *gpu = None,
        }
    }
    let stride = width as usize * 4;
    let mut pixels = vec![0; stride * height as usize];
    let mut scratch = vec![0; inuit_soft::scratch_bytes(source.records)];
    inuit_soft::paint_with_scratch(
        source.records,
        &(source.masks, source.pictures),
        &mut inuit_soft::Target {
            width,
            height,
            stride,
            pixels: &mut pixels,
        },
        &mut scratch,
    )
    .map_err(|_| "cannot paint window")?;
    Ok(pixels)
}
