//! Shows an Inuit screen in a view of a UIKit program, on iOS and Mac Catalyst,
//! drawn with Metal.
//!
//! Inuit makes a view of its own and adds it to a view of the program. The layer
//! of that view is the Metal layer, and the screen is drawn into it by Metal:
//! no window is made, and no view library and no graphics library sits between
//! Inuit and the system.
//!
//! The program gives the screen once and then its data, and Inuit calls the
//! program back with one JSON object on one line for each event. A program
//! written in Swift, Objective-C or Objective-C++ calls [`attach`] through the
//! C interface of `include/inuit_ios.h`, so it needs no Rust. In Rust, a program calls [`attach`] directly.
//!
//! The screen itself is `inuit::ScreenFrames`, which keeps the data and the
//! fields of the screen and is built for every target.

#![forbid(unsafe_op_in_unsafe_fn)]

pub mod interface;

#[cfg(any(target_os = "ios", test))]
mod screen;

#[cfg(target_os = "ios")]
mod capi;
#[cfg(target_os = "ios")]
mod font;
#[cfg(target_os = "ios")]
mod view;

#[cfg(target_os = "ios")]
pub use view::{Attached, attach};
