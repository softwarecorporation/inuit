//! Core Animation timestamps as IEEE 754 words. No borrowed memory crosses the call.
#[cfg(inauguration_clock)]
unsafe extern "C" {
    #[link_name = "inuit-clock-target"]
    safe fn target(now: u64, predicted: u64) -> u64;
    #[link_name = "inuit-clock-confirm"]
    safe fn confirm(start: u64, last: u64, actual: u64) -> u64;
}

pub fn clock_target(now: f64, predicted: f64) -> f64 {
    #[cfg(inauguration_clock)]
    if crate::asked() != 1 {
        return f64::from_bits(target(now.to_bits(), predicted.to_bits()));
    }
    if predicted.is_finite() && predicted > now { predicted } else { now }
}

pub fn clock_confirm(start: f64, last: f64, actual: f64) -> Option<f64> {
    #[cfg(inauguration_clock)]
    if crate::asked() != 1 {
        let bits = confirm(start.to_bits(), last.to_bits(), actual.to_bits());
        return (bits != 0).then(|| f64::from_bits(bits));
    }
    (actual.is_finite() && actual > last && actual >= start).then_some(actual)
}
