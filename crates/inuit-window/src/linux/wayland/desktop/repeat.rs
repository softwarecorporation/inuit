use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Repeat {
    delay: Duration,
    period: Duration,
    active: Option<(u32, Instant)>,
}

impl Repeat {
    pub fn configure(&mut self, rate: i32, delay: i32, now: Instant) {
        if rate <= 0 || delay < 0 {
            *self = Self::default();
            return;
        }
        self.delay = Duration::from_millis(delay as u64);
        self.period = (Duration::from_secs(1) / rate as u32).max(Duration::from_millis(1));
        if let Some((_, next)) = &mut self.active {
            *next = now + self.delay;
        }
    }

    pub fn press(&mut self, code: u32, now: Instant) {
        if !self.period.is_zero() {
            self.active = Some((code, now + self.delay));
        }
    }

    pub fn release(&mut self, code: u32) {
        if self.active.is_some_and(|(held, _)| held == code) {
            self.cancel();
        }
    }

    pub fn cancel(&mut self) {
        self.active = None;
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.active.map(|(_, next)| next)
    }

    pub fn due(&mut self, now: Instant) -> Option<u32> {
        let (code, next) = self.active.as_mut()?;
        if now < *next {
            return None;
        }
        // Keep the cadence through poll rounding, but never replay a backlog.
        *next += self.period;
        if *next <= now {
            *next = now + self.period;
        }
        Some(*code)
    }
}

#[test]
fn repeat_follows_delay_rate_and_the_latest_repeatable_key() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut repeat = Repeat::default();
    repeat.press(30, start);
    assert_eq!(repeat.deadline(), None);
    repeat.configure(20, 250, start);
    repeat.press(30, start);
    assert_eq!(repeat.due(at(249)), None);
    assert_eq!(repeat.due(at(251)), Some(30));
    assert_eq!(repeat.due(at(299)), None);
    assert_eq!(repeat.due(at(300)), Some(30));
    repeat.press(48, at(301));
    repeat.release(30);
    assert_eq!(repeat.due(at(350)), None);
    assert_eq!(repeat.due(at(551)), Some(48));
    assert_eq!(repeat.due(at(900)), Some(48));
    assert_eq!(repeat.due(at(900)), None);
    repeat.release(48);
    assert_eq!(repeat.deadline(), None);
}

#[test]
fn disabling_during_a_hold_does_not_restart_it_on_enable() {
    let now = Instant::now();
    let mut repeat = Repeat::default();
    repeat.configure(10, 0, now);
    repeat.press(30, now);
    assert_eq!(repeat.due(now), Some(30));
    repeat.configure(0, 0, now);
    repeat.press(48, now);
    repeat.configure(20, 250, now);
    assert_eq!(repeat.deadline(), None);
}
