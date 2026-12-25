# inuit.tsc.hk

Run commands from `site/` with stable Rust and the `wasm32-unknown-unknown` target installed. `bunx wrangler dev` builds `public/field.wasm` and serves the site. Use `bunx wrangler deploy --dry-run` to check packaging.

`src/lib.rs` holds the field state and paints through `inuit-scene` and `inuit-soft`. The browser forwards gestures and scroll progress, then copies each RGBA frame into the canvas. The browser uses the Rust path because [the Inauguration binding](../crates/inuit-inaug/build.rs) requires 64-bit targets.

Check the five shapes by scrolling. Pause, drag to rotate, then vary wave height and coil turns. With reduced motion the field starts still and switches shapes without interpolating. The charts use the [December 24 run](../docs/benchmarks/renderers.md) and [backend rows B1–B5](../docs/design/coverage.md#B1), not timings from the browser.
