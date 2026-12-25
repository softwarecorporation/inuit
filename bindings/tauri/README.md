# A PNG preview in a Tauri 2 app

The Rust host calls `inuit_tauri::snapshot(template, &context, font, width, height, scale)`
with a trusted `.inui` string, a `serde_json::Value`, font bytes and a viewport
in points. Inuit checks that the scale is positive, each scaled side is at
least one pixel and the area is at most 67,108,864 pixels. It paints a
software frame in process and returns PNG bytes.

The example command binds a short label to [a bundled template](host/label.inui)
at 320 × 80 pixels. The WebView draws the PNG on a
canvas. Tauri still owns the window, WebView, events and IPC. This example
does not translate HTML or forward input to Inuit.

## Add the command to an existing app

1. In `src-tauri/Cargo.toml`, add `inuit-tauri = { path = "../../inuit/bindings/tauri" }`
   and `serde_json = "1"` under `[dependencies]` for sibling app and Inuit checkouts. This isolated
   workspace reuses crates in Inuit's [dependency list](../../THIRD_PARTY.md).
   The app supplies Tauri and its own dependency licences.
2. Copy [preview.rs](host/preview.rs) and [label.inui](host/label.inui) into `src-tauri/src/`. Declare
   `mod preview;` alongside the app builder. Supply a readable TrueType font
   at `src-tauri/assets/preview.ttf`. Register the state and command on the
   existing builder, keeping other commands in the same `generate_handler!`:

   ```rust
   tauri::Builder::default()
       .manage(preview::PreviewFont(include_bytes!("../assets/preview.ttf").to_vec()))
       .invoke_handler(tauri::generate_handler![preview::inuit_preview])
       .run(tauri::generate_context!())
       .expect("run app");
   ```

3. Copy [preview.js](host/preview.js) beside the frontend entry module.
   After mounting `<canvas id="preview" width="320" height="80"></canvas>`, run:

   ```js
   import { invoke } from '@tauri-apps/api/core';
   import { drawPreview } from './preview.js';

   await drawPreview(invoke, document.querySelector('#preview'), 'Inuit preview');
   ```

The command accepts up to 32 Unicode scalar values. Longer labels reject
the promise with `label exceeds 32 characters`. The limit bounds input,
not the width of the text. Each call rebuilds the frame for a single
snapshot. Keep the template, viewport, font and any resource paths under
Rust control. Expose only the data fields the command validates.

## Check the result

From Inuit's root, `cargo test --manifest-path bindings/tauri/Cargo.toml`
checks two templates, context changes, scaling and invalid sizes without Tauri.
To check IPC separately, run the host app. The label should appear in white
on dark green. Try an empty string to clear the text and `'x'.repeat(33)`
to check the rejection. The frontend needs `createImageBitmap` and canvas 2D.
