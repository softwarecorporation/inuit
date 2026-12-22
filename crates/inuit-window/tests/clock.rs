use inuit_inaug::{clock_confirm, clock_target};

#[test]
fn missing_and_expired_predictions_sample_now() {
    assert_eq!(clock_target(5., 5.125), 5.125);
    for time in [0., -1., 4.875, 5., f64::INFINITY, f64::NAN] {
        assert_eq!(clock_target(5., time), 5.);
    }
}

#[test]
fn only_new_display_measurements_can_replace_a_hit_snapshot() {
    for time in [0., -1., 4., 4.875, 5., f64::INFINITY, f64::NAN] {
        assert_eq!(clock_confirm(4.75, 5., time), None);
    }
    assert_eq!(clock_confirm(5., 4., 4.75), None);
    assert_eq!(clock_confirm(5., 4., 5.125), Some(5.125));
}
