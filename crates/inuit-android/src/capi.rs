//! The C interface of a screen on Android, published in
//! `include/inuit_android.h`.
//!
//! A program in Kotlin reaches it through JNI, and a program in C or C++ calls
//! it directly. Each function is called on the main thread. The functions
//! return a code or write a reason where a C program can read it, and they never
//! unwind: a panic inside the screen would stop the program, as the Rust runtime
//! does for a function that C calls.

use core::ffi::{c_char, c_void};

use inuit::ScreenFrames;
use inuit_core::scratch::Scratch;
use inuit_core::{ReadError, read_view_ir};
use inuit_gpu::ANativeWindow;

use crate::interface::{BAD_DATA, DRAWN, Event, Font, Fonts, UNCHANGED};
use crate::screen::{Kept, Screen};

/// The files the system draws its default text with, which are under
/// `/system/fonts` on Android: Roboto Regular, Roboto Bold for the heavier text,
/// and Droid Sans Mono for the monospace family.
const SYSTEM_SANS: &str = "/system/fonts/Roboto-Regular.ttf";
const SYSTEM_BOLD: &str = "/system/fonts/Roboto-Bold.ttf";
const SYSTEM_MONO: &str = "/system/fonts/DroidSansMono.ttf";

/// The bytes a pointer and a length name, or none when the pointer is null or
/// the length is zero.
///
/// # Safety
///
/// `data` must point to `length` bytes that nothing changes during the call, or
/// be null with any length.
unsafe fn bytes<'a>(data: *const u8, length: usize) -> Option<&'a [u8]> {
    if data.is_null() || length == 0 {
        return None;
    }
    // SAFETY: the caller promises that `length` bytes start at `data`.
    Some(unsafe { core::slice::from_raw_parts(data, length) })
}

/// The bytes of a font that was given, or none.
///
/// # Safety
///
/// The font's `file` must point to its `length` bytes, or be null.
unsafe fn given(font: &Font) -> Option<&'static [u8]> {
    // SAFETY: the caller promises that the bytes of the font are readable.
    unsafe { bytes(font.file, font.length) }
}

/// The host that draws with the fonts a program gave, or with the font of the
/// phone when it gave none.
///
/// # Safety
///
/// `fonts` must point to a structure of three fonts whose bytes are readable.
pub(crate) unsafe fn host(fonts: Option<&Fonts>) -> Result<inuit::Host, String> {
    let Some(fonts) = fonts else {
        return system_host();
    };
    // SAFETY: the caller promises that the bytes of each font are readable.
    unsafe {
        let sans = given(&fonts.sans).ok_or("the sans font is missing: give Inuit a TrueType or OpenType file")?;
        let mut host = inuit::Host::new(sans.to_vec(), fonts.sans.face)?;
        if let Some(bold) = given(&fonts.bold) {
            host.set_bold_font(bold.to_vec(), fonts.bold.face)?;
        }
        if let Some(mono) = given(&fonts.mono) {
            host.set_mono_font(mono.to_vec(), fonts.mono.face)?;
        }
        Ok(host)
    }
}

/// The host that draws with the font of the phone: Roboto Regular, with Roboto
/// Bold for the heavier text and Droid Sans Mono for the monospace family,
/// where the system has them.
fn system_host() -> Result<inuit::Host, String> {
    let sans = std::fs::read(SYSTEM_SANS).map_err(|_| "no font of the phone could be read; give Inuit a TrueType or OpenType file".to_string())?;
    let mut host = inuit::Host::new(sans, 0)?;
    if let Ok(bold) = std::fs::read(SYSTEM_BOLD) {
        host.set_bold_font(bold, 0)?;
    }
    if let Ok(mono) = std::fs::read(SYSTEM_MONO) {
        host.set_mono_font(mono, 0)?;
    }
    Ok(host)
}

/// The screen of a program: its source lowered or read once, and its events
/// reported to `event`. The screen has no data until it is given some.
fn lowered(source: &[u8], fonts: Option<&Fonts>, event: impl FnMut(&str) + 'static) -> Result<ScreenFrames, String> {
    // SAFETY: the caller promises that `fonts` is a structure of fonts or null.
    let host = unsafe { host(fonts)? };
    // An `.inui` file is lowered here. Anything else is View IR as JSON.
    let screen = match std::str::from_utf8(source) {
        Ok(template) if !template.trim_start().starts_with('{') => ScreenFrames::new(host, template, b"{}"),
        // View IR was lowered already, so it is read as it is, and it is read
        // once here: a document Inuit cannot draw is refused now, and not by
        // its first frame. It takes the focus when it opens, as a template does.
        _ => {
            readable(source)?;
            Ok(ScreenFrames::from_ir(host, source.to_vec(), b"{}")?.autofocus())
        }
    }?;
    Ok(screen.on_event(event))
}

/// Reads View IR as a frame does, so that a screen Inuit cannot draw is
/// refused when it is attached and not at its first frame. A binding that
/// names data the program has not given yet is no fault of the screen: every
/// frame reads the screen again with the data.
fn readable(ir: &[u8]) -> Result<(), String> {
    // As much memory as a host draws a frame in.
    let mut arena = vec![0u8; 4 * 1024 * 1024];
    match read_view_ir(ir, Some(b"{}"), 1.0, &mut Scratch::new(&mut arena)) {
        Ok(_) | Err(ReadError::UnsupportedExpression { .. }) => Ok(()),
        Err(error) => Err(format!("the screen is not View IR that Inuit can read: {error}")),
    }
}

/// Writes why a function failed, where the program can read it.
///
/// # Safety
///
/// `error` must point to `capacity` writable bytes, or be null.
unsafe fn fail(error: *mut c_char, capacity: usize, reason: &str) {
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

/// Shows a screen on the surface of `window`, with the scale of the surface in
/// device pixels for each point. The caller keeps the screen. This is what the
/// header's `inuit_android_attach` does, and what the layer that Kotlin reaches
/// through JNI does with bytes it has already.
pub(crate) fn attach(window: *mut ANativeWindow, scale: f32, source: &[u8], fonts: Option<&Fonts>, event: impl FnMut(&str) + 'static) -> Result<Screen, String> {
    if window.is_null() {
        return Err("no surface was given for the screen".into());
    }
    let screen = lowered(source, fonts, event)?;
    let handle = screen.handle();
    Kept::new(scale, Box::new(screen), handle)?.attach(window)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_attach(
    window: *mut ANativeWindow,
    scale: f32,
    source: *const u8,
    source_length: usize,
    fonts: *const Fonts,
    event: Event,
    user: *mut c_void,
    error: *mut c_char,
    error_capacity: usize,
) -> *mut Screen {
    // SAFETY: the caller promises that `source` holds `source_length` bytes and that `fonts` is a structure of fonts or null.
    let (source, fonts) = unsafe { (bytes(source, source_length), fonts.as_ref()) };
    let Some(source) = source else {
        // SAFETY: the caller promises that `error` holds `error_capacity` bytes or is null.
        unsafe { fail(error, error_capacity, "the screen is missing: give Inuit an .inui file") };
        return core::ptr::null_mut();
    };
    match attach(window, scale, source, fonts, move |line| {
        if let Some(event) = event {
            // SAFETY: the program gave the callback to be called with its own `user`.
            unsafe { event(user, line.as_ptr(), line.len()) };
        }
    }) {
        Ok(screen) => Box::into_raw(Box::new(screen)),
        Err(reason) => {
            // SAFETY: the caller promises that `error` holds `error_capacity` bytes or is null.
            unsafe { fail(error, error_capacity, &reason) };
            core::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_set_frame(view: *mut Screen, _width: u32, _height: u32) {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null.
    if let Some(view) = unsafe { view.as_mut() } {
        view.set_frame();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_set_data(view: *mut Screen, data: *const u8, length: usize) -> i32 {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null, and that `data` holds `length` bytes.
    let (view, data) = unsafe { (view.as_mut(), bytes(data, length)) };
    let Some((view, data)) = view.zip(data) else { return BAD_DATA };
    match view.set_data(data) {
        Ok(false) => UNCHANGED,
        Ok(true) => DRAWN,
        Err(_) => BAD_DATA,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_frame(view: *mut Screen) -> i32 {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null.
    let Some(view) = (unsafe { view.as_mut() }) else { return 0 };
    view.frame() as i32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_tap(view: *mut Screen, x: f32, y: f32) {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null.
    if let Some(view) = unsafe { view.as_mut() } {
        view.tap(x, y);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_scroll(view: *mut Screen, x: f32, y: f32, dx: f32, dy: f32) {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null.
    if let Some(view) = unsafe { view.as_mut() } {
        view.scroll(x, y, dx, dy);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_text(view: *mut Screen, text: *const u8, length: usize) {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null, and that `text` holds `length` bytes.
    let (view, text) = unsafe { (view.as_mut(), bytes(text, length)) };
    if let Some((view, text)) = view.zip(text) {
        view.text(text);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_composing(view: *mut Screen, text: *const u8, length: usize, cursor: i32) {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null, and that `text` holds `length` bytes.
    let (view, text) = unsafe { (view.as_mut(), bytes(text, length)) };
    if let Some((view, text)) = view.zip(text) {
        view.composing(text, cursor);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_unmark(view: *mut Screen) {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null.
    if let Some(view) = unsafe { view.as_mut() } {
        view.unmark();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_key(view: *mut Screen, key: i32) {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null.
    if let Some(view) = unsafe { view.as_mut() } {
        view.key(key);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_selection(view: *mut Screen, selection: *mut i32, composing: *mut i32) -> i32 {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null, and that each pointer holds two `int32_t` or is null.
    let (view, selection, composing) = unsafe { (view.as_ref(), selection, composing) };
    let Some((caret, marked)) = view.and_then(|view| view.selection()) else { return 0 };
    // SAFETY: as above.
    unsafe {
        if !selection.is_null() {
            selection.copy_from_nonoverlapping(caret.as_ptr(), 2);
        }
        if !composing.is_null() {
            let range = marked.map_or([-1, -1], |(start, end)| [start as i32, end as i32]);
            composing.copy_from_nonoverlapping(range.as_ptr(), 2);
        }
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_caret(view: *mut Screen, rect: *mut f32) -> i32 {
    // SAFETY: the caller promises that `view` is a screen Inuit made, or null, and that `rect` holds four `float` or is null.
    let (view, rect) = unsafe { (view.as_ref(), rect) };
    let Some(rect_of) = view.and_then(|view| view.caret()) else { return 0 };
    // SAFETY: as above.
    unsafe {
        if !rect.is_null() {
            rect.copy_from_nonoverlapping(rect_of.as_ptr(), 4);
        }
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_android_detach(view: *mut Screen) {
    if !view.is_null() {
        // SAFETY: the caller promises that `view` is a screen Inuit made.
        drop(unsafe { Box::from_raw(view) });
    }
}
