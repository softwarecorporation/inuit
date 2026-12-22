//! The code of Inuit that is written in Inauguration, bound so that Rust can
//! call it.
//!
//! Each file `inaug/<name>.in` is one piece, which the build script of this
//! crate compiles into a static library when it finds Inauguration's compiler
//! `in` on the PATH or in `~/.cargo/bin`, and links into what uses the crate.
//! `INUIT_INAUGURATION=off` makes it build nothing, and the Rust of every part
//! is called then, as it is without the compiler. The binding of a library is
//! `src/<name>.rs`, with `_` for every `-` in its name. The build script lists
//! the bindings of `src/`, so a new piece needs no change to any other file. A
//! binding gives the functions of its library when it is linked and `None` when
//! it is not, so a test can say so and pass on every machine.
//!
//! Every argument and every result of these functions is an integer of 64
//! bits, except in the binding of `inaug/math.in`, where they are numbers of
//! 32 bits. Each function writes only into memory the caller lends, as its
//! file of Inauguration says.
//!
//! A binding must name every function of its library. A call from one function
//! of the library to another is a branch to a fixed distance, which nothing
//! lets the linker repair. Rust has the linker remove the code that nothing
//! uses, and a function that nothing names disappears, so the calls around it
//! end in other code. The binding of the editing does it with a private field
//! that holds the functions only its own library calls, and [`Edit::kept`]
//! counts them.
//!
//! A library that calls `load8` or `store8` is lent both. Inauguration
//! `0.9.322` writes a call to two functions that do not exist when it compiles
//! them for the Mac, and an instruction when it compiles them for the guest. The
//! build script sets `inauguration_bytes` when a linked library calls them, so
//! the same source serves both targets until the compiler writes the
//! instructions on the Mac too.

#![no_std]

#[cfg(inauguration_bytes)]
#[unsafe(no_mangle)]
extern "C" fn load8(at: *const u8) -> i64 {
    // SAFETY: the caller lends a readable byte.
    unsafe { i64::from(*at) }
}

#[cfg(inauguration_bytes)]
#[unsafe(no_mangle)]
extern "C" fn store8(at: *mut u8, value: i64) {
    // SAFETY: the caller lends a writable byte.
    unsafe { *at = value as u8 };
}

/// Names every function of the library that holds the file written with whole
/// numbers alone that imports all the others,
/// and says how many it named. A test that links that library calls this before
/// anything else: with the compiler installed on this Mac a call is a branch to
/// a fixed distance, and when the linker removes one function of the library
/// every call that lies after it ends in other code.
pub fn keep_whole_numbers() -> usize {
    let paint = paint().map_or(0, |held| held.kept());
    let fit = fit().map_or(0, |held| held.kept());
    let layout = layout().map_or(0, |held| held.kept());
    let style = style().map_or(0, |held| held.kept());
    let soft = soft().map_or(0, |held| held.kept());
    // The binding of the reader of decimals names its functions again.
    let _ = decimal();
    paint + fit + layout + style + soft
}

// The build script writes the list of the bindings: for each file of `src/`
// besides this one, a module that names its file and a re-export of everything
// it gives.
include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
