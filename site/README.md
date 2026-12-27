# inuit.tsc.hk

Run commands from `site/` with stable Rust and the `wasm32-unknown-unknown` target installed. `bunx wrangler dev` runs [`sh build.sh`](build.sh) and serves `public/`. Run the script first for standalone Cargo checks: it compiles the clock template with the repository’s native CLI before it builds the three WebAssembly modules. Use `bunx wrangler deploy --dry-run` to check packaging.

The site has one [page](public/index.html). The [Worker redirects](public/_redirects) send the former page URLs to it. [The navigation script](public/north.js) uses the original fragment when present, so `/benchmarks/#gpu` opens `/#gpu` rather than the first chart.

## The igloo and the demos

[`src/snow.rs`](src/snow.rs) projects the igloo onto a grid of dots. Scroll to unfold the same dots into a tide. Choose **Lettering** to form the word Inuit. Hover to lift the fabric, drag it across the page or use the arrow keys and Space. The margins show dots only where you lift them. Vertical swipes still scroll. Reduced motion starts the scene paused. The night switch reverses the ink and paper.

The poster stays visible until the first frame is ready, or indefinitely if WebAssembly fails. After changing the model, call `snow_points()` on a fresh instance of `public/field.wasm`, then `snow(0, 0, 0, 1, 0)`. Save the 1440 × 1080 RGBA frame at the returned address in `memory` as a lossless `public/igloo.webp`. In the browser, `viewport` sizes the canvas, `artwork` places the igloo and tide, and `protect` fades the ink behind text and controls.

[`src/lib.rs`](src/lib.rs) tracks springs and sequencer notes. Inuit builds draw records and paints them in software. The browser forwards gestures and scroll progress and presents the RGBA frames. WebAssembly uses the Rust path because [the Inauguration binding](../crates/inuit-inaug/build.rs) requires 64-bit targets.

In `#beat`, drag through the sky or across the score. Each row has a pitch and a color. [The Rust scene](src/aurora.rs) bends two ribbons to the notes, draws them with Inuit masks and reflects the result in the water. It caches the landscape until the aspect ratio changes. [The score](public/score.js) plays through Web Audio. Arrow keys move between notes, Space toggles a note, and Reset restores the melody and tempo. Without an audio device the score still lights up. Reduced motion skips the entrance and holds the sky still during playback. Leaving the instrument stops the loop.

## Native output

`#inside` separates the drawing instructions of [solstice.inui](public/platforms/solstice.inui). [The guest renderer](examples/resize.rs) exports the scene and paints it in three passes over the background: one gradient, six rectangles and 16 glyphs. Each sheet keeps only the pixels its pass changed. This reveals the whole sun when you lift the water away. Drag the clock or use the slider to put it back together. Select a sheet to inspect it. Reduced motion opens the stack without the entrance or scroll animation.

At `#platforms` the guest lays out the same file at 2× with [Geist Regular](public/platforms/OFL.txt). At 639 points the clock sits below the sun. At 640 it sits beside it. Without WebAssembly, the inspector uses sections of a native print, so the part of the circle below the horizon stays hidden.

To refresh the clock and the `#guide` example, run these commands from the repository root:

```sh
cargo run --locked -p inuit --bin inuit -- render site/public/platforms/solstice.inui \
  --font examples/fonts/Geist-Regular.ttf --width 760 --height 300 --scale 2 --snap site/public/platforms/solstice.png
cargo run --locked -p inuit --bin inuit -- render site/public/guide/snow.inui \
  --font examples/fonts/Geist-Regular.ttf --width 340 --height 180 --scale 2 --snap site/public/guide/snow.png
```

Check the sheet captions and [fallback clips](public/platforms/sizes.css) against the new clock, and the guide listing against [snow.inui](public/guide/snow.inui).

`#sdks` replays two native images from [the Inauguration studio app](https://github.com/softwarecorporation/inuit/tree/117d59c87b0b2adca58cd5a0b79c3f4cbca3296a/examples/studio). On x86-64 GNU/Linux, follow its compiler setup. Build `snapshot.in` with the scale argument of both `inuit_snapshot` calls set to 2. Copy `open.png` and `booked.png` to `site/public/sdks/`. Check that a second `update` with the same event restores the first image.

## Renderer comparisons

The eight scroll positions in `#speed` read medians and ranges from the table in `#method`. Keep it in sync with the [December 24 Metal comparison](https://github.com/softwarecorporation/inuit/blob/117d59c87b0b2adca58cd5a0b79c3f4cbca3296a/docs/benchmarks/renderers.md#december-24-comparison). This measures submission on one M5 Pro, not display latency. Later Inuit-only runs use different inputs or conditions. The separate [coverage study](https://github.com/softwarecorporation/inuit/blob/117d59c87b0b2adca58cd5a0b79c3f4cbca3296a/docs/design/coverage.md) documents the source revisions for the capability tables.

The live pixel comparison builds [corners.rs](examples/corners.rs) as a separate WebAssembly example. It calls Inuit’s software distance function, adapts Rune’s [nonnegative rounded corners](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-cpu-boot/src/shade.rs#L54-L70) ([MIT](public/benchmarks/rune.txt)) and translates GPUI 0.2.2’s [Metal distance function](https://docs.rs/crate/gpui/0.2.2/source/src/platform/mac/shaders.metal#1032-1077) to scalar Rust ([Apache 2.0](public/benchmarks/gpui.txt)). These functions are not dependencies of Inuit or the gallery.

Open `#live` and choose **Run test**. The [worker](public/benchmarks/measure.js) times each function separately with the same SIMD flags and angles. It rotates the order for six warm-ups and 24 measured rounds. Each sample is the time to draw four images divided by four. The traces share a scale from zero to the slowest reading. Compare the median and range with the samples. Pixel copies, comparison, marks and display are outside the timer. The shared loop bypasses native painting optimizations, so use the Metal study for native results.

Change the radius to clear the timings. Try zero radius to see the effect of GPUI’s square-corner shortcut. Marking differences only changes the preview. Reduced motion holds the drawing still until the final result.
