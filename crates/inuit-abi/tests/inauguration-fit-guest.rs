//! Compare the freestanding x86_64 object of `inaug/layout/fit.in` with the placing
//! of a picture and the rings of a border in the Rust.
//!
//! `inaug/layout/fit.in` holds `place`, `ring_count` and `even`, and imports every file
//! that is written with whole numbers alone. All of them are compiled into one
//! object. The harness calls each function on the same numbers as the Rust, over
//! the cases of `inauguration-fit.rs` in `inuit-scene`, which calls the library
//! on this Mac. Every word written must be the same. One case in ten of those
//! drawn from the seed is read. Without the compiler `in`, without `clang` or
//! without a way to run code of x86_64 the test prints one line and passes.

/// The cases of the Mac test `inauguration-fit.rs` in `inuit-scene`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-scene/tests/common/fit.rs"]
mod fit;

#[path = "common/guest.rs"]
mod guest;


/// How many cases drawn from the seed are written: one in ten.
const EVERY: usize = 10;

/// The cases of kind 20 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(20u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    fit::for_each(EVERY, |ask| {
        let (function, words): (u64, Vec<u64>) = match ask {
            fit::Ask::Dash(sample) => (3, sample.iter().map(|v| u64::from(v.to_bits())).collect()),
            fit::Ask::Even(sides) => (0, sides.iter().map(|bits| u64::from(*bits)).collect()),
            fit::Ask::Rings(sides) => (1, sides.iter().map(|bits| u64::from(*bits)).collect()),
            fit::Ask::Place(way, rect, width, height, clip, page, radius) => {
                let mut words = vec![u64::from(*way)];
                words.extend(rect.iter().chain(clip.iter()).map(|bits| u64::from(*bits)));
                words.extend([u64::from(*width), u64::from(*height), u64::from(*page), u64::from(*radius)]);
                (2, words)
            }
        };
        let expected = fit::answer(ask);
        bytes.extend(function.to_le_bytes());
        let mut input = vec![0u64; 13];
        input[..words.len()].copy_from_slice(&words);
        for word in input {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend((expected.len() as u64).to_le_bytes());
        for word in expected {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}


#[test]
fn guest_pictures_and_rings_match_rust() {
    guest::compare("fit", std::iter::once_with(cases));
}
