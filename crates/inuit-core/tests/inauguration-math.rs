//! Compares the arithmetic of rectangles and of rounding as the Rust does it
//! and as Inauguration does it.
//!
//! `inaug/math.in` holds `clamp`, `floor`, `ceil`, `round`, `sqrt` and the
//! arithmetic of a rectangle of `inuit_core::math` written in Inauguration with
//! numbers of 32 bits. That file needs a compiler that has the type `f32`, and
//! the build passes it over without one. When a compiler with the type has built
//! its library for this machine, the library is linked here and each function is
//! called through C on the same bits as the Rust function, over the cases of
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

#[test]
fn rectangles_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::math() else {
        println!("inauguration: the library of inaug/math.in is not linked into this test, so nothing was compared. It needs a compiler that has the type f32, and sh scripts/inaugurate.sh builds it with one.");
        return;
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../inaug/math.in");
    let declared = std::fs::read_to_string(&source).unwrap().lines().filter(|line| line.starts_with("fn ")).count();
    assert_eq!(inaug.kept(), declared, "the binding must name every function in inaug/math.in");

    let mut out = [UNWRITTEN; 4];
    let cases = rects::for_each(1, true, |case| {
        let context = format!("{:?}", case.ask);
        // SAFETY: every function writes only to the four words lent to it.
        let (given, written): (Vec<u32>, [usize; 4]) = unsafe {
            let plain = |bits| vec![bits];
            match case.ask {
                Ask::Clamp([value, low, high]) => (plain((inaug.clamp)(value, low, high)), out),
                Ask::Floor(value) => (plain((inaug.floor)(value)), out),
                Ask::Ceil(value) => (plain((inaug.ceil)(value)), out),
                Ask::Round(value) => (plain((inaug.round)(value)), out),
                Ask::Sqrt(value) => (plain((inaug.sqrt)(value)), out),
                Ask::Right([x, w]) => (plain((inaug.right)(x, w)), out),
                Ask::Bottom([y, h]) => (plain((inaug.bottom)(y, h)), out),
                Ask::Empty([w, h]) => (vec![(inaug.is_empty)(w, h) as u32], out),
                Ask::Contains([x, y, w, h, px, py]) => (vec![(inaug.contains)(x, y, w, h, px, py) as u32], out),
                Ask::Meet(values) => {
                    out.fill(UNWRITTEN);
                    let met = (inaug.intersect)(values[0], values[1], values[2], values[3], values[4], values[5], values[6], values[7], out.as_mut_ptr());
                    let written = out;
                    let bits: Vec<u32> = written.iter().map(|word| *word as u32).collect();
                    (if met == 1 { vec![1, bits[0], bits[1], bits[2], bits[3]] } else { vec![0] }, written)
                }
                Ask::Inflate(values) => {
                    out.fill(UNWRITTEN);
                    let returned = (inaug.inflated)(values[0], values[1], values[2], values[3], values[4], values[5], out.as_mut_ptr());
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
    println!("{cases} calls of the arithmetic of rectangles and of rounding compared: every bit of every result is the same as the Rust gives.");
}
