//! Compares the distance of a point from the edge of a rounded rectangle and
//! the coverage of a pixel as the Rust does them and as Inauguration does them
//! in numbers of 32 bits.
//!
//! `inaug/edge.in` holds `distance` and `coverage` of this crate written with
//! the type `f32`, as the Rust writes them. When the build has linked its
//! library, each function is called through C with numbers of 32 bits in
//! registers of floats, on the same numbers as the Rust, over the cases of
//! `common/paint.rs`: the numbers at their edges, a grid of points with
//! rectangles and radii on a small set, and patterns of bits from a fixed
//! seed. Every result must be the same to the bit, with the NaNs that
//! operations make too, since the Rust and the port run here on the same
//! processor. Without the library the test prints one line and passes.

#[path = "common/paint.rs"]
mod paint;

#[test]
fn distances_and_coverage_in_numbers_of_32_bits_match_rust() {
    let Some(inaug) = inuit_inaug::edge() else {
        println!(
            "inauguration: the library of inaug/edge.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    };
    let (mut distances, mut coverages) = (0, 0);
    paint::for_each(1, |ask| {
        let expected = paint::answer(ask) as u32;
        let given = match ask {
            paint::Ask::Distance(px, py, rect, radii) => {
                distances += 1;
                inaug
                    .distance_of(
                        f32::from_bits(*px),
                        f32::from_bits(*py),
                        rect.map(f32::from_bits),
                        radii.map(f32::from_bits),
                    )
                    .to_bits()
            }
            paint::Ask::Coverage(d) => {
                coverages += 1;
                inaug.coverage_of(f32::from_bits(*d))
            }
        };
        assert_eq!(given, expected, "{ask:?}");
    });
    println!(
        "{distances} distances and {coverages} coverages compared in numbers of 32 bits: every result is the same to the bit as the Rust gives."
    );
}
