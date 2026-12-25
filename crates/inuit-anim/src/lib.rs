//! Scalar springs sampled at presentation time, independent of earlier frames.
#![no_std]
#![forbid(unsafe_code)]

mod math;
use math::{decay, sin_cos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    MissingSlot,
    InvalidSpring,
    InvalidTime,
    NonFiniteValue,
}

/// Position in the property's units and velocity in those units per second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub value: f64,
    pub velocity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    stiffness: f64,
    half_damping: f64,
    root_gap: f64,
    seconds: f64,
}

impl Spring {
    const INSTANT: Self = Self { stiffness: 0.0, half_damping: 0.0, root_gap: 0.0, seconds: 0.0 };

    fn from_parameters(parameters: Option<[f64; 4]>) -> Result<Self, Error> {
        let [stiffness, half_damping, root_gap, seconds] = parameters.ok_or(Error::InvalidSpring)?;
        Ok(Self { stiffness, half_damping, root_gap, seconds })
    }

    /// Unit mass. Both coefficients must be positive: a free oscillator never settles.
    pub fn physical(stiffness: f64, damping: f64) -> Result<Self, Error> {
        if let Some(inaug) = inuit_inaug::spring() {
            return Self::from_parameters(inaug.physical(stiffness, damping));
        }
        let a = damping * 0.5;
        let delta = stiffness - a * a;
        if stiffness <= 0.0 || a <= 0.0 || !delta.is_finite() || !stiffness.is_normal() {
            return Err(Error::InvalidSpring);
        }
        let gap = math::sqrt(delta.abs());
        // Rationalise a - gap to keep the slow root when damping is large.
        let slow = if delta < 0.0 { stiffness / (a + gap) } else { a };
        let seconds = 16.0 / slow;
        // Bound phase reduction and reject unrepresentable time scales.
        if !seconds.is_normal() || gap * seconds > 1e8 {
            return Err(Error::InvalidSpring);
        }
        Ok(Self { stiffness, half_damping: a, root_gap: gap, seconds })
    }

    /// Seconds until rest. Bounce ranges from 0 (critical damping) to 1.
    /// A zero duration sets the target immediately, discarding momentum.
    pub fn duration(seconds: f64, bounce: f64) -> Result<Self, Error> {
        if let Some(inaug) = inuit_inaug::spring() {
            return Self::from_parameters(inaug.duration(seconds, bounce));
        }
        if !(0.0..=1.0).contains(&bounce) || !seconds.is_finite() || seconds < 0.0 {
            return Err(Error::InvalidSpring);
        }
        if seconds == 0.0 {
            return Ok(Self::INSTANT);
        }
        let a = 16.0 / seconds;
        let gap = 2.0 * a * bounce;
        let stiffness = a * a + gap * gap;
        if !stiffness.is_normal() {
            return Err(Error::InvalidSpring);
        }
        Ok(Self { stiffness, half_damping: a, root_gap: gap, seconds })
    }

    /// After sixteen slow decay times the store returns the exact target.
    pub fn settling_time(self) -> f64 {
        self.seconds
    }

    // The same pair of basis functions gives both displacement and its derivative.
    fn basis(self, t: f64) -> (f64, f64) {
        let a = self.half_damping;
        let b = self.root_gap;
        if b == 0.0 {
            let e = decay(a * t);
            (e, t * e)
        } else if self.stiffness < a * a {
            // Near a repeated root, subtracting two nearly equal exponentials
            // loses the velocity term. Use the series for sinh(bt)/b there.
            let z = b * t;
            if z < 1e-4 {
                let e = decay(a * t);
                return (e * (1.0 + z * z / 2.0), e * t * (1.0 + z * z / 6.0));
            }
            let slow = decay(self.stiffness / (a + b) * t);
            let fast = decay((a + b) * t);
            ((slow + fast) * 0.5, (slow - fast) * 0.5 / b)
        } else {
            let (sin, cos) = sin_cos(b * t);
            let e = decay(a * t);
            (e * cos, e * sin / b)
        }
    }
}

/// Storage for one property. The default is at rest at zero.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    start: Sample,
    target: f64,
    spring: Spring,
    since: f64,
}

impl Default for Slot {
    fn default() -> Self {
        Self { start: Sample::default(), target: 0.0, spring: Spring::INSTANT, since: 0.0 }
    }
}

impl Slot {
    fn segment(&self) -> [f64; 8] {
        let spring = self.spring;
        [
            self.start.value, self.start.velocity, self.target, spring.stiffness,
            spring.half_damping, spring.root_gap, spring.seconds, self.since,
        ]
    }

    fn running(&self, time: f64) -> bool {
        time < self.since + self.spring.seconds
            && (self.start.value != self.target || self.start.velocity != 0.0)
    }

    fn sample(&self, time: f64) -> Result<Sample, Error> {
        if !time.is_finite() || time < self.since {
            return Err(Error::InvalidTime);
        }
        if !self.running(time) {
            return Ok(Sample { value: self.target, velocity: 0.0 });
        }
        if time == self.since {
            return Ok(self.start);
        }
        // The arithmetic is made through Inauguration when the build has linked
        // `inaug/animation/spring.in`; what follows is its measure.
        if let Some(inaug) = inuit_inaug::spring() {
            let (value, velocity) = inaug.value_of(
                (self.start.value, self.start.velocity),
                self.target,
                (self.spring.stiffness, self.spring.half_damping, self.spring.root_gap),
                time - self.since,
            );
            if !value.is_finite() || !velocity.is_finite() {
                return Err(Error::NonFiniteValue);
            }
            return Ok(Sample { value, velocity });
        }
        let (c, s) = self.spring.basis(time - self.since);
        let x = self.start.value - self.target;
        let v = self.start.velocity;
        let d = self.spring.half_damping * s;
        let value = self.target + (c + d) * x + s * v;
        let velocity = (c - d) * v - self.spring.stiffness * s * x;
        if !value.is_finite() || !velocity.is_finite() {
            return Err(Error::NonFiniteValue);
        }
        Ok(Sample { value, velocity })
    }
}

/// Slot indices belong to the caller. Times are seconds since a common origin.
pub struct Store<'a> {
    slots: &'a mut [Slot],
    // Only the curve coefficients and elapsed time enter a basis, never the goal.
    curves: inuit_inaug::SpringCurves,
}

impl<'a> Store<'a> {
    pub fn new(slots: &'a mut [Slot]) -> Self {
        Self { slots, curves: Default::default() }
    }

    /// Only the latest segment is retained. Repeating an unchanged goal and
    /// spring must not postpone rest on each rebuild.
    pub fn set_target(
        &mut self,
        index: usize,
        target: f64,
        spring: Spring,
        time: f64,
    ) -> Result<(), Error> {
        let slot = self.slots.get_mut(index).ok_or(Error::MissingSlot)?;
        if let Some(inaug) = inuit_inaug::spring() {
            use inuit_inaug::Retarget;
            let proposed = Slot { start: Sample::default(), target, spring, since: time };
            return match inaug.retarget(&slot.segment(), &proposed.segment(), &mut self.curves) {
                Retarget::Keep => Ok(()),
                Retarget::Replace { value, velocity } => {
                    *slot = Slot { start: Sample { value, velocity }, ..proposed };
                    Ok(())
                }
                Retarget::InvalidTime => Err(Error::InvalidTime),
                Retarget::NonFiniteValue => Err(Error::NonFiniteValue),
            };
        }
        if !target.is_finite() {
            return Err(Error::NonFiniteValue);
        }
        let start = slot.sample(time)?;
        if slot.target != target || slot.spring != spring {
            if spring.seconds > 0.0 && time + spring.seconds == time {
                return Err(Error::InvalidTime);
            }
            *slot = Slot { start, target, spring, since: time };
        }
        Ok(())
    }

    /// Reading a predicted frame does not advance the clock for input events.
    pub fn sample(&self, index: usize, time: f64) -> Result<Sample, Error> {
        self.slots.get(index).ok_or(Error::MissingSlot)?.sample(time)
    }

    /// Sample several properties at one presentation time, sharing spring curves only within this frame.
    pub fn samples_at(&self, time: f64) -> impl FnMut(usize) -> Result<Sample, Error> + '_ {
        let mut frame = [0; 13];
        let native = inuit_inaug::spring();
        move |index| {
            let Some(inaug) = native else { return self.sample(index, time) };
            let slot = self.slots.get(index).ok_or(Error::MissingSlot)?;
            let (value, velocity) = inaug.sample(&slot.segment(), time, &mut frame).ok_or(Error::InvalidTime)?;
            if !value.is_finite() || !velocity.is_finite() {
                return Err(Error::NonFiniteValue);
            }
            Ok(Sample { value, velocity })
        }
    }

    /// Ask at or after the latest change to any slot.
    pub fn any_running(&self, time: f64) -> Result<bool, Error> {
        if !time.is_finite() || time < 0.0 || self.slots.iter().any(|slot| time < slot.since) {
            return Err(Error::InvalidTime);
        }
        Ok(self.slots.iter().any(|slot| slot.running(time)))
    }
}
