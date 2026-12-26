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

#[cfg(target_os = "linux")]
fn monotonic_ns() -> String {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the kernel writes one timespec to a live, aligned value.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) } == 0 {
        (i128::from(t.tv_sec) * 1_000_000_000 + i128::from(t.tv_nsec)).to_string()
    } else {
        "unknown".into()
    }
}
