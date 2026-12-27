# inuit.tsc.hk

Run commands from `site/` with stable Rust and the `wasm32-unknown-unknown` target installed. `bunx wrangler dev` builds `public/field.wasm` and serves the site. Use `bunx wrangler deploy --dry-run` to check packaging.

## The igloo and the demos

[`src/snow.rs`](src/snow.rs) projects the igloo onto a grid of dots. Scroll to unfold the same dots into a snowfield. Hover to lift the fabric, drag it across the page or use the arrow keys and Space. Vertical swipes still scroll. Reduced motion starts the scene paused. The night switch reverses the ink and paper.

The poster stays visible until the first frame is ready, or indefinitely if WebAssembly fails. After changing the model, call `snow_points()` on a fresh instance of `public/field.wasm`, then `snow(0, 0, 0, 1)`. Save the 1440 × 1080 RGBA frame at the returned address in `memory` as a lossless `public/igloo.webp`. In the browser, `viewport` sizes the full drawing surface, `artwork` places the model using the poster’s layout box and `protect` fades the ink behind text and controls.

The home page and `/demos/` share springs and circle masks in [`src/lib.rs`](src/lib.rs). Inuit builds draw records and paints them in software. The browser forwards gestures and scroll progress and presents the RGBA frames. WebAssembly uses the Rust path because [the Inauguration binding](../crates/inuit-inaug/build.rs) requires 64-bit targets. In the sequencer, toggle notes, play the loop and change tempo. Leaving the instrument stops playback.

## Native output

The inspector shows the native screen in `/guide/`. To refresh its image from the repository root, run `cargo run --locked -p inuit --bin inuit -- render site/public/guide/snow.inui --font examples/fonts/Geist-Regular.ttf --width 340 --height 180 --snap site/public/guide/snow.png`. Use `--tree` with a local output path to read the accessibility bounds for the inspector. Keep the guide’s listing in sync with the downloadable file.

The charts use the [December 24 Metal comparison](../docs/benchmarks/renderers.md#december-24-comparison) and [capability studies](../docs/design/coverage.md), not timings from the browser.
