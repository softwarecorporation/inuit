mod keys;
mod wayland;
mod x11;

#[cfg(target_os = "linux")]
mod compose;
#[cfg(target_os = "linux")]
mod host;
#[cfg(target_os = "linux")]
use host::{Host, readable};
#[cfg(target_os = "linux")]
pub use host::{Options, show};
#[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
pub use host::{LinuxFrames, show_with_origin};
