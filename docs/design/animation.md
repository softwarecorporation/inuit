# Motion on the caller's clock

A row is heading for 100 pixels when a tap sends it back. Its **target** was
100, but its **presentation value**, the position to draw at the time of the
tap, was 40. The return starts at 40 with the speed the row already had. It
may travel a little farther before turning around.

[Core Animation, lines 190–195](../research/core-animation.md#L190-L195),
supplies the split between target and presentation and the idea of keeping
motion as data. [Rune](../research/rune.md#element-tree) lets
motion run between view rebuilds. Its [spring track, lines 39–52](../research/animation.md#L39-L52),
supplies the closed-form calculation and the handoff of speed. Inuit has no
render server. If drawing stalls, the picture freezes, but the next sample
is on time without replaying missed frames.

## One slot holds one number

`Store::new(&mut slots)` borrows an array such as `[Slot::default(); 4]`.
Each slot starts at zero. The caller supplies nonnegative seconds from one
clock, real or scripted. [`spring.in`](../../inaug/animation/spring.in) samples
the old segment at the event time and compares the target and curve before
restarting. Rust installs the new segment only on success and keeps the
reference implementation for builds without Inauguration. Neither path
allocates or needs the standard library. Only builds that link the spring
library reserve 104 bytes per store for two recent bases. Retargets with
matching curve coefficients and elapsed time share the calculation. Each
slot still applies its own starting position, velocity and goal.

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

Samples do not change the store: predicting
a future frame does not prevent an earlier tap. Only the latest segment of
each slot survives. Reads before its start, missing indices, invalid times,
nonfinite results and unsupported spring parameters return `Error`.

## Translate a keyed subtree without measuring it again

[`inuit_layout::motion::present`](../../crates/inuit-layout/src/motion.rs)
binds two slots to a full `Node::path`. Use stable IDs along the path. For
example, with a two-slot `store` starting at zero:

```rust
let row = Translation { path: "screen/port/row", x: 0, y: 1 };
store.set_target(row.x, 64., Spring::duration(1., 0.)?, now)?;
let next = present(&screen, &base, &store, &[row], display_time, &mut scratch)?;
```

Always sample from the original `base`. Give `next` to `inuit_scene::build`.
Keep the displayed screen and layout together until the new frame is accepted,
then use that pair for input. `Layout::hit_pressable` checks rectangular and
rounded clips, while `Layout::hit` only knows the rectangles. For transformed
input use the scene's `local_hit` as in `Frame::hit`.

[`motion.in`](../../inaug/animation/motion.in) adds matching translations in device pixels
to the inherited offset. A moving clip travels with its subtree, while a fixed
parent still clips moving children. Missing paths have no effect. The caller
owns slot reuse and can stop both axes immediately with a zero duration, even
when the target is unchanged. The [render and tap tests](../../crates/inuit-soft/tests/motion.rs)
exercise this switch during a reversal.

With no bindings, `present` returns the base without using scratch. Otherwise the caller
lends one `LayoutNode` copy and two `f32` offsets per node, plus four machine
words per binding and alignment. Each node scans the sampled bindings by word
index: path pointer, byte count, x bits, y bits. A length mismatch skips the
path comparison. Scratch exhaustion returns `MotionError::Full` without
changing the displayed frame.

## The macOS window clock

On macOS 14 and later, standalone and attached views use the view's display
link. `Frames::frame_time` receives a per-view request ID, `now` and the
link's `targetTimestamp` in Core Animation seconds. [The clock](../../inaug/animation/clock.in)
uses `now` for late predictions, manual draws and the timer on older systems.
Retarget at `now`. Call `FrameTime::motion` with the original layout, draw
the result and return its running flag from `needs_frame`. The last sample
still draws. An idle tick checks feedback without acquiring a drawable.

`draw()` reports submission only. On macOS 10.15.4 and later Metal's drawable
handler sends `presentedTime` back to the main thread. A `Frames` implementation
can keep a bounded set of candidate screen/layout pairs by ID and promote only
the matching pair on `presentation(time, Some(actual))`. Failures, zero times
and stale reports yield `None`. A missing callback never confirms a frame.
Keep the last confirmed pair for hits, even when discarding older candidates.
The window doesn't store these pairs for the program or change `ScreenFrames`.

`cargo test -p inuit-window --test panel` checks every requested spring position
against its effective target, the final idle tick, a rejected submission and
replayed taps. After an expired prediction, the replay tests both a future
target during motion and a tick that arrives after the spring has settled.
Set `INUIT_REQUIRE_PRESENTED_TIME=1` on a Mac with a display to require
real confirmations and taps across a failed return frame. Virtual displays
can provide no positive timestamps, in which case the default test reports
that it skipped the real display hit check.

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

## Retargeting 32 buttons on x86-64 Linux

With Inauguration enabled before and after the change, the two-basis cache
and revised spring calculation reduced moving frames from 45.91 to 26.01 µs.
Settled frames took longer, from 16.91 to 19.37 µs. The cache costs 104 bytes
per `Store` when the spring library is linked and nothing in Rust-only builds.

Each frame called `set_target` for both axes of 32 buttons, prepared scratch
space, ran `present` and read the resulting positions. The timing excludes
initial layout, painting and display. At a scripted 60 Hz, moving targets
reversed every eight frames. Settled buttons received the same targets after
their deadline. Each figure is the median of seven interleaved release runs
on one pinned CPU. Each run used the median time per frame across 21 batches
of 240 frames. The position checksums matched.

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
