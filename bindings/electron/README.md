# Inuit snapshots for Electron

Call `render` in the Electron main process. Each call starts `inuit render`
and returns an Electron `NativeImage`, the element and accessibility tree,
and the CLI's ordered JSON events. Inuit draws the pixels in software. Electron
still hosts the window. This adapter does not forward live input or retain state.

From a main script at the repository root:

```js
const { app, clipboard } = require('electron');
const { resolve } = require('node:path');
const { render } = require('./bindings/electron/index.cjs');

app.whenReady().then(async () => {
  const { image, tree, events } = await render('examples/companion/CompanionScreen.inui', {
    binary: resolve('target/debug/inuit'),
    font: 'examples/fonts/Geist-Regular.ttf',
    context: require('./examples/companion/context.json'),
    script: [{ key: 'items[1]', type: 'tap' }],
  });
  clipboard.writeImage(image);
  console.log(tree.elements.length, events[0].event); // choose:1
}).catch(console.error);
```

The default viewport is 390 × 844 points at scale 1. Set `width`, `height`
and `scale` to change it. An optional `script` uses the [CLI input format](../../examples/field/type-files.json).
Edits return the redrawn image and tree. A tap can emit an event without
changing either. The promise rejects on CLI errors.

Use trusted, app-owned inputs. Keep the executable (default `inuit` on PATH),
screen and font on disk outside ASAR. Relative paths use the working directory.
Do not expose arbitrary process options or paths to a renderer over IPC.

## Run the smoke test

With Bun and an existing Electron executable on PATH, run from the repository root:

```sh
cargo build --locked -p inuit --bin inuit -j 6
bun run electron bindings/electron/smoke.cjs
```

On Linux without a display, prefix the second command with `xvfb-run -a`.
The test uses the repository's synthetic fixtures, replays a tap and field
edits, and compares a hidden `BrowserWindow` capture with the Inuit bitmap.
Set `INUIT_CAPTURE` to a PNG output path to keep the capture. No package install
or network access is needed by the adapter.
