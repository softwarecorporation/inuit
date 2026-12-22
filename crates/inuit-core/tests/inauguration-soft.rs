//! Compares the arithmetic of numbers of 32 bits as the Rust does it and as
//! Inauguration does it in software.
//!
//! `inaug/layout/soft.in` gives the sum, the difference, the product, the quotient,
//! the larger and the smaller of two numbers of 32 bits from their bits, and
//! the square root of one, with whole numbers alone. When its library is built, it is linked here and each function is
//! called through C on the same pairs as the Rust operators, over the cases of
//! `common/soft32.rs`: the numbers at their edges two at a time, the smallest
//! and the largest numbers with a leading one, and five million pairs from a
//! fixed seed with neighbours a few steps apart and powers of two close
//! together. Compare NaNs by class and all other results by bits. For mixed
//! zeros the software implementation specifies +0 for max and -0 for min.
//! Without the library the test prints one line and passes.

#[path = "common/arithmetic.rs"]
mod arithmetic;
#[path = "common/soft32.rs"]
mod soft32;

#[test]
fn only_nan_encodings_are_interchangeable() {
    use arithmetic::same_f32;
    assert!(same_f32(0xffc00000, 0x7f800001));
    assert!(!same_f32(0xff800000, 0xffc00000));
    assert!(!same_f32(0xbf800000, 0xffc00000));
    assert!(!same_f32(0x1_7fc00000, 0x7fc00000));
    assert!(!same_f32(0, 0x80000000));
}

#[test]
fn software_arithmetic_of_32_bits_in_inauguration_matches_rust() {
    let Some(inaug) = inuit_inaug::soft() else {
        println!("inauguration: the library of inaug/layout/soft.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };

    let readers: [Box<dyn Fn(usize, usize) -> usize>; 8] = [
        Box::new(|left, right| unsafe { (inaug.add)(left, right) }),
        Box::new(|left, right| unsafe { (inaug.take)(left, right) }),
        Box::new(|left, right| unsafe { (inaug.times)(left, right) }),
        Box::new(|left, right| unsafe { (inaug.over)(left, right) }),
        Box::new(|left, right| unsafe { (inaug.larger)(left, right) }),
        Box::new(|left, right| unsafe { (inaug.smaller)(left, right) }),
        Box::new(|left, _| unsafe { (inaug.root)(left) }),
        Box::new(|_, right| unsafe { (inaug.root)(right) }),
    ];
    let names = ["+", "-", "*", "/", "max", "min", "sqrt of the first", "sqrt of the second"];
    let (mut pairs, mut calls) = (0, 0);
    soft32::for_each(1, |pair| {
        for (asked, expected) in soft32::answers(pair, true).into_iter().enumerate() {
            let Some(expected) = expected else { continue };
            // SAFETY: the functions read and write nothing but their arguments.
            let given = readers[asked](pair.left as usize, pair.right as usize) as u64;
            let expected = match (asked, pair.left | pair.right) {
                (4, 0x80000000) if pair.left != pair.right => 0,
                (5, 0x80000000) if pair.left != pair.right => 0x80000000,
                _ => expected,
            };
            assert!(arithmetic::same_f32(given, expected.into()),
                "{} on {:08x} and {:08x}: {given:08x} != {expected:08x}", names[asked], pair.left, pair.right);
            calls += 1;
        }
        pairs += 1;
    });
    println!("{pairs} pairs and {calls} software arithmetic results checked.");
}
