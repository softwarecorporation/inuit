//! Compares the arithmetic of the springs as the Rust does it and as Inauguration
//! does it with numbers of 64 bits.
//!
//! `inaug/animation/spring.in` holds the square root, the decay and the sine with the
//! cosine of `src/math.rs`, and the arithmetic of `Spring::basis` and of
//! `Slot::sample`, written again in Inauguration. When the build of
//! `inuit-inaug` has compiled its library, it is linked here and each function
//! is called through C on the same numbers as the Rust, over the cases of
//! `common/springs.rs`: the numbers at their edges, springs that a program can
//! ask for at times from nothing to long after they rest, and 300,000 patterns
//! of bits from a fixed seed. Every result must be the same to the bit, a NaN
//! being the same as any NaN since the Rust does not say which one an
//! operation makes. Without the library the test prints one line and passes.

#[path = "common/springs.rs"]
mod springs;

use springs::{Ask, Given};

#[test]
fn springs_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::spring() else {
        println!(
            "inauguration: the library of inaug/animation/spring.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    };
    let f = f64::from_bits;
    let cases = springs::for_each(1, |ask| {
        let (given, expected): ([f64; 2], Given) = match ask {
            Ask::Sqrt(bits) => ([inaug.sqrt_of(f(bits)), 0.0], springs::answer(ask)),
            Ask::Decay(bits) => ([inaug.decay_of(f(bits)), 0.0], springs::answer(ask)),
            Ask::SinCos(bits) => (inaug.sin_cos_of(f(bits)).into(), springs::answer(ask)),
            Ask::Basis([stiffness, half_damping, root_gap, t]) => {
                (inaug.basis_of(f(stiffness), f(half_damping), f(root_gap), f(t)).into(), springs::answer(ask))
            }
            Ask::Value([start_value, start_velocity, target, stiffness, half_damping, root_gap, t]) => (
                inaug.value_of((f(start_value), f(start_velocity)), f(target), (f(stiffness), f(half_damping), f(root_gap)), f(t)).into(),
                springs::answer(ask),
            ),
        };
        assert!(springs::same_given(given, expected), "{ask:?}: got {given:?}, the bits {:x?}, and the Rust gives {:x?}", given.map(f64::to_bits), expected.0);
    });
    println!("{cases} calls of the arithmetic of the springs compared: every result is the same to the bit as the Rust gives, a NaN being the same as any NaN.");
}
