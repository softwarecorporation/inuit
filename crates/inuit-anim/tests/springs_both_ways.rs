//! A spring sampled through the code of Inauguration and through the Rust
//! gives the same value and the same velocity.
//!
//! When the build links `inaug/animation/spring.in`, the arithmetic of the springs is made
//! through it. The feature `rust-way` of `inuit-inaug` lets this test ask for
//! the Rust although the library is linked. Stores of springs that a program
//! can ask for are driven through their public life: a target is set, the
//! spring runs, another target replaces the first while it moves, and every
//! slot is sampled at times from the start to long after it rests. Each sample
//! is taken both ways and the two must be the same to the bit, a NaN being the
//! same as any NaN since the Rust does not say which one an operation makes.
//! Without the library the test prints one line and passes.

use inuit_anim::{Spring, Store};

/// A xorshift64 generator. Every run starts from the same seed.
struct Gen(u64);

impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number from zero up to `limit`, in 65,536 steps.
    fn below(&mut self, limit: f64) -> f64 {
        (self.next() >> 48) as f64 / 65536.0 * limit
    }
}

/// True when two numbers are the same, a NaN being the same as any NaN.
fn same(first: f64, second: f64) -> bool {
    first.to_bits() == second.to_bits() || (first.is_nan() && second.is_nan())
}

#[test]
fn springs_sampled_both_ways_are_the_same() {
    if inuit_inaug::spring().is_none() {
        println!(
            "inauguration: the library of inaug/animation/spring.in is not linked into this test, so no spring was sampled both ways. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    }
    let mut random = Gen(0x517c_c1b7_2722_0a95);
    let (mut compared, mut refused) = (0, 0);
    for case in 0..600 {
        // A spring that a program can ask for: by its stiffness and damping, or by how long it takes and how it bounces.
        let spring = match case % 3 {
            0 => Spring::physical(1.0 + random.below(500.0), random.below(60.0)),
            1 => Spring::duration(0.05 + random.below(3.0), random.below(1.0)),
            _ => Spring::physical(0.5 + random.below(20.0), 40.0 + random.below(100.0)),
        };
        let Ok(spring) = spring else {
            refused += 1;
            continue;
        };
        let mut slots = [inuit_anim::Slot::default(); 2];
        let mut store = Store::new(&mut slots);
        // Retarget independent stores so a wrong handoff cannot affect both answers.
        let mut native_slots = [inuit_anim::Slot::default(); 2];
        let mut native = Store::new(&mut native_slots);
        inuit_inaug::choose(inuit_inaug::Way::Rust);
        let first = random.below(200.0) - 100.0;
        if store.set_target(0, first, spring, 0.0).is_err() {
            refused += 1;
            continue;
        }
        let second = random.below(200.0) - 100.0;
        // Alternate a shared elapsed time with a staggered start. Only the
        // basis may be reused: the two slots move in opposite directions.
        let since = if case % 2 == 0 { 0.0 } else { 0.25 };
        if store.set_target(0, second, spring, 0.5).is_err()
            || store.set_target(1, second, spring, since).is_err()
            || store.set_target(1, first, spring, 0.5).is_err() {
            refused += 1;
            continue;
        }
        inuit_inaug::choose(inuit_inaug::Way::Inauguration);
        native.set_target(0, first, spring, 0.0).unwrap();
        native.set_target(0, second, spring, 0.5).unwrap();
        native.set_target(1, second, spring, since).unwrap();
        native.set_target(1, first, spring, 0.5).unwrap();
        for step in 0..24 {
            let time = 0.5 + f64::from(step) * 0.05;
            inuit_inaug::choose(inuit_inaug::Way::Rust);
            let rust = store.sample(0, time).expect("the Rust samples the slot");
            let other = store.sample(1, time).expect("the Rust samples the slot");
            inuit_inaug::choose(inuit_inaug::Way::Inauguration);
            let given = native.sample(0, time).expect("Inauguration samples the slot");
            let other_given = native.sample(1, time).expect("Inauguration samples the slot");
            let mut sample = native.samples_at(time);
            for (index, expected) in [(0, rust), (1, other), (0, rust), (1, other)] {
                let point = sample(index).unwrap();
                assert_eq!(point.value.to_bits(), expected.value.to_bits());
                assert_eq!(point.velocity.to_bits(), expected.velocity.to_bits());
            }
            assert!(
                same(rust.value, given.value) && same(rust.velocity, given.velocity) && same(other.value, other_given.value) && same(other.velocity, other_given.velocity),
                "case {case} at {time}: through the Rust ({:?}, {:?}), through Inauguration ({:?}, {:?})",
                rust.value,
                rust.velocity,
                given.value,
                given.velocity
            );
            compared += 2;
        }
    }
    inuit_inaug::choose(inuit_inaug::Way::Built);
    println!("{compared} samples of springs compared both ways: every value and velocity is the same to the bit; {refused} springs or targets were refused.");
}
