//! Compare the freestanding x86_64 object of `inaug/animation/spring.in` with the
//! arithmetic of the springs in the Rust, over the cases that the Mac test reads
//! too.
//!
//! `inaug/animation/spring.in` computes with numbers of 64 bits, which the compiler
//! computes for the guest in software. The harness calls each of its seven
//! functions with the same numbers as the Rust and demands that every result is
//! the same to the bit, a NaN being the same as any NaN. One case in forty of
//! those drawn from the seed is read, and every other case. Without the compiler
//! `in`, without `clang` or without an x86_64 runtime the test prints one line
//! and passes.

/// The cases of the Mac test `inauguration-spring.rs` in `inuit-anim`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-anim/tests/common/springs.rs"]
mod springs;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in forty.
const EVERY: usize = 40;

/// The cases of kind 25 for the harness: the function, seven numbers and what
/// the Rust gives.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(25u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    springs::for_each(EVERY, |ask| {
        let (function, mut words): (u64, Vec<u64>) = match ask {
            springs::Ask::Sqrt(bits) => (0, vec![bits]),
            springs::Ask::Decay(bits) => (1, vec![bits]),
            springs::Ask::SinCos(bits) => (2, vec![bits]),
            springs::Ask::Basis(four) => (3, four.to_vec()),
            springs::Ask::Value(seven) => (4, seven.to_vec()),
        };
        let expected = springs::answer(ask).0;
        bytes.extend(function.to_le_bytes());
        words.resize(7, 0);
        for word in words {
            bytes.extend(word.to_le_bytes());
        }
        for word in expected {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    });
    count += constructor_trace(&mut bytes);
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

// Build the same spring independently on both paths. The guest receives only
// constructor inputs, acceptance, settling time and the public sample trace.
fn constructor_trace(bytes: &mut Vec<u8>) -> u32 {
    use inuit_anim::{Slot, Spring, Store};
    use inuit_inaug::{Way, choose};

    let linked = inuit_inaug::spring().is_some();
    if option_env!("INUIT_INAUGURATION") == Some("required") {
        assert!(linked);
    }
    let mut count = 0;
    let mut trace = |kind: u64, x: f64, y: f64| {
        let make = if kind == 5 {
            Spring::physical
        } else {
            Spring::duration
        };
        choose(Way::Rust);
        let rust = make(x, y);
        choose(Way::Built);
        let built = make(x, y);
        assert_eq!(built, rust, "constructor {kind}({x}, {y})");
        let seconds = rust.map_or(0., Spring::settling_time);
        let times = [
            0.,
            seconds / 128.,
            seconds / 4.,
            seconds.next_down(),
            seconds,
        ];
        for &time in &times[..if seconds == 0. { 1 } else { times.len() }] {
            let sample = |spring| {
                let mut slots = [Slot::default()];
                let mut store = Store::new(&mut slots);
                store.set_target(0, 1., spring, 0.).unwrap();
                let point = store.sample(0, time).unwrap();
                [point.value.to_bits(), point.velocity.to_bits()]
            };
            choose(Way::Rust);
            let expected = rust.map_or([0; 2], sample);
            choose(Way::Built);
            assert_eq!(
                built.map_or([0; 2], sample),
                expected,
                "{kind}({x}, {y}) at {time}"
            );
            for word in [
                kind,
                x.to_bits(),
                y.to_bits(),
                u64::from(rust.is_ok()),
                seconds.to_bits(),
                time.to_bits(),
                0,
                0,
                expected[0],
                expected[1],
            ] {
                bytes.extend(word.to_le_bytes());
            }
            count += 1;
        }
    };
    for x in springs::EDGES.map(f64::from_bits) {
        for y in springs::EDGES.map(f64::from_bits) {
            trace(5, x, y);
            trace(6, x, y);
        }
    }
    for k in [3., 4f64.next_down(), 4., 4f64.next_up(), 5.] {
        trace(5, k, 4.);
    }
    // With half damping one, the phase bound is sqrt(k - 1) * 16 <= 1e8.
    let limit = 6_250_000f64 * 6_250_000. + 1.;
    trace(5, limit, 2.);
    trace(5, limit + 1., 2.);
    trace(5, 1., f64::MAX);
    trace(5, f64::MIN_POSITIVE, 1.);
    trace(6, f64::MAX, 1.);
    trace(6, 1e-150, 0.5);
    trace(6, 1e150, 0.5);
    for bounce in [
        -f64::from_bits(1),
        -0.,
        0.25,
        1f64.next_down(),
        1.,
        1f64.next_up(),
    ] {
        trace(6, 0.3, bounce);
    }
    println!("{count} constructor trace points; native linked: {linked}");
    count
}

#[test]
fn guest_springs_match_rust() {
    guest::compare("spring", std::iter::once(cases()));
}
