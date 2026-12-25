//! The code of Inuit that is written in Inauguration, bound so that Rust can
//! call it.
//!
//! Each file `inaug/<subsystem>/<name>.in` is one piece, which the build script of this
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
//! bits, except in the bindings of `inaug/scene/math.in` and `inaug/scene/edge.in`, where
//! they are numbers of 32 bits. Each function writes only into memory the
//! caller lends, as its file of Inauguration says.
//!
//! A call from one function of a library to another carries a relocation, which
//! the compiler of the generation that has the type `f32` writes, so the
//! linker may remove a function that nothing uses and leave every call that
//! remains in place. A binding gives only the functions that Rust calls.

#![no_std]

#[cfg(any(inauguration_binding, inauguration_edit, inauguration_json, inauguration_mask, inauguration_layout))]
#[path = "../utf8.rs"]
mod utf8;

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
    /// processor computes with numbers of 32 bits. The painter takes the edge
    /// of a rounded rectangle from `inaug/layout/paint.in`, as it does in a guest.
    Inauguration,
    /// As `Inauguration`, with the edge of a rounded rectangle and the coverage
    /// of a pixel from `inaug/scene/edge.in`, in numbers of 32 bits, where its
    /// library is linked.
    Numbers,
}

#[cfg(feature = "rust-way")]
impl Way {
    fn as_number(self) -> u8 {
        match self {
            Self::Built => 0,
            Self::Rust => 1,
            Self::Inauguration => 2,
            Self::Numbers => 3,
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

/// The way that was asked for: 0 as the program was built, 1 through the Rust,
/// 2 through Inauguration everywhere and 3 the same with the edge of a rounded
/// rectangle in numbers of 32 bits.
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

/// The distance of a point from the edge of a rounded rectangle and the
/// coverage of a pixel, from one of two libraries of Inauguration.
#[derive(Clone, Copy)]
pub enum Edges {
    /// `inaug/scene/edge.in`, written with numbers of 32 bits as the Rust is.
    Numbers(&'static crate::edge::Edge),
    /// `inaug/layout/paint.in`, written with whole numbers alone.
    Whole(&'static crate::paint::Paint),
}

impl Edges {
    /// How far a point is from the edge of a rounded rectangle: negative
    /// inside it and positive outside it.
    pub fn distance_of(&self, px: f32, py: f32, rect: [f32; 4], radii: [f32; 4]) -> f32 {
        match self {
            Self::Numbers(edge) => edge.distance_of(px, py, rect, radii),
            Self::Whole(paint) => paint.distance_of(px, py, rect, radii),
        }
    }

    /// How much of a pixel a surface covers at a distance from the edge, from
    /// 0 to 255.
    pub fn coverage_of(&self, d: f32) -> u32 {
        match self {
            Self::Numbers(edge) => edge.coverage_of(d),
            Self::Whole(paint) => paint.coverage_of(d),
        }
    }
}

/// The library through which the painter draws the edge of a rounded rectangle
/// and covers a pixel on this target, or `None` when the Rust does both.
///
/// Where numbers are computed in software, as in the guest, the painter draws
/// through `inaug/layout/paint.in` when the build has linked its library. Where the
/// processor computes with numbers of 32 bits the painter draws through the
/// Rust: `inaug/scene/edge.in` gives the same bits there, but each of its calls
/// costs many times more than the Rust. A test can ask for either library with
/// [`choose`].
pub fn edges() -> Option<Edges> {
    let numbers = edge().map(Edges::Numbers);
    let whole = paint().map(Edges::Whole);
    match asked() {
        2 => whole,
        3 => numbers.or(whole),
        _ if SOFTWARE_NUMBERS => whole,
        _ => None,
    }
}

// The build script writes the list of the bindings: for each file of `src/`
// besides this one, a module that names its file and a re-export of everything
// it gives.
include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
