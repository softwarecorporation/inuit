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

/// Says how many functions of the six files written with whole numbers alone
/// the binding of `inaug/paint.in` names, which is all of them when its library
/// is linked and none when it is not. The other four bindings keep the library
/// through that one, so a program that draws needs nothing more. A test calls
/// this to check it: with the compiler installed on this Mac a call is a branch
/// to a fixed distance, and when the linker removes one function of the library
/// every call that lies after it ends in other code.
pub fn keep_whole_numbers() -> usize {
    paint().map_or(0, |held| held.kept())
}

/// How a program draws. Only a build with the feature `rust-way` can be asked
/// for another way than the one it was built in: a guest has no state of its
/// own to keep the answer in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// As the program was built: through Inauguration where its library is
    /// linked, and through the Rust elsewhere.
    Built,
    /// Through the Rust, although the libraries are linked.
    Rust,
    /// Through Inauguration everywhere its library is linked, even where the
    /// processor computes with numbers of 32 bits.
    Inauguration,
}

#[cfg(feature = "rust-way")]
impl Way {
    fn as_number(self) -> u8 {
        match self {
            Self::Built => 0,
            Self::Rust => 1,
            Self::Inauguration => 2,
        }
    }
}

/// Asks how every program that uses this crate draws from now on.
pub fn choose(way: Way) {
    #[cfg(feature = "rust-way")]
    WAY.store(way.as_number(), core::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "rust-way"))]
    let _ = way;
}

/// The way that was asked for. It lies in a static that can be written, so it
/// exists only where a test can ask.
#[cfg(feature = "rust-way")]
static WAY: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

/// The way that was asked for: 0 as the program was built, 1 through the Rust
/// and 2 through Inauguration everywhere.
fn asked() -> u8 {
    #[cfg(feature = "rust-way")]
    return WAY.load(core::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "rust-way"))]
    0
}

/// The binding of a library, or `None` when a test has asked that the Rust be
/// called.
#[inline]
pub(crate) fn given<T>(binding: &'static T) -> Option<&'static T> {
    (asked() != 1).then_some(binding)
}

/// True where the processor has no instruction for a number of 32 bits, so that
/// every one is computed in software. The guest is such a target: it is
/// x86_64 without SSE.
#[cfg(all(target_arch = "x86_64", not(target_feature = "sse2")))]
const SOFTWARE_NUMBERS: bool = true;
#[cfg(not(all(target_arch = "x86_64", not(target_feature = "sse2"))))]
const SOFTWARE_NUMBERS: bool = false;

/// Whether the painter draws through `inaug/paint.in` where the build has
/// linked it. It does where numbers are computed in software, as in the guest,
/// where Inauguration costs no more than the Rust. Where the processor computes
/// with numbers of 32 bits the Rust is many times faster, and there the painter
/// draws through the Rust, until Inauguration computes with such numbers.
pub fn painter_through_inauguration() -> bool {
    SOFTWARE_NUMBERS || asked() == 2
}

/// Copies `text` into the first words of `room`, and gives where it lies and
/// how long it is, or `None` when the words of `text` do not fit in `room`.
///
/// A function of Inauguration reads a byte through the word of eight bytes that
/// holds it. So `text` must lie in a block that begins at a multiple of eight
/// bytes, and it must not end within a word that is not lent. `room` is such a
/// block: its words after `text` are 0, and nothing beyond them is read.
pub(crate) fn lend(text: &str, room: &mut [usize]) -> Option<(*const u8, usize)> {
    let words = text.len().div_ceil(core::mem::size_of::<usize>());
    room.get_mut(..words)?;
    // SAFETY: a word of `room` is plain bytes, and a byte can be written anywhere.
    let bytes = unsafe {
        core::slice::from_raw_parts_mut(
            room.as_mut_ptr().cast::<u8>(),
            words * core::mem::size_of::<usize>(),
        )
    };
    bytes.fill(0);
    bytes[..text.len()].copy_from_slice(text.as_bytes());
    Some((bytes.as_ptr(), text.len()))
}

// The build script writes the list of the bindings: for each file of `src/`
// besides this one, a module that names its file and a re-export of everything
// it gives.
include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
