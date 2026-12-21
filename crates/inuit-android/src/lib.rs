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

// The drawing code of this crate comes with its first build for Android.
