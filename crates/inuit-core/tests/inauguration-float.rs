//! Compares the arithmetic of a number of JSON as the Rust does it on this
//! machine and as Inauguration does it in software.
//!
//! `inaug/float.in` holds four functions that work on the bits of a number of 64
//! bits with whole numbers only: making a float of a whole number, multiplying
//! by ten, dividing by ten and saying whether a number is finite. When the
//! build of `inuit-inaug` has compiled its library, it is linked here and each
//! is called through C on the same bits as the Rust's own
//! arithmetic, over the cases of `common/floats.rs`: every exponent with
//! significands at their edges, the neighbours of every power of ten, every
//! whole number up to 65,536 and the values halfway between two floats, chains
//! of four hundred steps, and millions of patterns of bits. The bits of every
//! result must be the same. Without the library the test prints one line and
//! passes.

#[path = "common/floats.rs"]
mod floats;

use floats::Ask;
use std::path::Path;

#[test]
fn numbers_of_json_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::float() else {
        println!("inauguration: the library of inaug/float.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../inaug/float.in");
    let declared = std::fs::read_to_string(&source).unwrap().lines().filter(|line| line.starts_with("fn ")).count();
    assert_eq!(inaug.kept(), declared, "the binding must name every function in inaug/float.in");

    let cases = floats::for_each(1, |case| {
        let (ask, bits) = match case.ask {
            Ask::FromWord(bits) => ("a whole number made a float", bits),
            Ask::TimesTen(bits) => ("ten times a number", bits),
            Ask::OverTen(bits) => ("a tenth of a number", bits),
            Ask::Lives(bits) => ("whether a number is finite", bits),
        };
        // SAFETY: every function only takes and returns a number.
        let given = unsafe {
            match case.ask {
                Ask::FromWord(word) => (inaug.from_word)(word),
                Ask::TimesTen(bits) => (inaug.times_ten)(bits),
                Ask::OverTen(bits) => (inaug.over_ten)(bits),
                Ask::Lives(bits) => (inaug.lives)(bits),
            }
        };
        assert_eq!(given, case.expected, "{ask}: the bits {bits:#018x} in, {given:#018x} out and {:#018x} from the Rust", case.expected);
    });
    println!("{cases} calls of the arithmetic of a number of JSON compared: every bit of every result is the same as the Rust gives.");
}
