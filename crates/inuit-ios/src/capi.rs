//! The C interface of the view on iOS and Mac Catalyst, published in
//! `include/inuit_ios.h`. The structures and the codes of the header are in
//! `interface`, and a test keeps them true to the header on every target.
//!
//! A program in Swift, Objective-C or Objective-C++ calls these functions
//! without writing Rust. Each function is called on the main thread. The
//! functions return a code or write a reason where a C program can read it, and
//! they never unwind: a panic inside the screen would stop the program, as the
//! Rust runtime does for a function that C calls.
//!
//! The test `tests/interface.rs` checks the layout of the structures against
//! the header, so the document and the code cannot drift apart.

use core::ffi::c_char;
use core::ffi::c_void;
use std::cell::Cell;
use std::rc::Rc;

use inuit::{Host, ScreenFrames, ScreenHandle};
use inuit_core::scratch::Scratch;
use inuit_core::read_view_ir;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};

use crate::view::{self, Attached};

use crate::interface::{BAD_DATA, DRAWN, UNCHANGED, Event, Fonts, Rect};

/// A screen shown in a view of a program, as the header's `inuit_view`.
pub struct View {
    shown: Attached,
    handle: ScreenHandle,
    /// Set when the view is detached. A frame that was being drawn at that
    /// moment may still go through the rest of its input, and the program must
    /// not hear of it.
    ended: Rc<Cell<bool>>,
}

/// The bytes a pointer and a length name, or none when the pointer is null or
/// the length is zero.
///
/// # Safety
///
/// `data` must point to `length` bytes that nothing changes during the call, or
/// be null with any length.
unsafe fn bytes(data: *const u8, length: usize) -> Option<&'static [u8]> {
    if data.is_null() || length == 0 {
        return None;
    }
    // SAFETY: the caller promises that `length` bytes start at `data`.
    Some(unsafe { core::slice::from_raw_parts(data, length) })
}

/// The host that draws with the fonts a program gave, or with the font of the
/// phone when it gave none.
fn host(fonts: Option<&Fonts>) -> Result<Host, String> {
    let Some(fonts) = fonts else {
        let (font, face) = crate::font::system_font()?;
        return Host::new(font, face);
    };
    // SAFETY: the caller promises that `fonts` points to a structure of three fonts whose bytes are readable.
    let (sans, bold, mono) = unsafe {
        (
            bytes(fonts.sans.file, fonts.sans.length),
            bytes(fonts.bold.file, fonts.bold.length),
            bytes(fonts.mono.file, fonts.mono.length),
        )
    };
    let sans = sans.ok_or("the sans font is missing: give Inuit a TrueType or OpenType file")?;
    let mut host = Host::new(sans.to_vec(), fonts.sans.face)?;
    if let Some(bold) = bold {
        host.set_bold_font(bold.to_vec(), fonts.bold.face)?;
    }
    if let Some(mono) = mono {
        host.set_mono_font(mono.to_vec(), fonts.mono.face)?;
    }
    Ok(host)
}

/// Writes why a function failed, where the program can read it.
fn fail(error: *mut c_char, capacity: usize, reason: &str) {
    if error.is_null() || capacity == 0 {
        return;
    }
    let room = capacity - 1;
    let mut end = reason.len().min(room);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    // SAFETY: the caller promises that `capacity` bytes start at `error`.
    unsafe {
        core::ptr::copy_nonoverlapping(reason.as_ptr(), error as *mut u8, end);
        error.add(end).write(0);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_ios_attach(
    parent: *mut c_void,
    frame: Rect,
    source: *const u8,
    source_length: usize,
    fonts: *const Fonts,
    event: Event,
    user: *mut c_void,
    error: *mut c_char,
    error_capacity: usize,
) -> *mut View {
    if parent.is_null() {
        fail(error, error_capacity, "the parent view is missing");
        return core::ptr::null_mut();
    }
    // SAFETY: the caller promises that `parent` is a view of UIKit, that `source` holds `source_length` bytes, and that `fonts` is a structure of fonts or null.
    let (parent, screen, fonts) = unsafe {
        (
            &*(parent as *const objc2_ui_kit::UIView),
            bytes(source, source_length),
            fonts.as_ref(),
        )
    };
    let rect = CGRect { origin: CGPoint { x: frame.x as f64, y: frame.y as f64 }, size: CGSize { width: frame.width as f64, height: frame.height as f64 } };
    let ended = Rc::new(Cell::new(false));
    let made: Result<ScreenFrames, String> = screen.ok_or_else(|| "the screen is missing: give Inuit an .inui file".to_string()).and_then(|screen| {
        let mut host = host(fonts)?;
        crate::font::add_fallbacks(&mut host)?;
        // An `.inui` file is lowered here. Anything else is View IR as JSON.
        let screen = match std::str::from_utf8(screen) {
            Ok(template) if !template.trim_start().starts_with('{') => ScreenFrames::new(host, template, b"{}"),
            // View IR was lowered already, so it is read as it is, and it is
            // read once here: a document Inuit cannot draw is refused now, and
            // not by its first frame. It takes the focus when it opens, as a
            // template does.
            _ => {
                readable(screen)?;
                Ok(ScreenFrames::from_ir(host, screen.to_vec(), b"{}")?.autofocus())
            }
        }?;
        let ended = Rc::clone(&ended);
        Ok(screen
            .on_event(move |line| {
                if ended.get() {
                    return;
                }
                if let Some(event) = event {
                    // SAFETY: the program gave the callback to be called with its own `user`.
                    unsafe { event(user, line.as_ptr(), line.len()) };
                }
            })
            .into())
    });
    let screen = match made {
        Ok(screen) => screen,
        Err(reason) => {
            fail(error, error_capacity, &reason);
            return core::ptr::null_mut();
        }
    };
    let handle = screen.handle();
    match view::attach_screen(parent, rect, crate::screen::Screen::Inuit(Box::new(screen))) {
        Ok(shown) => Box::into_raw(Box::new(View { shown, handle, ended })),
        Err(reason) => {
            fail(error, error_capacity, &reason);
            core::ptr::null_mut()
        }
    }
}

/// Reads View IR as a frame does, so that a screen Inuit cannot draw is
/// refused when it is attached and not at its first frame. A binding that
/// names data the program has not given yet is no fault of the screen: every
/// frame reads the screen again with the data.
fn readable(ir: &[u8]) -> Result<(), String> {
    // As much memory as a host draws a frame in.
    let mut arena = vec![0u8; 4 * 1024 * 1024];
    match read_view_ir(ir, Some(b"{}"), 1.0, &mut Scratch::new(&mut arena)) {
        Ok(_) | Err(inuit_core::ReadError::UnsupportedExpression { .. }) => Ok(()),
        Err(error) => Err(format!("the screen is not View IR that Inuit can read: {error}")),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_ios_set_frame(view: *mut View, frame: Rect) {
    let Some(view) = (unsafe { view.as_ref() }) else { return };
    let rect = CGRect { origin: CGPoint { x: frame.x as f64, y: frame.y as f64 }, size: CGSize { width: frame.width as f64, height: frame.height as f64 } };
    view.shown.set_frame(rect);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_ios_set_data(view: *mut View, data: *const u8, length: usize) -> i32 {
    let Some(view) = (unsafe { view.as_ref() }) else { return BAD_DATA };
    let Some(data) = (unsafe { bytes(data, length) }) else { return BAD_DATA };
    match view.handle.set_data(data) {
        Ok(false) => UNCHANGED,
        Ok(true) => {
            view.shown.wake();
            DRAWN
        }
        Err(_) => BAD_DATA,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_ios_detach(view: *mut View) {
    if view.is_null() {
        return;
    }
    let view = unsafe { Box::from_raw(view) };
    view.ended.set(true);
    drop(view);
}
