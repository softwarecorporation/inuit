//! Compares the class names that name a leading, a border and a radius, as the
//! Rust reads them and as Inauguration reads them.
//!
//! `inaug/style.in` holds `leading`, `border_width`, `border` and `rounding` of
//! `inuit_core::lower` written in Inauguration, on the reader of decimals of
//! `inaug/decimal.in`, which that file imports. When the library is built, it is
//! linked here and each function is called through C on the same classes as the
//! Rust, over the cases of `common/style_names.rs`: every string of up to three
//! characters over the letters, digits and signs that the names use, alone and
//! after `leading-`, `border-` and `rounded-`; every side and corner with every
//! size of the two scales; decimals in square brackets and plain; and longer
//! names drawn from a fixed seed. Whether a class is read, and every word the
//! readers write, must be the same. Without the library the test prints one
//! line and passes.

#[path = "common/style_names.rs"]
mod style_names;

use std::path::Path;

/// What the words lent to the readers hold before the call.
const MARK: usize = 0xa5a5_a5a5_a5a5_a5a5;

#[test]
fn class_names_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::style() else {
        println!("inauguration: the library of inaug/style.in is not linked into this test, so nothing was compared. Run sh scripts/inaugurate.sh to build it.");
        return;
    };
    // The library holds the functions of the reader of decimals too, which
    // `inaug/style.in` imports.
    let mut declared = 0;
    for file in ["style.in", "decimal.in"] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../inaug").join(file);
        declared += std::fs::read_to_string(&source).unwrap().lines().filter(|line| line.starts_with("fn ")).count();
    }
    assert_eq!(inaug.kept(), declared, "the binding must name every function the library of inaug/style.in holds");

    let mut work = [MARK; 64];
    let (mut cases, mut read) = (0, 0);
    style_names::for_each(1, |case| {
        let expected = style_names::answer(case);
        let reader = match case.function {
            style_names::LEADING => inaug.leading,
            style_names::BORDER_WIDTH => inaug.border_width,
            style_names::BORDER => inaug.border,
            _ => inaug.rounding,
        };
        let mut out = [MARK; 2];
        work.fill(MARK);
        // SAFETY: the readers are lent the class and 40 words that hold nothing else.
        let given = unsafe { reader(case.class.as_ptr(), case.class.len(), out.as_mut_ptr(), work.as_mut_ptr(), 40) };
        assert_eq!(given, isize::from(expected.code), "{case:?}");
        // A width is one word. The other readers write a second one too.
        let words = if case.function == style_names::BORDER_WIDTH { 1 } else { 2 };
        let written: Vec<usize> = [expected.first, expected.second].iter().take(words).map(|word| *word as usize).collect();
        if expected.code == 1 {
            assert_eq!(out[..words], written[..], "the words written: {case:?}");
            assert!(out[words..].iter().all(|word| *word == MARK), "the words lent and not written: {case:?}");
            read += 1;
        } else {
            assert_eq!(out, [MARK; 2], "the words lent, which nothing was written to: {case:?}");
        }
        assert!(work[40..].iter().all(|word| *word == MARK), "the words beyond the room lent: {case:?}");
        cases += 1;
    });
    println!(
        "{cases} calls of the readers of a leading, a border and a radius compared: whether a class is read and every word written are the same as the Rust gives, and {read} classes are read."
    );
}
