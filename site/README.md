# inuit.tsc.hk

Run commands from `site/` with stable Rust and the `wasm32-unknown-unknown` target installed. `bunx wrangler dev` builds `public/field.wasm` and serves the site. Use `bunx wrangler deploy --dry-run` to check packaging.

The home page pairs an SVG igloo with an inspector for the native screen in `/guide/`. To refresh its image from the repository root, run `cargo run --locked -p inuit --bin inuit -- render site/public/guide/snow.inui --font examples/fonts/Geist-Regular.ttf --width 340 --height 180 --snap site/public/guide/snow.png`. Use `--tree` with a local output path to read the accessibility bounds for the inspector. Keep the guide’s listing in sync with the downloadable file.

For `/demos/`, `src/lib.rs` holds the field state and paints through `inuit-scene` and `inuit-soft`. The browser forwards gestures and scroll progress, then copies each RGBA frame into the canvas. The browser uses the Rust path because [the Inauguration binding](../crates/inuit-inaug/build.rs) requires 64-bit targets.

Hover to scatter the lettering, drag it into a trail and scroll into the tide. Use the arrow keys and Space for keyboard control. Toggle notes, play the loop and change tempo. Leaving the instrument stops playback. Reduced motion disables autoplay and interpolation. The charts use the [December 24 run](../docs/benchmarks/renderers.md) and [capability studies](../docs/design/coverage.md), not timings from the browser.
