//! The binding of `inaug/animation/spring.in`, the arithmetic of the springs, with
//! numbers of 64 bits. Every function
//! takes and gives numbers of 64 bits as their bits, in registers of whole
//! numbers.

/// The functions of `inaug/animation/spring.in`, each with the C calling convention.
///
/// # Safety
///
/// Lend two writable words to `sin_cos` and four to the other output pointers.
pub struct Spring {
    retarget: unsafe extern "C" fn(*const f64, *const f64, *mut u64, *mut u64) -> usize,
    sample: unsafe extern "C" fn(*const f64, u64, *mut u64, *mut u64) -> usize,
    physical: unsafe extern "C" fn(u64, u64, *mut u64) -> usize,
    duration: unsafe extern "C" fn(u64, u64, *mut u64) -> usize,
    /// The square root of a number of zero or more, as `sqrt` does in the
    /// Rust of `inuit-anim`.
    pub sqrt: unsafe extern "C" fn(bits: u64) -> u64,
    /// The exponential of the negative of a number, as `decay` does.
    pub decay: unsafe extern "C" fn(bits: u64) -> u64,
    /// The sine and the cosine of a number, as `sin_cos` does.
    pub sin_cos: unsafe extern "C" fn(bits: u64, out: *mut u64) -> usize,
    /// The two functions a spring is made of, as `Spring::basis` does.
    pub basis: unsafe extern "C" fn(stiffness: u64, half_damping: u64, root_gap: u64, t: u64, out: *mut u64) -> usize,
    /// The value and the velocity of a spring, as `Slot::sample` does.
    pub value: unsafe extern "C" fn(start_value: u64, start_velocity: u64, target: u64, stiffness: u64, half_damping: u64, root_gap: u64, t: u64, out: *mut u64) -> usize,
}

/// What stands in every word a function was not lent. It must still stand
/// there afterwards: a function writes only the words it is lent.
const GUARD: u64 = u64::MAX;

/// True when the words a function was not lent still hold the guard.
fn guarded(out: &[u64; 6], lent: usize) -> bool {
    out[lent..].iter().all(|word| *word == GUARD)
}

fn parameters(make: unsafe extern "C" fn(u64, u64, *mut u64) -> usize, x: f64, y: f64) -> Option<[f64; 4]> {
    let mut out = [GUARD; 6];
    // SAFETY: both constructors write four words on success and none on error.
    let valid = unsafe { make(x.to_bits(), y.to_bits(), out.as_mut_ptr()) };
    debug_assert!(guarded(&out, if valid == 1 { 4 } else { 0 }));
    (valid == 1).then(|| [out[0], out[1], out[2], out[3]].map(f64::from_bits))
}

/// Two cached bases and a cursor only when the spring library is linked.
#[derive(Default)]
pub struct SpringCurves([u64; if cfg!(inauguration_spring) { 13 } else { 0 }]);

pub enum Retarget {
    Keep,
    Replace { value: f64, velocity: f64 },
    InvalidTime,
    NonFiniteValue,
}

impl Spring {
    /// Only a replacement inherits the sample taken at the event time.
    #[inline]
    pub fn retarget(&self, segment: &[f64; 8], proposed: &[f64; 8], curves: &mut SpringCurves) -> Retarget {
        let mut out = [GUARD; 6];
        // SAFETY: Spring exists only with inauguration_spring, so the cache has
        // thirteen words. Both segments are read-only and the output is separate.
        let code = unsafe { (self.retarget)(segment.as_ptr(), proposed.as_ptr(), curves.0.as_mut_ptr(), out.as_mut_ptr()) };
        debug_assert!(guarded(&out, 4));
        match code {
            0 => Retarget::Keep,
            1 => Retarget::Replace { value: f64::from_bits(out[0]), velocity: f64::from_bits(out[1]) },
            2 => Retarget::InvalidTime,
            _ => Retarget::NonFiniteValue,
        }
    }

    /// Sample a retained segment, or reject a clock before its start or outside finite time.
    /// Start each frame with thirteen zero words and reuse them for all its tracks.
    pub fn sample(&self, segment: &[f64; 8], time: f64, frame: &mut [u64; 13]) -> Option<(f64, f64)> {
        let mut out = [GUARD; 6];
        // SAFETY: eight input doubles, two six-word entries and a cursor, four separate output words.
        let valid = unsafe { (self.sample)(segment.as_ptr(), time.to_bits(), frame.as_mut_ptr(), out.as_mut_ptr()) };
        debug_assert!(guarded(&out, if valid == 1 { 4 } else { 0 }));
        (valid == 1).then(|| (f64::from_bits(out[0]), f64::from_bits(out[1])))
    }

    /// Stiffness, half damping, root gap and settling time, or an invalid spring.
    pub fn physical(&self, stiffness: f64, damping: f64) -> Option<[f64; 4]> {
        parameters(self.physical, stiffness, damping)
    }

    /// The same four coefficients from a duration and bounce.
    pub fn duration(&self, seconds: f64, bounce: f64) -> Option<[f64; 4]> {
        parameters(self.duration, seconds, bounce)
    }

    /// The square root of a number of zero or more, as `sqrt` does in the Rust.
    pub fn sqrt_of(&self, x: f64) -> f64 {
        // SAFETY: the function reads and writes nothing but its argument and its result.
        f64::from_bits(unsafe { (self.sqrt)(x.to_bits()) })
    }

    /// The exponential of the negative of a number, as `decay` does in the Rust.
    pub fn decay_of(&self, x: f64) -> f64 {
        // SAFETY: the function reads and writes nothing but its argument and its result.
        f64::from_bits(unsafe { (self.decay)(x.to_bits()) })
    }

    /// The sine and the cosine of a number, as `sin_cos` does in the Rust.
    pub fn sin_cos_of(&self, angle: f64) -> (f64, f64) {
        let mut out = [GUARD; 6];
        // SAFETY: the function is lent two words to write.
        unsafe { (self.sin_cos)(angle.to_bits(), out.as_mut_ptr()) };
        debug_assert!(guarded(&out, 2), "inuit-spring-sin-cos wrote past the two words it was lent");
        (f64::from_bits(out[0]), f64::from_bits(out[1]))
    }

    /// The two functions a spring is made of `t` seconds after it was set, as
    /// `Spring::basis` does in the Rust: the stiffness, half the damping and the
    /// gap between the roots of the spring.
    pub fn basis_of(&self, stiffness: f64, half_damping: f64, root_gap: f64, t: f64) -> (f64, f64) {
        let mut out = [GUARD; 6];
        // SAFETY: the function is lent four words: it writes its result in the first two and keeps the rest for a moment.
        unsafe { (self.basis)(stiffness.to_bits(), half_damping.to_bits(), root_gap.to_bits(), t.to_bits(), out.as_mut_ptr()) };
        debug_assert!(guarded(&out, 4), "inuit-spring-basis wrote past the four words it was lent");
        (f64::from_bits(out[0]), f64::from_bits(out[1]))
    }

    /// The value and the velocity of a spring `t` seconds after it was set,
    /// from where it started, the target and the spring itself, as
    /// `Slot::sample` does in the Rust.
    pub fn value_of(&self, start: (f64, f64), target: f64, spring: (f64, f64, f64), t: f64) -> (f64, f64) {
        let mut out = [GUARD; 6];
        // SAFETY: the function is lent four words: it writes its result in the first two and keeps the rest for a moment.
        unsafe {
            (self.value)(start.0.to_bits(), start.1.to_bits(), target.to_bits(), spring.0.to_bits(), spring.1.to_bits(), spring.2.to_bits(), t.to_bits(), out.as_mut_ptr())
        };
        debug_assert!(guarded(&out, 4), "inuit-spring-value wrote past the four words it was lent");
        (f64::from_bits(out[0]), f64::from_bits(out[1]))
    }
}

// The functions of `inaug/animation/spring.in`, which only a build that has linked their
// library declares.
#[cfg(inauguration_spring)]
unsafe extern "C" {
    #[link_name = "inuit-spring-retarget"]
    fn retarget(segment: *const f64, proposed: *const f64, curves: *mut u64, out: *mut u64) -> usize;
    #[link_name = "inuit-spring-sample"]
    fn sample(segment: *const f64, time: u64, frame: *mut u64, out: *mut u64) -> usize;
    #[link_name = "inuit-spring-physical"]
    fn physical(stiffness: u64, damping: u64, out: *mut u64) -> usize;
    #[link_name = "inuit-spring-duration"]
    fn duration(seconds: u64, bounce: u64, out: *mut u64) -> usize;
    #[link_name = "inuit-spring-sqrt"]
    fn sqrt(bits: u64) -> u64;
    #[link_name = "inuit-spring-decay"]
    fn decay(bits: u64) -> u64;
    #[link_name = "inuit-spring-sin-cos"]
    fn sin_cos(bits: u64, out: *mut u64) -> usize;
    #[link_name = "inuit-spring-basis"]
    fn basis(stiffness: u64, half_damping: u64, root_gap: u64, t: u64, out: *mut u64) -> usize;
    #[link_name = "inuit-spring-value"]
    fn value(start_value: u64, start_velocity: u64, target: u64, stiffness: u64, half_damping: u64, root_gap: u64, t: u64, out: *mut u64) -> usize;
}

/// The functions of `inaug/animation/spring.in`.
#[cfg(inauguration_spring)]
static SPRING: Spring = Spring { retarget, sample, physical, duration, sqrt, decay, sin_cos, basis, value };

/// The functions of `inaug/animation/spring.in`, or `None` without the library.
#[cfg(inauguration_spring)]
#[inline]
pub fn spring() -> Option<&'static Spring> {
    crate::given(&SPRING)
}

#[cfg(not(inauguration_spring))]
#[inline]
pub fn spring() -> Option<&'static Spring> {
    None
}
