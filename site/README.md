# inuit.tsc.hk

Run commands from `site/` with stable Rust and the `wasm32-unknown-unknown` target installed. `bunx wrangler dev` builds `public/field.wasm` and serves the site. Use `bunx wrangler deploy --dry-run` to check packaging.

`src/lib.rs` holds the field state and paints through `inuit-scene` and `inuit-soft`. The browser forwards gestures and scroll progress, then copies each RGBA frame into the canvas. The browser uses the Rust path because [the Inauguration binding](../crates/inuit-inaug/build.rs) requires 64-bit targets.

Hover to scatter the lettering, drag it into a trail and scroll into the tide. Use the arrow keys and Space for keyboard control. Toggle notes, play the loop and change tempo. Leaving the instrument stops playback. Reduced motion disables autoplay and interpolation. The charts use the [December 24 run](../docs/benchmarks/renderers.md) and [capability studies](../docs/design/coverage.md), not timings from the browser.
