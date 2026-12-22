//! Compares the arithmetic of rectangles and of rounding as the Rust does it
//! and as Inauguration does it.
//!
//! `inaug/math.in` holds `clamp`, `floor`, `ceil`, `round`, `sqrt` and the
//! arithmetic of a rectangle of `inuit_core::math` written in Inauguration with
//! numbers of 32 bits. That file needs a compiler that has the type `f32` and
//! passes a number of it to and from C in a register of floats; the release
//! `0.9.322` of Inauguration builds nothing of `inaug/`. When such a compiler has built its library for
//! this machine, the library is linked here and each function is called through
//! C with the same numbers as the Rust function, over the cases of
//! `common/rects.rs`: the numbers at their edges two and three at a time, and
//! millions of patterns of bits, with the NaNs that operations make, since the
//! Rust and the port run here on the same kind of machine. Every bit of every result must be the same.
//! Without the library the test prints one line and passes.

#[path = "common/rects.rs"]
mod rects;

use rects::Ask;
use std::path::Path;

/// What the four words a rectangle is written to hold before the call.
const UNWRITTEN: usize = 0xa5a5_a5a5;

/// True when the bits are of a number that is not a number and is not quiet.
fn signaling(bits: u32) -> bool {
    bits & 0x7fc0_0000 == 0x7f80_0000
}

/// True when the bits are of a number that is not a number.
fn not_a_number(bits: u32) -> bool {
    bits & 0x7f80_0000 == 0x7f80_0000
}

#[test]
fn rectangles_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::math() else {
        println!("inauguration: the library of inaug/math.in is not linked into this test, so nothing was compared. It needs a compiler of the generation that has the type f32 and passes a number of it through C; the release 0.9.322 builds nothing of inaug/.");
        return;
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../inaug/math.in");
    let declared = std::fs::read_to_string(&source).unwrap().lines().filter(|line| line.starts_with("fn ")).count();
    assert_eq!(inaug.kept(), declared, "the binding must name every function in inaug/math.in");

    // A compiler that has the type `f32` and does not pass a number of it
    // through C, as the revision `0ed6b598`, builds this library too, and then
    // every call below is wrong. Two calls whose answers are known say so.
    let (between, root) = unsafe { ((inaug.clamp)(1.0, 0.0, 2.0), (inaug.sqrt)(4.0)) };
    assert!(
        between.to_bits() == 1.0f32.to_bits() && root.to_bits() == 2.0f32.to_bits(),
        "the library of inaug/math.in gives clamp(1, 0, 2) = {between} and sqrt(4) = {root}. It was built by a compiler that does not pass a number of 32 bits through C. Inauguration cdfa540f is the first that does: build it again with that one."
    );

    let mut out = [UNWRITTEN; 4];
    let mut quieted = 0;
    let cases = rects::for_each(1, true, |case| {
        // A number that is not a number and is not quiet comes back quiet from
        // a function of Inauguration called through C. Inauguration `cdfa540f`
        // changes a float on both sides of the call, from 32 bits to 64 and
        // back, and each change sets the bit that makes it quiet. The Rust
        // hands such a number back as it is, and makes it the result of an
        // operation on it and another number that is not a number, where the
        // port gives that other one. So a call is left out when such a number
        // comes out of it, or goes into it and a number that is not a number
        // comes out. The test of the guest compares those calls through the
        // functions that take the bits as integers.
        let comes_out = case.expected.iter().copied().any(signaling);
        let goes_in = case.ask.inputs().iter().copied().any(signaling) && case.expected.iter().copied().any(not_a_number);
        if comes_out || goes_in {
            quieted += 1;
            return;
        }
        let context = format!("{:?}", case.ask);
        let f = f32::from_bits;
        // SAFETY: every function writes only to the four words lent to it.
        let (given, written): (Vec<u32>, [usize; 4]) = unsafe {
            let plain = |value: f32| vec![value.to_bits()];
            match case.ask {
                Ask::Clamp([value, low, high]) => (plain((inaug.clamp)(f(value), f(low), f(high))), out),
                Ask::Floor(value) => (plain((inaug.floor)(f(value))), out),
                Ask::Ceil(value) => (plain((inaug.ceil)(f(value))), out),
                Ask::Round(value) => (plain((inaug.round)(f(value))), out),
                Ask::Sqrt(value) => (plain((inaug.sqrt)(f(value))), out),
                Ask::Right([x, w]) => (plain((inaug.right)(f(x), f(w))), out),
                Ask::Bottom([y, h]) => (plain((inaug.bottom)(f(y), f(h))), out),
                Ask::Empty([w, h]) => (vec![(inaug.is_empty)(f(w), f(h)) as u32], out),
                Ask::Contains([x, y, w, h, px, py]) => (vec![(inaug.contains)(f(x), f(y), f(w), f(h), f(px), f(py)) as u32], out),
                Ask::Meet(values) => {
                    out.fill(UNWRITTEN);
                    let met = (inaug.intersect)(
                        f(values[0]),
                        f(values[1]),
                        f(values[2]),
                        f(values[3]),
                        f(values[4]),
                        f(values[5]),
                        f(values[6]),
                        f(values[7]),
                        out.as_mut_ptr(),
                    );
                    let written = out;
                    let bits: Vec<u32> = written.iter().map(|word| *word as u32).collect();
                    (if met == 1 { vec![1, bits[0], bits[1], bits[2], bits[3]] } else { vec![0] }, written)
                }
                Ask::Inflate(values) => {
                    out.fill(UNWRITTEN);
                    let returned = (inaug.inflated)(
                        f(values[0]),
                        f(values[1]),
                        f(values[2]),
                        f(values[3]),
                        f(values[4]),
                        f(values[5]),
                        out.as_mut_ptr(),
                    );
                    let written = out;
                    (vec![returned as u32, written[0] as u32, written[1] as u32, written[2] as u32, written[3] as u32], written)
                }
            }
        };
        if let Ask::Inflate(_) = case.ask {
            assert_eq!(given[0], 0, "the code: {context}");
            assert_eq!(&given[1..], &case.expected[..], "{context}");
        } else {
            assert_eq!(given, case.expected, "{context}");
        }
        if let Ask::Meet(values) = case.ask {
            if case.expected[0] == 0 {
                // Nothing is written when the rectangles do not meet.
                assert_eq!(written, [UNWRITTEN; 4], "the words lent: {values:?}");
            } else {
                let bits: Vec<u32> = written.iter().map(|word| *word as u32).collect();
                assert_eq!(&bits[..], &case.expected[1..], "the words lent: {values:?}");
            }
        }
    });
    println!(
        "{} calls of the arithmetic of rectangles and of rounding compared through C with numbers of 32 bits: every bit of every result is the same as the Rust gives. {quieted} calls where a NaN that is not quiet goes in or comes out were left out.",
        cases - quieted
    );
}
