//! Packs Inuit's C interface as one static library.
//!
//! A static library holds everything the interface needs, with nothing left to
//! a loader: the five crates of the core, the compiler's own routines for
//! copying memory and for floating point, and a panic handler. The payload
//! that a guest loads is made from it by `scripts/inuit-payload.sh`.
//!
//! The core never panics: every condition it can meet is returned as an error.
//! An image still needs a handler to link. If one were reached all the same,
//! the handler stops instead of unwinding into the caller.

#![no_std]

pub use inuit_abi::*;

// The handler exists only in an image without a standard library, which has
// none of its own. On a host the standard library supplies one.
#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {}
}
