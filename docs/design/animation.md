# Motion on the caller's clock

A row is heading for 100 pixels when a tap sends it back. Its **target** was
100, but its **presentation value**, the position to draw at the time of the
tap, was 40. The return starts at 40 with the speed the row already had. It
may travel a little farther before turning around.

[Core Animation, lines 190–195](../research/core-animation.md#L190-L195),
supplies the split between target and presentation and the idea of keeping
motion as data. [Rune, lines 127–133](../research/rune.md#L127-L133), lets
motion run between view rebuilds. Its [spring track, lines 39–52](../research/animation.md#L39-L52),
supplies the closed-form calculation and the handoff of speed. Inuit has no
render server. If drawing stalls, the picture freezes, but the next sample
is on time without replaying missed frames.

## One slot holds one number

`Store::new(&mut slots)` borrows an array such as `[Slot::default(); 4]`.
Each slot starts at zero. The library uses no allocator, standard library,
unsafe code or dependencies. The caller supplies nonnegative seconds from
one clock, real or scripted.

1. Give each stable node key and property a slot index. On first appearance,
   use `set_target(index, value, Spring::duration(0.0, 0.0)?, now)` to place
   it immediately. On a change, call `set_target` with a spring and the time
   of the change. Repeating the same target and spring leaves the clock alone.
2. Call `sample(index, display_time)` for the predicted time the frame will
   appear. Put `Sample.value` into the screen's frame data, keeping the target
   in the program's data. For a scrolling list, move the contents and their
   hit boxes together inside the viewport. Use the last displayed geometry
   for taps. A rectangle needs four slots; a width change may need new layout.
3. Draw this frame, including the last one at rest. Ask for another while
   `any_running(display_time)?` is true or the screen has other changes.
   Reclaim removed keys only when the new tree has been accepted.

These are steps for a host. **No node property is connected yet**, so adding
the crate alone moves nothing. Samples do not change the store: predicting
a future frame does not prevent an earlier tap. Only the latest segment of
each slot survives. Reads before its start, missing indices, invalid times,
nonfinite results and unsupported spring parameters return `Error`.

## The start and the elapsed time determine the answer

`Spring::physical(k, damping)` models a unit mass. The acceleration is minus
the stiffness times the distance from the target, minus damping times the
velocity. Both coefficients must be positive. Let `a` be half the damping,
`b = sqrt(abs(k - a²))` and `t` the seconds since the change.

| Spring | How displacement decays | `settling_time()` in seconds |
| --- | --- | --- |
| Under damped (`k > a²`) | A sine and cosine at angular frequency `b`, multiplied by `exp(-a t)` | `16 / a` |
| Critical (`k = a²`) | A straight line in time multiplied by `exp(-a t)` | `16 / a` |
| Over damped (`k < a²`) | Two exponentials with rates `a + b` and `k / (a + b)` | `16 (a + b) / k` |

The [solver](../../crates/inuit-anim/src/lib.rs) fits the curve to the initial
displacement and velocity and evaluates its derivative for speed. The
[arithmetic](../../crates/inuit-anim/src/math.rs) uses fixed-length series
on small intervals. The work never grows with the number of missed frames.
The physical constructor rejects `b × settling_time > 10⁸` to bound the
range of the calculation.

`Spring::duration(seconds, bounce)` sets `a = 16 / seconds`, `b = 2 a × bounce`
and `k = a² + b²`. Bounce runs from 0 (critical) to 1 (most overshoot).
Zero seconds bypasses the calculation and stops immediately. Otherwise the
slow exponential falls to about 0.000000113 after sixteen decay times. This
is a stopping rule, not an absolute pixel tolerance: at that time the store
reports the exact target and zero velocity, even after a reversal.

## Time per sweep on an Apple M5 Pro

`cargo run --release -p inuit-anim --example motion -j 2` measured these
times on the shared Mac. Each number is the shortest of 30 batches divided
by the sweeps per batch. Each batch makes 10,000 slot calls, excluding setup.

| One sweep | Microseconds |
| --- | ---: |
| Sample 1 | 0.0273 |
| Sample 100 | 2.7258 |
| Sample 1,000 | 27.4541 |
| Set 1,000 new targets | 28.0542 |

The [example](../../crates/inuit-anim/examples/motion.rs) samples moving
one-second springs with bounce 0.5 at 0.125 seconds. Writes reverse the
targets every 0.125 seconds, so they include sampling the old motion.
Five repeats under load took 30.66–30.70 µs to sample 1,000 and 31.22–40.72 µs
to retarget them. These are single-threaded calls, excluding layout and paint.
