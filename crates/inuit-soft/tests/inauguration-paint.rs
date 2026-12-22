//! Compares the distance of a point from the edge of a rounded rectangle and the
//! coverage of a pixel as the Rust does them and as Inauguration does them.
//!
//! `inaug/layout/paint.in` holds `distance` and `coverage` of this crate written in
//! Inauguration, on the arithmetic of numbers of 32 bits in software, with the
//! square root. When its library is built, it is linked here and each function
//! is called through C on the same numbers as the Rust, over the cases of
//! `common/paint.rs`: the numbers at their edges, a grid of points with
//! rectangles and radii on a small set, and patterns of bits from a fixed seed.
//! Only NaN distances may differ in encoding. Without the library the test
//! prints one line and passes.

#[path = "../../inuit-core/tests/common/arithmetic.rs"]
mod arithmetic;
#[path = "common/paint.rs"]
mod paint;

#[test]
fn distances_and_coverage_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::paint() else {
        println!("inauguration: the library of inaug/layout/paint.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };

    let mut out = [0usize];
    let (mut distances, mut coverages) = (0, 0);
    paint::for_each(1, |ask| {
        let expected = paint::answer(ask) as usize;
        // SAFETY: the functions are lent only the words they read and `out`.
        let given = unsafe {
            match ask {
                paint::Ask::Distance(px, py, rect, radii) => {
                    let rect = rect.map(|bits| bits as usize);
                    let radii = radii.map(|bits| bits as usize);
                    out.fill(usize::MAX);
                    let code = (inaug.distance)(*px as usize, *py as usize, rect.as_ptr(), radii.as_ptr(), out.as_mut_ptr());
                    assert_eq!(code, 1, "{ask:?}");
                    out[0]
                }
                paint::Ask::Coverage(d) => {
                    out.fill(usize::MAX);
                    let code = (inaug.coverage)(*d as usize, out.as_mut_ptr());
                    assert_eq!(code, 1, "{ask:?}");
                    out[0]
                }
            }
        };
        if matches!(ask, paint::Ask::Distance(..)) {
            assert!(arithmetic::same_f32(given as u64, expected as u64),
                "{ask:?}: {given:08x} != {expected:08x}");
            distances += 1;
        } else {
            assert_eq!(given, expected, "{ask:?}");
            coverages += 1;
        }
    });
    println!("{distances} distances and {coverages} coverages compared.");
}
