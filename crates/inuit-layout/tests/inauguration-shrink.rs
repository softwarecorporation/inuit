//! Compares the shrinking of the children of a stack as the Rust does it and
//! as Inauguration does it.
//!
//! `inaug/shrink.in` holds `shrink_children` of this crate, written with
//! numbers of 64 bits for the division and numbers of 32 bits for the sizes.
//! When its library is built, it is linked here and called through C on the
//! same children and the same shortage as the Rust, over the cases of
//! `common/shrink.rs`: every list of at most three children from a small set
//! of sizes, minima and factors, and lists of up to twelve children drawn from
//! a fixed seed, with the numbers at their edges. Every size and factor
//! afterwards and the shortage that is left must be the same to the bit, a NaN
//! being the same as any NaN since the Rust does not say which one an operation
//! makes. Without the library the test prints one line and passes.

#[path = "common/shrink.rs"]
mod shrink;

use shrink::Child;

/// How many children a case may have: the words of twelve fit in a block of the stack.
const MOST: usize = 12;

#[test]
fn shrinking_children_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::shrink() else {
        println!(
            "inauguration: the library of inaug/shrink.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    };
    let mut lent = [core::mem::MaybeUninit::<usize>::uninit(); 3 * MOST];
    let cases = shrink::for_each(1, |case| {
        assert!(case.children.len() <= MOST, "a case of the seed has at most twelve children");
        for (at, child) in case.children.iter().enumerate() {
            lent[3 * at].write(child.main.to_bits() as usize);
            lent[3 * at + 1].write(child.least.to_bits() as usize);
            lent[3 * at + 2].write(child.factor.to_bits() as usize);
        }
        let left = inaug.shrink_of(&mut lent, case.children.len(), case.deficit).expect("the words of twelve children are lent");
        let given: Vec<Child> = (0..case.children.len())
            .map(|at| {
                let (main, least, factor) = inaug.child(&lent, at);
                Child { main: f32::from_bits(main), least: f32::from_bits(least), factor: f32::from_bits(factor) }
            })
            .collect();
        let (expected, expected_left) = shrink::answer(&case);
        assert!(shrink::same(left, expected_left), "the shortage left: got {left:?}, expected {expected_left:?}: {case:?}");
        assert!(shrink::same_children(&given, &expected), "the children afterwards: given {given:?}, expected {expected:?}: {case:?}");
    });
    println!("{cases} calls of the shrinking of children compared: every size and factor afterwards and the shortage that is left are the same as the Rust gives.");
}
