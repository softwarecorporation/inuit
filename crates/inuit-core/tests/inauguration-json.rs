//! Compares the reading of a string of JSON as Rust does it and as Inauguration
//! does it.
//!
//! `inaug/json.in` holds the reading of a string of `inuit_core::json` written
//! in Inauguration. When the build of `inuit-inaug` has compiled its library,
//! it is linked here and the function is called through C with the
//! same document, the same place in it and the same arena as the Rust gives it.
//! The cases are those of `common/json_string.rs`: strings with no escape, with
//! the escapes of JSON and with escapes that are not allowed, characters of one
//! to four bytes and bytes that are not UTF-8, halved and whole pairs of
//! surrogates, every character that `\u` can name, strings cut short, and
//! arenas from one byte too small for each block the string needs upwards.
//! Every byte of the string, where it lies, the byte the result names and every
//! byte of the arena afterwards must be the same. Without the library the test
//! prints one line and passes.

#[path = "common/json_string.rs"]
mod json_string;

use json_string::{FILL, Place};
use std::path::Path;
use std::slice;

/// The arena of a case, as words so that it is aligned as the arena of the
/// Rust. No case lends more bytes than this.
const WORDS: usize = 512;

fn bytes(words: &mut [u64]) -> &mut [u8] {
    // SAFETY: a word is bytes and every byte count is allowed here.
    unsafe { slice::from_raw_parts_mut(words.as_mut_ptr().cast(), words.len() * 8) }
}

#[test]
fn strings_of_json_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::json() else {
        println!("inauguration: the library of inaug/json.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    let Some(scratch) = inuit_inaug::arena() else {
        panic!("inaug/json.in imports inaug/scratch.in, so its library gives the arena.");
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../inaug/json.in");
    let declared = std::fs::read_to_string(&source).unwrap().lines().filter(|line| line.starts_with("fn ")).count();
    assert_eq!(inaug.kept(), declared, "the binding must name every function in inaug/json.in");

    let pattern = u64::from(FILL) * 0x0101_0101_0101_0101;
    let mut block = vec![pattern; WORDS];
    let mut arena = [0usize; 3];
    let mut out = [usize::MAX; 2];
    let mut after = usize::MAX;
    let mut needed = 0;

    let cases = json_string::for_each(|case| {
        let context = case.describe();
        let room = case.room;
        assert!(room <= WORDS * 8, "no case lends more than {} bytes: {context}", WORDS * 8);
        // SAFETY: the block, the three words of the arena, `out`, `after` and
        // `needed` are separate from one another and live for every call.
        unsafe {
            bytes(&mut block)[..room].fill(FILL);
            assert_eq!((scratch.start)(arena.as_mut_ptr(), block.as_mut_ptr().cast(), room), 0);
            for _ in 0..case.before.count {
                let taken = (scratch.alloc)(arena.as_mut_ptr(), case.before.len, case.before.align, &mut needed);
                assert!(!taken.is_null(), "an arena of {room} bytes lacks a block the Rust took: {context}");
            }

            out = [usize::MAX; 2];
            after = usize::MAX;
            needed = 0;
            let returned = (inaug.string)(case.source.as_ptr(), case.source.len(), case.at, arena.as_mut_ptr(), &mut after, out.as_mut_ptr());
            assert_eq!(returned, case.kind, "{context}");
            assert_eq!(after, case.after, "{context}");
            match case.kind {
                0 => {
                    let place = match case.place {
                        Some(Place::Source(offset)) => case.source.as_ptr() as usize + offset,
                        Some(Place::Arena(offset)) => block.as_ptr() as usize + offset,
                        None => unreachable!("a string lies somewhere"),
                    };
                    assert_eq!(out[0], place, "where the string lies: {context}");
                    assert_eq!(out[1], case.text.len(), "{context}");
                    assert_eq!(slice::from_raw_parts(out[0] as *const u8, out[1]), case.text, "{context}");
                }
                // An error of the document writes nothing into `out`.
                1 | 2 => assert_eq!(out, [usize::MAX; 2], "{context}"),
                3 => assert_eq!(out, [0, case.needed], "{context}"),
                _ => unreachable!(),
            }
            assert_eq!(&bytes(&mut block)[..room], case.arena, "the arena after the call: {context}");
            assert_eq!((scratch.used)(arena.as_ptr()), case.used, "the bytes handed out: {context}");
        }
    });

    println!("{cases} cases of the strings of JSON compared: every byte of the string, where it lies, the byte the result names and every byte of the arena.");
}
