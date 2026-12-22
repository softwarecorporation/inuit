//! Exercise the public window loop, including the transfer to the client DC.
#![cfg(windows)]

use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::time::Duration;

use inuit::{Host, ScreenFrames};
use inuit_gpu::Source;
use inuit_window::{Frames, Input, Key, Options, show};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const SIZE: (f32, f32) = (360., 400.);

fn client_pixels(window: HWND, width: i32, height: i32) -> Vec<u8> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    // The window is live on this thread. Flush before reading the top-down
    // 32-bit rows, and copy them before deselecting and deleting the DIB.
    unsafe {
        let client = GetDC(window);
        assert!(!client.is_null());
        let memory = CreateCompatibleDC(client);
        assert!(!memory.is_null());
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(client, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bitmap.is_null() && !bits.is_null());
        let previous = SelectObject(memory, bitmap);
        assert!(!previous.is_null());
        assert_ne!(
            BitBlt(memory, 0, 0, width, height, client, 0, 0, SRCCOPY),
            0
        );
        assert_ne!(GdiFlush(), 0);
        let len = width as usize * height as usize * 4;
        let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(window, client);
        pixels
    }
}

enum Stage {
    First,
    ReadBack(Vec<u8>),
    Input { seen: usize, x: isize, y: isize },
    Closing,
}

struct Probe {
    screen: ScreenFrames,
    title: Vec<u16>,
    stage: Stage,
    complete: Rc<Cell<bool>>,
}

impl Frames for Probe {
    fn needs_frame(&self) -> bool {
        matches!(self.stage, Stage::ReadBack(_)) || self.screen.needs_frame()
    }

    fn frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(Source<'_>),
    ) -> Result<(), String> {
        // The title is unique to this process and NUL-terminated.
        let window = unsafe { FindWindowW(null(), self.title.as_ptr()) };
        assert!(!window.is_null());
        let mut rect = RECT::default();
        assert_ne!(unsafe { GetClientRect(window, &mut rect) }, 0);
        let (w, h) = (rect.right, rect.bottom);
        assert!(w > 0 && h > 0);
        assert_eq!(scale, unsafe { GetDpiForWindow(window) } as f32 / 96.);
        assert_eq!(
            (w, h),
            (
                (SIZE.0 * scale).round() as i32,
                (SIZE.1 * scale).round() as i32
            )
        );
        assert_eq!(
            (w, h),
            (
                (width * scale).round() as i32,
                (height * scale).round() as i32
            )
        );

        match &mut self.stage {
            Stage::First => {
                let stride = w as usize * 4;
                let mut expected = vec![0; stride * h as usize];
                self.screen
                    .frame(width, height, scale, input, &mut |source| {
                        let mut target = inuit_soft::Target {
                            pixels: &mut expected,
                            stride,
                            width: w as u32,
                            height: h as u32,
                        };
                        let mut scratch = vec![0; inuit_soft::scratch_bytes(source.records)];
                        inuit_soft::paint_with_scratch(
                            source.records,
                            &(source.masks, source.pictures),
                            &mut target,
                            &mut scratch,
                        )
                        .unwrap();
                        draw(source);
                    })?;
                assert!(
                    expected
                        .chunks_exact(4)
                        .any(|pixel| pixel[..3] != expected[..3]),
                    "blank companion frame"
                );
                self.stage = Stage::ReadBack(expected);
                return Ok(());
            }
            Stage::ReadBack(expected) => {
                // The first draw callback may return before presentation. Read
                // its pixels on the next frame, before drawing anything else.
                let actual = client_pixels(window, w, h);
                assert_eq!(actual.len(), expected.len());
                let worst = actual
                    .iter()
                    .zip(expected.iter())
                    .enumerate()
                    .filter(|(i, _)| i % 4 != 3)
                    .map(|(i, (a, b))| (a.abs_diff(*b), i))
                    .max()
                    .unwrap();
                eprintln!(
                    "{w}x{h} client: largest BGR difference {} at byte {}",
                    worst.0, worst.1
                );
                assert_eq!(worst.0, 0);
                let [left, top, width, height] = self
                    .screen
                    .accessibility()
                    .iter()
                    .filter(|c| c.role == inuit_core::tree::Role::Button)
                    .nth(1)
                    .expect("Ridge map button")
                    .rect;
                let x = ((left + width / 2.) * scale).round() as isize;
                let y = ((top + height / 2.) * scale).round() as isize;
                assert!((0..w as isize).contains(&x) && (0..h as isize).contains(&y));
                let click = (y << 16) | x;
                unsafe {
                    assert_ne!(PostMessageW(window, WM_LBUTTONDOWN, 1, click), 0);
                    assert_ne!(PostMessageW(window, WM_LBUTTONUP, 0, click), 0);
                    assert_ne!(PostMessageW(window, WM_KEYDOWN, VK_TAB as usize, 1), 0);
                }
                self.stage = Stage::Input { seen: 0, x, y };
            }
            Stage::Input { seen, x, y } => {
                let expected = [
                    Input::PressDown(*x as f32, *y as f32),
                    Input::PressUp(*x as f32, *y as f32),
                    Input::Key(Key::Tab),
                ];
                for event in input
                    .iter()
                    .filter(|event| !matches!(event, Input::Hover(_)))
                {
                    assert_eq!(expected.get(*seen), Some(event));
                    *seen += 1;
                }
                if *seen == expected.len() {
                    self.screen.frame(width, height, scale, input, draw)?;
                    assert_ne!(unsafe { PostMessageW(window, WM_CLOSE, 0, 0) }, 0);
                    self.complete.set(true);
                    self.stage = Stage::Closing;
                    return Ok(());
                }
            }
            Stage::Closing => {}
        }
        self.screen.frame(width, height, scale, input, draw)
    }
}

#[test]
#[ignore = "requires the Windows desktop with Vulkan drivers disabled, see ci.yml"]
fn companion_reaches_the_client_and_receives_click_and_tab() {
    // Bound even a stalled message pump. All Win32 and screen work stays on
    // the thread that owns the window.
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let chosen = Rc::new(Cell::new(false));
        let action = chosen.clone();
        let screen = ScreenFrames::new(
            Host::new(font.to_vec(), 0).unwrap(),
            include_str!("../../../examples/companion/CompanionScreen.inui"),
            include_bytes!("../../../examples/companion/context.json"),
        )
        .unwrap()
        .on_event(move |line| {
            if line.contains(r#""event":"choose:1""#) {
                action.set(true);
            }
        });
        let title = format!("Inuit companion test {}", std::process::id());
        let complete = Rc::new(Cell::new(false));
        let probe = Probe {
            screen,
            title: title.encode_utf16().chain([0]).collect(),
            stage: Stage::First,
            complete: complete.clone(),
        };
        show(Options { size: SIZE, title }, Box::new(probe)).unwrap();
        assert!(chosen.get(), "the companion did not emit choose:1");
        send.send(complete.get()).unwrap();
    });
    assert!(
        receive
            .recv_timeout(Duration::from_secs(30))
            .expect("Windows presentation and input"),
        "window closed before receiving click and Tab"
    );
}

#[test]
#[ignore = "requires a desktop and a Vulkan Win32 presentation queue"]
fn swapchain_survives_resize_with_a_pending_frame() {
    use inuit_gpu::vulkan::windows::Presenter;
    use std::time::Instant;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::core::w;

    // A borderless popup has the requested client extent. Use the presenter
    // directly so falling back to a DIB cannot satisfy this test.
    unsafe {
        let instance = GetModuleHandleW(null());
        let hwnd = CreateWindowExW(
            0,
            w!("STATIC"),
            w!("Inuit Vulkan"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            128,
            96,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        assert!(!hwnd.is_null());
        let mut presenter = Presenter::new(instance as isize, hwnd as isize).unwrap();
        let source = Source {
            records: &[],
            masks: &[],
            pictures: &[],
            marks: &[],
        };
        for (width, height) in [(128, 96), (157, 103), (157, 103), (128, 96)] {
            assert_ne!(
                SetWindowPos(hwnd, null_mut(), 0, 0, width, height, SWP_NOZORDER),
                0
            );
            let start = Instant::now();
            loop {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                if presenter
                    .present(&source, width as u32, height as u32)
                    .unwrap()
                {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(15),
                    "no presentation at {width}x{height}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        drop(presenter);
        assert_ne!(DestroyWindow(hwnd), 0);
    }
}
