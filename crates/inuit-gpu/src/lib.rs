//! Draws an Inuit scene with a graphics processor.
//!
//! The backend takes the same drawing records as `inuit-soft` and gives the
//! same picture. Its shader has the same two functions for a rounded
//! rectangle, so a test can compare the two pictures pixel by pixel.
//!
//! On macOS it calls Metal directly, through bindings to the Metal framework
//! and no graphics library above it. Other systems are not built yet.

#![forbid(unsafe_op_in_unsafe_fn)]

#[cfg(target_os = "macos")]
pub mod metal;

#[cfg(target_os = "macos")]
pub use metal::{Picture, Renderer, Source, TOLERANCE};
