use inuit_anim::{Error, Sample, Slot, Spring, Store};

#[test]
fn skipping_two_hundred_frames_preserves_position_and_velocity() {
    let mut slots = [Slot::default(); 2];
    let mut store = Store::new(&mut slots);
    let spring = Spring::physical(5.0, 2.0).unwrap();
    for i in 0..2 {
        store.set_target(i, 100.0, spring, 0.0).unwrap();
    }
    for i in 1..=200 {
        store.sample(0, i as f64 / 200.0).unwrap();
    }
    let after = store.sample(1, 1.0).unwrap();
    assert_eq!(after, store.sample(0, 1.0).unwrap());
    assert!(after.value > 90.0 && after.velocity > 0.0);
}

#[test]
fn reversal_preserves_momentum_even_after_predicting_a_later_frame() {
    let mut slots = [Slot::default()];
    let mut store = Store::new(&mut slots);
    let spring = Spring::duration(1.0, 0.25).unwrap();
    store.set_target(0, 100.0, spring, 0.0).unwrap();
    let before = store.sample(0, 0.05).unwrap();
    store.sample(0, 1.0).unwrap();
    store.set_target(0, -10.0, spring, 0.05).unwrap();
    assert_eq!(store.sample(0, 0.05).unwrap(), before);
    assert!(store.sample(0, 0.051).unwrap().value > before.value);
    assert!(store.sample(0, 0.2).unwrap().velocity < 0.0);
}

#[test]
fn all_three_damping_regimes_match_known_solutions_from_rest() {
    for stiffness in [3.0, 4.0, 5.0] {
        let mut slots = [Slot::default()];
        let mut store = Store::new(&mut slots);
        store.set_target(0, 1.0, Spring::physical(stiffness, 4.0).unwrap(), 0.0).unwrap();
        for i in 1..=700 {
            let t = i as f64 / 100.0;
            let e = (-2.0 * t).exp();
            let (x, v) = match stiffness {
                3.0 => (
                    1.5 * (-t).exp() - 0.5 * (-3.0 * t).exp(),
                    1.5 * ((-t).exp() - (-3.0 * t).exp()),
                ),
                4.0 => (e * (1.0 + 2.0 * t), 4.0 * t * e),
                _ => (e * (t.cos() + 2.0 * t.sin()), 5.0 * e * t.sin()),
            };
            let sample = store.sample(0, t).unwrap();
            assert!((sample.value - (1.0 - x)).abs() < 1e-12);
            assert!((sample.velocity - v).abs() < 1e-12);
        }
    }
}

#[test]
fn each_spring_stops_on_schedule_even_if_the_host_repeats_the_goal() {
    for (spring, seconds) in [
        (Spring::physical(3.0, 4.0).unwrap(), 16.0),
        (Spring::physical(4.0, 4.0).unwrap(), 8.0),
        (Spring::physical(5.0, 4.0).unwrap(), 8.0),
        (Spring::duration(0.3, 0.0).unwrap(), 0.3),
        (Spring::duration(0.3, 1.0).unwrap(), 0.3),
    ] {
        assert_eq!(spring.settling_time(), seconds);
        let mut slots = [Slot::default(); 2];
        let mut store = Store::new(&mut slots);
        assert!(!store.any_running(0.0).unwrap());
        store.set_target(1, 1.0, spring, 10.0).unwrap();
        store.set_target(1, 1.0, spring, 10.1).unwrap();
        let end = 10.0 + seconds;
        assert!(store.any_running(end - 0.001).unwrap());
        assert!((store.sample(1, end - 0.001).unwrap().value - 1.0).abs() < 0.00001);
        assert!(!store.any_running(end).unwrap());
        assert_eq!(store.sample(1, end).unwrap(), Sample { value: 1.0, velocity: 0.0 });
    }
}

#[test]
fn a_new_curve_restarts_the_same_goal_only_after_a_valid_handoff() {
    let mut slots = [Slot::default()];
    let mut store = Store::new(&mut slots);
    let original = Spring::duration(1.0, 0.25).unwrap();
    let changed = Spring::duration(1.0, 0.75).unwrap();
    store.set_target(0, 12.0, original, 2.0).unwrap();
    let handoff = store.sample(0, 2.125).unwrap();
    assert_eq!(store.set_target(0, 12.0, original, 1.0), Err(Error::InvalidTime));
    assert_eq!(store.set_target(0, f64::INFINITY, changed, 1.0), Err(Error::NonFiniteValue));
    assert_eq!(store.set_target(0, 12.0, changed, f64::MAX), Err(Error::InvalidTime));
    store.set_target(0, 12.0, changed, 2.125).unwrap();
    assert_eq!(store.sample(0, 2.125).unwrap(), handoff);
    assert!(store.any_running(3.0).unwrap());
    assert!(!store.any_running(3.125).unwrap());
}

#[test]
fn zero_duration_stops_immediately() {
    let mut slots = [Slot::default()];
    let mut store = Store::new(&mut slots);
    store.set_target(0, 12.0, Spring::duration(0.0, 1.0).unwrap(), 1.0).unwrap();
    assert_eq!(store.sample(0, 1.0).unwrap(), Sample { value: 12.0, velocity: 0.0 });
    assert!(!store.any_running(1.0).unwrap());
}

#[test]
fn invalid_calls_leave_the_motion_intact() {
    let mut slots = [Slot::default()];
    let mut store = Store::new(&mut slots);
    let spring = Spring::duration(1.0, 0.5).unwrap();
    store.set_target(0, 1.0, spring, 2.0).unwrap();
    assert_eq!(store.sample(1, 2.0), Err(Error::MissingSlot));
    assert_eq!(store.samples_at(2.0)(1), Err(Error::MissingSlot));
    for time in [1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(store.samples_at(time)(0), Err(Error::InvalidTime));
    }
    assert_eq!(store.set_target(1, 0.0, spring, 2.0), Err(Error::MissingSlot));
    assert_eq!(store.set_target(0, 0.0, spring, 1.0), Err(Error::InvalidTime));
    assert_eq!(store.set_target(0, f64::NAN, spring, 2.0), Err(Error::NonFiniteValue));
    assert_eq!(store.any_running(f64::INFINITY), Err(Error::InvalidTime));
    assert_eq!(Spring::physical(1.0, 0.0), Err(Error::InvalidSpring));
    assert_eq!(Spring::duration(-1.0, 0.5), Err(Error::InvalidSpring));
    assert_eq!(store.sample(0, 3.0).unwrap().value, 1.0);
}
