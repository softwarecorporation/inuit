# Inuit

Inuit renders `.inui` screens in a native window or to a PNG. It lays out text
and controls, handles input, and draws the same scene with Metal, Vulkan, or
a software renderer.

An `.inui` file uses Crepus syntax. You can also pass a `.crepus` file directly.
The CLI evaluates [scoped declarations](examples/template-expressions/) with
the supplied context for display-only screens.
The [live reader](docs/screens.md#live-declarations) can instead reuse a screen
with scalar declarations as its data changes.
The [React reader](docs/screens.md#react-input) renders a subset of `.jsx`
without running JavaScript. [Groups](examples/react/groups.jsx) shows how
to combine prop spreads with `React.Fragment` without adding a layout box.
Use [adaptive classes](docs/screens.md#adaptive-classes) such as `sm:flex-row`
and `dark:bg-black` to change a screen without replacing its controls.
Use [match arms](docs/screens.md#match-a-live-value) to switch content when a field changes.
In Rust, `ScreenFrames::new_with_handlers` checks [declared clicks and field edits](docs/design/logic.md#a-tap-calls-a-declared-function) before the first frame.
The [companion screen](examples/companion/CompanionScreen.inui) gets its title
and rows from a [JSON context](examples/companion/context.json).

## Run the companion

From the repository root, use stable Rust and Cargo. On macOS, install Xcode.
This command builds the CLI and opens a window on macOS, Linux, or Windows:

```sh
cargo run -p inuit --bin inuit -- window examples/companion/CompanionScreen.inui \
  --context examples/companion/context.json --font examples/fonts/Geist-Regular.ttf
```

Click **Ridge map** to print a `choose:1` event in the terminal.
Rust hosts can [bind clicks to declared functions](docs/design/logic.md#a-tap-calls-a-declared-function)
on the same `ScreenFrames` instead of reading event lines.

On Linux, Wayland and X11 use [software drawing](docs/design/linux-display.md)
when the only Vulkan compute device is a CPU driver such as Lavapipe.
On x86-64 GNU/Linux you can [opt into GLES 3.1](docs/design/linux-display.md#desktop-gles).
With XKB, X11 follows up to four keyboard layouts, including Shift and AltGr.

## Replay a tap without a window

```sh
cargo run -p inuit --bin inuit -- render examples/companion/CompanionScreen.inui \
  --context examples/companion/context.json --font examples/fonts/Geist-Regular.ttf \
  --snap companion.png --tree companion.json --script examples/companion/tap-items-1.json
```

Open `companion.png` to see the screen or `companion.json` to inspect the
element tree. The [tap script](examples/companion/tap-items-1.json) selects
the same row and prints:

```json
{"event":"choose:1","key":"items[1]","path":"screen/#0/#0/items[1]","type":"event"}
```

In a live list, replacing a keyed row while the pointer is down cancels
the press, even if the new row has the same event at the same position.

On the host and in the freestanding guest, Inauguration computes the
[space inside each stack](inaug/layout/layout.in) and chooses which
[rounded corners](inaug/scene/viewport.in) clip its children.
Inauguration [decodes embedded Base64 pictures](inaug/image/base64.in) into
caller-owned storage. On supported Mac and GNU/Linux builds, [Inauguration](inaug/image/snapshot.in)
validates incoming PNG chunks and encodes the same pixel rows that the
freestanding renderer produces.

## Bindings and examples

- [Python](bindings/python/) calls the host library in process. [Electron](bindings/electron/) runs the CLI for each snapshot. Both replay scripted input without keeping a live session.
- [Tauri](bindings/tauri/) renders a trusted `.inui` template and JSON data to a PNG at the requested scale. The app owns the WebView and handles input.
- [Rune](bindings/rune/) supports a subset of Rust view builders, named scenes, press handlers, text and navigation keys, and Shift. Pointer-down, Tab and Shift+Tab move focus between `.focusable(true)` targets. When siblings reorder, focus follows a uniquely keyed target. Without a key, focus stays at the same sibling position. `.on_key_preview(...)` runs from the root to the focused target, then `.on_key(...)` bubbles back. Either handler can stop navigation, activation and app fallback. A plain `.focus_group()` gives its children one Tab stop. Arrow keys wrap within the group. Navigation repeats follow focus. `tx.key_repeat()` identifies repeats on macOS, Windows, Wayland and X11 with detectable repeat. `--theme light` and `--theme dark` select the appearance. Windows do not follow OS theme changes automatically.
  The adapter supports desktop windows on Linux, macOS and Windows, plus headless scripts and snapshots. It has no mobile, web or embedded host.
  [Layout motion](bindings/rune/README.md#moving-controls) follows live controls as they move or resize. A returning control starts at its destination. Unlike the pinned Rune runtime, Inuit cancels a held press if the control disappears for even one frame, so a replacement with the same key needs a fresh press.
- [React Native](bindings/react-native/) accepts a resolved `View` and `Text` tree without running React. [Native UI](bindings/native-ui/) translates a subset of `.native` views without running app logic.
- [GPUI](bindings/gpui/) supports a Rust source subset for one window or a single PNG. It rounds child offsets in device pixels before drawing and hit testing. A press or tap focuses the nearest tracked or indexed focusable div. If the button moves away before release, it keeps focus without firing a click. `capture_key_down` runs from the root to the focused div, then `on_key_down` bubbles back. A listener can stop either phase. To handle Tab and Shift+Tab, call `window.focus_next()` and `window.focus_prev()` over `tab_index` order, including nested `tab_group()` paths. As in GPUI 0.2.2, Wayland marks timer repeats with `is_held: true` and X11 leaves it false. Click and key listeners can call `cx.notify()` to refresh text, listeners, styles and children.
  Clickable divs keep their background color while pressed. Native Inuit buttons retain their default press feedback.
  Enable `gpui-wrap` to fit plain left-to-right labels like GPUI 0.2.2 on Linux. Pairs such as `->` stay separate. Clamped labels keep Inuit's usual ligatures. Inuit keeps combining marks with their base and treats CRLF as a single break.
- [Inauguration](bindings/inauguration/) runs the [counter](examples/window/), [studio booking](examples/studio/) and [trail list](examples/trails/) in native windows or renders PNGs on x86-64 GNU/Linux. Each app keeps layout in `.inui` and state in `.in`. The trail list also [declares actions by name](examples/trails/declared.in).

On macOS, plain Escape quits a standalone window by default. Rune and GPUI
reserve it for keyboard input while the app or view has key handlers.

## Compare Crepus templates

`cargo test --locked -p inuit --test crepus_corpus` compares the `.crepus`
examples with native View IR. To include the upstream fixtures, point
`CREPUS_ROOT` at a clean Crepuscularity v0.16.5 checkout and append
`-- --include-ignored`. Both sides use an empty context. The test uses the
Crepus evaluator to select visible branches and verify that loops have no
rows and skips hidden subtrees. After checking structure, it resolves both
trees with Inuit's View IR reader at 320 points and 1× and compares node
styles, alignment and inline runs. This checks the two lowering paths, not
pixel parity with another renderer. The [expected
results](crates/inuit/tests/crepus_corpus.txt) distinguish matching trees
from the first different node or a refusal before a tree exists.

Inuit lays out a button's authored children as a row starting at the leading
edge unless the template sets `justify-*`. Native View IR reduces the same
text to a centered label. The comparison records this difference even when
the button fits its text exactly. Each row records the node path and the
native and Inuit alignment values, in that order.

The Ruby `interactive.crepus` fixture uses `label=` instead. Centering the
generated label box leaves a separate limitation: the text inside it starts
at the leading edge rather than centering as native label text does.

Three [component examples](examples/includes/components/) intentionally differ
from native View IR. Keep these differences visible in the comparison:

| Template | Inuit | Native View IR |
|---|---|---|
| `plot-sign.crepus` | [Horizontal stacks](docs/screens.md#styling-controls-and-groups) place children in a row. | Defaults to a column. |
| `tags.crepus` | [A sibling component](docs/screens.md#bind-a-template-to-data) supplies the label. | Leaves the box empty. |
| `portrait.crepus` | [A quoted image path in braces](docs/screens.md#overlapping-controls) reads the current data. | Keeps the third path as literal text. |

## Documentation

- [Write a screen](docs/screens.md) or [browse the examples](examples/).
- [Draw two crossing 3D buttons](docs/screens.md#perspective-meshes) and pick the nearer one at each pixel.
- [Show caller-supplied pixels for a Crepus embed or island](docs/screens.md#offline-pictures-for-embeds) in a Rust snapshot.
- [Run General from Inauguration](examples/settings/README.md#run-general-from-inauguration) with a native settings model and tap handlers.
- [Use HTML, JSX, TSX, or Svelte](docs/design/frontends.md).
- [Register a custom path control](docs/design/inauguration.md#custom-path-controls) with caller-owned state.
- Embed Inuit with the [host C API](docs/design/hosted.md), [mobile libraries](docs/design/phones.md), or [freestanding guest API](docs/design/abi.md).
- Resolve a tap on a button or inline link in a guest with [`inuit_action_at`](docs/design/abi.md#tap-actions).
- Explore the [renderer architecture](docs/design/architecture.md), [Inauguration bindings](docs/design/inauguration.md), and [benchmarks](docs/benchmarks/renderers.md).

[ISC licence](LICENSE) · [Third-party licences](THIRD_PARTY.md) · [Font licences](examples/fonts/README.md)
