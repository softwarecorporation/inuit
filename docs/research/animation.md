# Animation and a steady frame

Suppose a row is moving from 0 to 100 and a tap sends it back when it reaches
40. Starting the return at 100 makes the row jump. Starting at 40 with zero
velocity loses its momentum. Inuit should keep the destination separately
and sample both position and velocity when the tap changes it. These are the
two halves of the answer in [Core Animation](core-animation.md#drawing)
and [Rune's spring track][track].

## A target, a sample and a displayed frame

Apple's [Core Animation Basics][trees] distinguishes the model tree (target
values), the presentation tree (in-flight values) and the private render tree
that runs the animations. A [transaction](https://developer.apple.com/documentation/quartzcore/catransaction)
commits related changes together. Apple's [render server](https://developer.apple.com/videos/play/tech-talks/10857/)
can keep animating committed content while the app is busy. Sampling a spring
in Inuit's own drawing loop would give it no such independence if that loop
stalls. Borrow the separation of values without requiring three trees or a
server in [Space](../design/architecture.md#the-rules-of-the-core).

There are two different times even **before** a frame reaches the screen.
On `CAMetalDisplayLink.Update`, [targetTimestamp][deadline] is the deadline to
call `present()` on the drawable. GPU work may continue afterward.
[targetPresentationTimestamp][prediction] estimates when the frame will appear
and is the time Apple recommends for motion. Neither reports that it appeared.
For that, Metal has [presentedTime](https://developer.apple.com/documentation/metal/mtldrawable/presentedtime).
Use the predicted value for drawing, and keep the geometry of the last known
displayed frame for taps. Where feedback is absent, label the last submitted
frame an estimate. A tap must not land on the row's future destination.

## Rune preserves momentum when the target changes

The [Rune trial](rune.md) pins the MIT source at `2e1b499`. Its
[rune-motion manifest](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-motion/Cargo.toml#L1-L16)
marks version 0.1.0 unpublished and depends on `rune-alloc`. Apple's
[system framework](core-animation.md) is proprietary. These are references,
not proposed dependencies.

Rune has two useful examples. [SpringTrack][track] computes the coefficients
of a closed-form solution when the goal changes. Sampling at a monotonic time
returns position, velocity and whether motion continues. Retargeting samples
the old track at the change time and starts the new one with the displacement
from the new goal and the old velocity. Once settled, it returns the exact
target and zero velocity. With this formulation a missed tick needs no loop
over the missing frames: evaluate the same segment at the new time.

Separately, the [flat scene's SpringTable][table] indexes tracks by element ID
and property. A newly mounted property starts at its target. The table advances
by elapsed time, checks both displacement and speed, and removes tracks unseen
in the current generation. Its `Vec` is the part to leave behind. For Inuit,
store active tracks in a caller-sized slice and retire missing identities on
a successful tree update, never just because a paint-only tick skipped layout.

## Layout and drawing share the deadline

At `90366f8` Inuit's Mac window runs a repeating 1/60 second timer, skips a
clean window without a tap and takes a drawable before building the frame
(`crates/inuit-window/src/lib.rs:36,151–164,231–272`). The host rereads View IR,
lays out the screen and builds records, then handles the tap on that new layout
(`crates/inuit/src/lib.rs:304–336,489–495`). Metal's window path submits without
waiting, unlike `draw` (`crates/inuit-gpu/src/metal.rs:267–290`). Timing only
the return from `present` would therefore miss the GPU work.

At 60 Hz the interval is 1,000 / 60 ≈ 16.67 ms. At 120 Hz it is 8.33 ms.
Apple describes the [separate commit and render deadlines][hitches]. Here is
an illustrative budget, **not a measurement**: if the host wakes 6 ms before
submission and reserves 2 ms for encoding and submission, 4 ms remain for
input, sampling, layout and record building together. If software painting
must finish before handoff and takes 3 ms of those 4, only 1 ms remains.
Use the actual deadline and recent phase timings rather than these constants.

For Inuit, distinguish two edits. When a row slides intact, reuse its measured
lines and move its drawing, clip and hit geometry together. When the width
changes, rebreak text and propagate changed sizes to dependent siblings before
publishing the frame ([layout rules](../design/architecture.md#from-an-inui-file-to-the-screen)).
If time runs out, keep the previous complete frame, coalesce pending edits and
sample again at the next target time. Carry unfinished layout forward or lower
the requested cadence if it never fits. Dropping every expensive update would
freeze the screen.

## What Inuit should take

For the [milestones](../design/architecture.md#the-milestones):

1. **3 and 4, platform windows.** Pass a deadline and a predicted display time
   separately. Record submission, GPU completion and any display feedback by
   frame ID. Apply the same distinction to the milestone 2 Mac window.
2. **6, scrolling and fields.** Retarget from sampled position and velocity.
   Replay a reversal, a missed tick and removal of a moving row on a caller's
   clock. Compare the position at 50 ms with and without a tick at 25 ms.
3. **7, steady frames.** Measure layout, record building, painting and late
   displays separately. Compare a slide with a width change that wraps text.
   Stop requesting frames once motion settles and nothing is dirty.

[trees]: https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html
[track]: https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-motion/src/spring.rs#L308-L396
[table]: https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/flat_core/spring.rs#L38-L110
[deadline]: https://developer.apple.com/documentation/quartzcore/cametaldisplaylink/update/targettimestamp
[prediction]: https://developer.apple.com/documentation/quartzcore/cametaldisplaylink/update/targetpresentationtimestamp
[hitches]: https://developer.apple.com/documentation/xcode/understanding-hitches-in-your-app
