//! Compares the arithmetic that reads a number of JSON as the Rust does it and
//! as Inauguration does it with numbers of 64 bits.
//!
//! `inaug/data/number.in` holds one function that makes a number of a mantissa, a
//! scale and a sign, as the reader of JSON does at the end of reading a number.
//! When the build of `inuit-inaug` has compiled its library, it is linked here
//! and called through C on the same mantissa, scale and sign as the Rust, over
//! the cases of `common/numbers.rs`: the mantissas and the scales at their
//! edges, every scale from which a number can grow to the limit of its
//! exponent, and 400,000 patterns of bits from a fixed seed. Whether the number
//! can be kept and every bit of it must be the same. Without the library the
//! test prints one line and passes.

#[path = "common/numbers.rs"]
mod numbers;

#[test]
fn numbers_of_json_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::number() else {
        println!(
            "inauguration: the library of inaug/data/number.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    };
    for (mantissa, scale, negative, expected) in numbers::UNDERFLOW {
        let mut out = u64::MAX;
        // SAFETY: out is one writable word.
        let kept = unsafe { (inaug.make)(mantissa, scale, usize::from(negative), &mut out) };
        assert_eq!((kept, out), (1, expected));
    }
    let cases = numbers::for_each(1, |case| {
        let (kept, bits) = numbers::answer(case);
        assert_eq!(inaug.make_of(case.mantissa, case.scale, case.negative).map(f64::to_bits), kept.then_some(bits), "{case:?}");
    });
    println!("{cases} numbers of JSON compared: whether each can be kept and every bit of it are the same as the Rust gives.");
    let words = numbers::for_each_word(1, |word| {
        assert_eq!(inaug.of_word_of(word), word as f64, "the whole number {word:#x}");
    });
    println!("{words} whole numbers made numbers of 64 bits compared: every bit of every number is the same as the Rust gives.");
}
