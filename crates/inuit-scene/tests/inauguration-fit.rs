//! Compares the placing of a picture and the rings of a border as the Rust does
//! them and as Inauguration does them.
//!
//! `inaug/layout/fit.in` holds `place`, `ring_count` and `even` of `inuit_scene`
//! written in Inauguration with `f32` arithmetic.
//! When its library is built, it is linked here and each function is called
//! through C on the same numbers as the Rust, over the cases of
//! `common/fit.rs`: four widths from the numbers at the edges, boxes and
//! pictures on a small set of corners, sizes and lengths, and patterns of bits
//! from a fixed seed. Only computed NaNs may differ in encoding. Without the library
//! the test prints one line and passes.

#[path = "../../inuit-core/tests/common/arithmetic.rs"]
mod arithmetic;
#[path = "common/fit.rs"]
mod fit;

/// What the words lent to the functions hold before the call.
const MARK: usize = 0xa5a5_a5a5_a5a5_a5a5;

#[test]
fn pictures_and_rings_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::fit() else {
        println!("inauguration: the library of inaug/layout/fit.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };

    let mut out = [MARK; 16];
    // Three widths before the top edge is the same phase as its start.
    let mut strip = [0; 1];
    assert!(inaug.dash_of([-0.875, -0.5, 10., 12., 0.125, 0., 0., 0., 0., 0., 0., 0.], 1, &mut strip));
    assert_eq!(strip, [16]);
    let mut cases = 0;
    fit::for_each(1, |ask| {
        let expected = fit::answer(ask);
        // SAFETY: the functions are lent only the words that `out` holds.
        let given: Vec<u64> = unsafe {
            match ask {
                fit::Ask::Dash(spec) => {
                    let mut pixels = [0xa5; 18];
                    assert!(inaug.dash_of(*spec, 8, &mut pixels[1..17]));
                    assert_eq!((pixels[0], pixels[17]), (0xa5, 0xa5));
                    pixels[1..17].iter().copied().map(u64::from).collect()
                }
                fit::Ask::Even(sides) => vec![(inaug.even)(sides[0] as usize, sides[1] as usize, sides[2] as usize, sides[3] as usize) as u64],
                fit::Ask::Rings(sides) => vec![(inaug.ring_count)(sides[0] as usize, sides[1] as usize, sides[2] as usize, sides[3] as usize) as u64],
                fit::Ask::Place(way, rect_words, width, height, clip, page, radius) => {
                    let rect = rect_words.map(|bits| bits as usize);
                    let clip = clip.map(|bits| bits as usize);
                    out.fill(MARK);
                    let code = (inaug.place)(*way as usize, rect.as_ptr(), *width as usize, *height as usize, clip.as_ptr(), *page as usize, *radius as usize, out.as_mut_ptr());
                    assert_eq!(code, 1, "{ask:?}");
                    out.iter().map(|word| *word as u64).collect()
                }
            }
        };
        assert_eq!(given.len(), expected.len(), "{ask:?}");
        for (i, (&got, &want)) in given.iter().zip(&expected).enumerate() {
            let computed = matches!((ask, i),
                (fit::Ask::Place(1, ..), 10..=13) | (fit::Ask::Place(2, ..), 2..=5));
            if computed && arithmetic::same_f32(got, want) {
                continue;
            }
            assert_eq!(got, want, "{ask:?} word {i}");
        }
        cases += 1;
    });
    println!("{cases} picture placement and border cases compared.");
}
