//! Compares the shrinking of the children of a stack as the Rust does it and
//! as Inauguration does it.
//!
//! `inaug/layout/shrink.in` holds `shrink_children` of this crate, written with
//! numbers of 64 bits for the division and numbers of 32 bits for the sizes.
//! When its library is built, it is linked here and called through C on the
//! same children and the same shortage as the Rust, over the cases of
//! `common/shrink.rs`: children with different limits that freeze in turn,
//! lists of up to three identical children, and up to twelve children drawn from
//! a fixed seed, with the numbers at their edges. Every size and factor
//! afterwards and the shortage that is left must be the same to the bit, a NaN
//! being the same as any NaN since the Rust does not say which one an operation
//! makes. Without the library the test prints one line and passes.
//! Capped growth uses the same library and shared host/guest cases in `common/grow.rs`.

#[path = "common/shrink.rs"]
mod shrink;

#[path = "common/grow.rs"]
mod grow;

use shrink::Child;

/// How many children a case may have: the words of twelve fit in a block of the stack.
const MOST: usize = 12;

#[test]
fn shrinking_children_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::shrink() else {
        println!(
            "inauguration: the library of inaug/layout/shrink.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    };
    let mut lent = [[0usize; 3]; MOST];
    let cases = shrink::for_each(1, |case| {
        assert!(case.children.len() <= MOST, "a case of the seed has at most twelve children");
        for (at, child) in case.children.iter().enumerate() {
            lent[at] = [child.main, child.least, child.factor].map(|v| v.to_bits() as usize);
        }
        let children = &mut lent[..case.children.len()];
        let left = inaug.shrink_of(children, case.deficit).expect("valid child triples");
        let given: Vec<Child> = children.iter()
            .map(|words| {
                let [main, least, factor] = words.map(|word| f32::from_bits(word as u32));
                Child { main, least, factor }
            })
            .collect();
        let (expected, expected_left) = shrink::answer(&case);
        assert!(shrink::same(left, expected_left), "the shortage left: got {left:?}, expected {expected_left:?}: {case:?}");
        assert!(shrink::same_children(&given, &expected), "the children afterwards: given {given:?}, expected {expected:?}: {case:?}");
    });
    println!("{cases} calls of the shrinking of children compared: every size and factor afterwards and the shortage that is left are the same as the Rust gives.");
}

#[test]
fn growing_children_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::shrink() else {
        println!("inauguration: shrink.in is not linked, so capped growth was not compared.");
        return;
    };
    let cases = grow::for_each(|case| {
        let mut lent: Vec<[usize; 3]> = case.children.iter()
            .map(|child| child.map(|v| v.to_bits() as usize)).collect();
        let left = inaug.grow_of(&mut lent, case.left).expect("valid child triples");
        let (expected, expected_left) = grow::answer(&case);
        assert_eq!(left.to_bits(), expected_left.to_bits(), "unused room: {case:?}");
        for (at, (given, expected)) in lent.iter().zip(expected).enumerate() {
            assert_eq!(*given, expected.map(|v| v.to_bits() as usize), "child {at}: {case:?}");
        }
    });
    println!("{cases} capped growth calls compared: every triple and the unused room match Rust.");
}
