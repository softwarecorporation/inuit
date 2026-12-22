//! Shows an Inuit screen on the surface of an Android program, drawn with
//! Vulkan.
//!
//! Inuit draws a screen that is described in an `.inui` file onto a surface
//! that the program owns. It makes a Vulkan swapchain on that surface and no
//! view of its own, because a view on Android is written in Kotlin: the view of
//! the program forwards a touch and the keyboard to the C interface of
//! `include/inuit_android.h`, which a program in C or C++ can also call
//! directly.
//!
//! The screen itself is `inuit::ScreenFrames`, which keeps the data and the
//! fields of the screen and is built for every target.

#![forbid(unsafe_op_in_unsafe_fn)]

pub mod interface;

/// Writes one line to the log of the system, where `adb logcat -s inuit` shows
/// it. The error output of Rust does not reach the log of Android.
#[cfg(target_os = "android")]
pub(crate) fn log(message: &str) {
    // SAFETY: These are the functions of `liblog`.
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: i32, tag: *const core::ffi::c_char, text: *const core::ffi::c_char) -> i32;
    }
    let Ok(text) = std::ffi::CString::new(message) else { return };
    // SAFETY: the tag and the text end with a zero byte.
    unsafe { __android_log_write(6, c"inuit".as_ptr(), text.as_ptr()) };
}

#[cfg(all(test, not(target_os = "android")))]
mod tests;
#[cfg(all(test, not(target_os = "android")))]
fn log(message: &str) {
    eprintln!("{message}");
}

#[cfg(any(test, target_os = "android"))]
mod capi;
#[cfg(any(test, target_os = "android"))]
mod font;
#[cfg(target_os = "android")]
mod jni;
#[cfg(any(test, target_os = "android"))]
mod screen;
