//! Draws an Inuit scene with a graphics processor.
//!
//! The backend takes the same drawing records as `inuit-soft` and gives the
//! same picture. Its shader has the same two functions for a rounded
//! rectangle, so a test can compare the two pictures pixel by pixel.
//!
//! On macOS and iOS it calls Metal directly, through bindings to the Metal
//! framework and no graphics library above it. Feature `vulkan` adds direct
//! Vulkan calls on the other systems.

#![forbid(unsafe_op_in_unsafe_fn)]

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod metal;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use metal::Renderer;

#[cfg(all(feature = "vulkan", not(inuit_gles)))]
pub mod vulkan;

#[cfg(inuit_gles)]
#[path = "vulkan.rs"]
mod compute;
#[cfg(inuit_gles)]
#[path = "gles.rs"]
pub mod vulkan;

#[cfg(all(feature = "vulkan", target_os = "android"))]
pub mod android;

#[cfg(all(feature = "vulkan", target_os = "android"))]
pub use android::{ANativeWindow, Outcome, Presenter};

#[cfg(any(target_os = "linux", test))]
pub mod kms;

#[cfg(all(feature = "vulkan", not(any(target_os = "macos", target_os = "ios"))))]
pub use vulkan::Renderer;

/// Maximum per-channel difference from the processor in parity tests.
pub const TOLERANCE: u8 = 4;

// Like inuit-soft, round the group's viewport out to whole pixels. Its clip
// applies only when compositing, not when sampling the blur.
#[cfg(any(target_os = "macos", target_os = "ios", feature = "vulkan"))]
fn blur_bounds([x, y, w, h]: [f32; 4], width: u32, height: u32) -> [u32; 4] {
    [x.floor() as u32, y.floor() as u32, ((x + w).ceil() as u32).min(width), ((y + h).ceil() as u32).min(height)]
}

#[cfg(any(target_os = "macos", target_os = "ios", feature = "vulkan"))]
fn validate_effects(records: &[inuit_scene::DrawRecord]) -> Result<(), String> {
    inuit_scene::validate_effects(records).map_err(|error| match error {
        inuit_scene::EffectError::Unknown(kind) => format!("unknown effect or clip shape {kind}"),
        inuit_scene::EffectError::Invalid => "invalid effect or clip table entry or index".into(),
    })
}

/// A picture in rows of blue, green, red and an unused byte.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The parts of a screen a backend draws.
pub struct Source<'a> {
    pub records: &'a [inuit_scene::DrawRecord],
    pub masks: &'a [inuit_text::MaskPage<'a>],
    pub pictures: &'a [inuit_text::RgbaPage<'a>],
    /// For each page of masks, a mark that changes when the page does, as
    /// `inuit_text::AtlasPage::mark` gives. A backend keeps a page it has
    /// already been given while its mark stays the same. A page with no mark,
    /// or with a zero mark, is told apart from the last frame by its bytes.
    ///
    /// Marks are local to an atlas. Two atlases can give different pixels
    /// the same mark at the same page index. Keep one renderer per atlas
    /// or pass `marks: &[]` on every frame when sharing a renderer.
    pub marks: &'a [u64],
}
