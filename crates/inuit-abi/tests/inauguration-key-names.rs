//! Compares the names of the keys as Rust gives them and as Inauguration does.
//!
//! `inaug/keys.in` holds the two tables of names of `inuit-abi/src/keys.rs`
//! written in Inauguration. When the build of `inuit-inaug` has compiled its
//! library, it is linked here and both functions are called through C
//! with the same codes as the Rust functions: every code of two bytes, every
//! room from none to more than the longest name, codes around powers of two
//! and 50,000 from a fixed seed. The length, every byte of the name and every
//! byte the caller lent must be the same. Without the library the test prints
//! one line and passes.

#[path = "common/key_names.rs"]
mod key_names;

use std::path::Path;

#[test]
fn names_of_keys_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::keys() else {
        println!("inauguration: the library of inaug/keys.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../inaug/keys.in");
    let declared = std::fs::read_to_string(&source).unwrap().lines().filter(|line| line.starts_with("fn ")).count();
    assert_eq!(inaug.kept(), declared, "the binding must name every function in inaug/keys.in");

    let mut out = [0u8; key_names::LENT];
    let cases = key_names::for_each(|case| {
        out.fill(key_names::FILL);
        // SAFETY: `out` is writable for the `room` bytes lent, which is never
        // more than it holds.
        let len = unsafe {
            if case.modifier {
                (inaug.modifier)(case.code as usize, out.as_mut_ptr(), case.room)
            } else {
                (inaug.place)(case.code as usize, out.as_mut_ptr(), case.room)
            }
        };
        let context = format!("code {} with room {}", case.code, case.room);
        assert_eq!(len, case.len(), "the length of the name: {context}");
        assert_eq!(out, case.written(), "the bytes the caller lent: {context}");
    });
    println!("{cases} cases of the names of the keys compared: the length, every byte of the name and every byte the caller lent.");
}
