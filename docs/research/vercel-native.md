# Native UI and the Native SDK from Vercel Labs: a renderer study

`vercel-labs/native` is the Native SDK, a toolkit from Vercel Labs for building
desktop applications with TypeScript and a markup language it calls Native
markup (`.native` files, documented as "Native UI"). The toolkit is written in
Zig. It compiles an app into a native executable that draws its own interface
into an operating-system window, with no browser and no JavaScript engine at
run time ([`README.md` L10](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/README.md#L10),
[`introduction.mdx` L5-L7](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/introduction.mdx#L5-L7)).
React is not an input to this renderer. A React, Vue, Svelte or Next.js app can
run inside a WebView that the toolkit places in a window
([`frontend.mdx` L5-L7](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/frontend.mdx#L5-L7)).

## Facts

| Item | Value | Source |
| --- | --- | --- |
| Repository and revision | `https://github.com/vercel-labs/native`, branch `main`, read at `4d47c2cfcd256e7835a31342058cb321d5c75217`, committed 2026-11-09 18:32:09 UTC | `git log -1` in the clone |
| License | Apache License 2.0. `LICENSE` begins "Apache License Version 2.0, January 2004"; `package.json` has `"license": "Apache-2.0"` | [`LICENSE` L1-L3](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/LICENSE#L1-L3), [`package.json`](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/packages/native-sdk/package.json) |
| Latest version | 0.11.1, published as `@native-sdk/cli` and as GitHub release `v0.11.1` on 2026-11-09 | [`package.json` L2-L3](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/packages/native-sdk/package.json#L2-L3), GitHub releases API |
| Toolchain | No Rust. Zig 0.16.0 or later, scriptc 0.3.2 to compile TypeScript to native code, and Node.js 24 for the CLI. No Zig package dependencies | [`build.zig.zon` L5](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/build.zig.zon#L5), [L13](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/build.zig.zon#L13), [`package.json`](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/packages/native-sdk/package.json) |
| Vendored code | SQLite 3.53.4 (public domain) and the WebView2 SDK 1.0.2903.40 header and loader (BSD-style license). CEF is downloaded at install time, not kept in git | [`third_party/sqlite/README.md`](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/third_party/sqlite/README.md), [`third_party/webview2/README.md`](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/third_party/webview2/README.md), [`third_party/cef/README.md`](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/third_party/cef/README.md) |
| Size | 494 Zig files with 383,431 lines under `src/`; 107 test files hold 133,758 of them. `src/primitives/canvas` holds 140,464 lines. Platform hosts hold 42,252 lines of C, Objective-C and C++ (tests excluded). The clone is 74 MB | Measured in the clone with `find` and `wc` |
| Age and activity | Repository created 2026-05-08. 44 versions in the changelog, from 0.1.0 to 0.11.1. Last commit on `main` 2026-11-09. The API reports a push on 2026-12-21, 7,895 stars, 337 forks, 262 open issues and 5 contributors | GitHub API, read 2026-12-21; [`CHANGELOG.md`](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/CHANGELOG.md) |
| Maturity | The README says "Native SDK is experimental". Desktop is "the mature surface"; iOS and Android are experimental and verified on a simulator and an emulator only | [`README.md` L12](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/README.md#L12), [`platform-support.mdx` L13](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/platform-support.mdx#L13) |

The project was called "zero-native" before a rename, and native rendering
became the default only in 0.4.0
([`CHANGELOG.md` L3](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/CHANGELOG.md#L3),
[L831](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/CHANGELOG.md#L831)).

## Drawing

A window is a tree of surfaces. The default app has one window with one
`gpu_surface` canvas that fills it, and the app loop renders the whole interface
into that canvas ([`native-surfaces.mdx` L5](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-surfaces.mdx#L5),
[L46-L61](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-surfaces.mdx#L46-L61)).
The other surface kinds are native chrome (platform views such as a toolbar),
native controls (platform buttons and text fields), OS services such as menus,
and a WebView ([`native-surfaces.mdx` L17-L43](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-surfaces.mdx#L17-L43)).
The documentation tells authors to use the built-in components, which are
"native-rendered through the retained canvas/GPU surface", for product UI
([`native-controls.mdx` L7](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-controls.mdx#L7)).
So the renderer is its own. It does not use platform views for product UI, does
not use React Native's Fabric, and does not use a web view.

The engine emits a display list. A `CanvasCommand` is one of 15 kinds: clip and
opacity push and pop, a transform, filled and stroked rectangles, rounded
rectangles, lines, filled and stroked paths, images, text, shadows and blur
([`commands.zig` L51-L67](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/commands.zig#L51-L67)).
A render plan folds the clip, opacity and transform into each command
([`render.zig` L91-L99](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/render.zig#L91-L99)),
and a frame pass carries the commands, batches, dirty bounds and cache actions
([`frame.zig` L92-L122](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/frame.zig#L92-L122)).
Every list has a fixed capacity, and a full list is an error such as
`DisplayListFull` ([`root.zig` L25-L65](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/root.zig#L25-L65)).
The packet sent to the hosts is a subset of the list with an `unsupported` kind
([`gpu.zig` L106-L122](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/gpu.zig#L106-L122)).
A frame event names the backend that drew it: `metal`, `direct2d` or `software`
([`platform-support.mdx` L153](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/platform-support.mdx#L153)).

| Platform | What draws the canvas | Source |
| --- | --- | --- |
| macOS | Metal presentation. Commands reach the host as a packet. An opaque, pixel-aligned solid rectangle becomes a flat Metal quad. Other commands are rasterised with CoreGraphics into a bitmap, uploaded as a texture and drawn as a textured quad, with a raster cache keyed by command. Text is measured with CoreText | [`appkit_host.m` L4559-L4760](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/macos/appkit_host.m#L4559-L4760), [L2613](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/macos/appkit_host.m#L2613) |
| Windows | Direct2D and DirectWrite draw the packet. An unrepresentable command, a transparent layered window or a missing GPU device falls back to the CPU reference renderer and a GDI blit | [`gpu_surface_renderer.cpp` L1-L25](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/windows/gpu_surface_renderer.cpp#L1-L25), [`platform-support.mdx` L456](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/platform-support.mdx#L456) |
| Linux | The CPU reference renderer draws every frame into an RGBA8 buffer, which is converted to ARGB32 and blitted with cairo | [`gtk_host.c` L1279-L1308](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/linux/gtk_host.c#L1279-L1308), [`gtk_pixels.h` L1-L10](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/linux/gtk_pixels.h#L1-L10) |
| iOS | The CPU reference renderer draws the pixels. The host reads them over the C ABI and presents them through a `CAMetalLayer` as one textured quad | [`uikit_host.m` L2261-L2294](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/ios/uikit_host.m#L2261-L2294) |
| Android | The CPU reference renderer draws the pixels. The host copies them into the surface's window buffer | [`android_host.c` L314](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/android/android_host.c#L314) |

The CPU reference renderer is the path that every platform shares. It is the
"deterministic CPU reference renderer", and it draws screenshots, golden tests
and software presents ([`platform-support.mdx` L154](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/platform-support.mdx#L154)).
A `ReferenceRenderSurface` takes a pixel buffer and a scratch buffer from the
caller and renders one frame pass into them
([`reference.zig` L117-L135](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/reference.zig#L117-L135)).
Its vector core is written to be deterministic across platforms: it uses only
`+ - * /` and `@sqrt`, fills paths with an anti-aliased scanline that takes four
vertical subsamples per pixel row, converts strokes to outlines before filling,
and allocates nothing, using fixed-capacity buffers on the caller's stack
([`vector.zig` L1-L23](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/vector.zig#L1-L23)).

## Text and layout

The SDK has its own TrueType pipeline. The parser reads the `glyf`, `loca`,
`cmap` (format 4) and `hmtx` tables and turns glyph outlines into path verbs.
It has no hinting, no kerning, no shaping and no CFF, so an OpenType `.otf`
file is rejected ([`font_ttf.zig` L1-L24](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/font_ttf.zig#L1-L24),
[`fonts.mdx` L48](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/fonts.mdx#L48)).
Two faces are bundled, Geist Regular and Geist Mono, with Latin-script
coverage ([`fonts.mdx` L5](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/fonts.mdx#L5)).
An app can register at most 8 more faces of 24 MiB, with 1024 points and 128
contours per glyph
([`fonts.mdx` L62-L66](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/fonts.mdx#L62-L66)).

Text measurement is injected. A `TextMeasureProvider` carries a context pointer
and three function pointers: the width of a run, batched per-cluster advances,
and the ink bounds of a line. Without a provider, every consumer falls back to
a deterministic estimator, which keeps the reference renderer and golden tests
bit-identical ([`text_metrics.zig` L30-L49](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/text_metrics.zig#L30-L49)).
The hosts install their own measurement: CoreText on macOS and iOS,
DirectWrite on Windows and Android's `Paint`. On Linux and in the Windows
software fallback, layout charges the parsed face's own advances
([`fonts.mdx` L77](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/fonts.mdx#L77)).
Text width can therefore differ between hosts, so golden comparisons need the
same runner image ([`platform-support.mdx` L161](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/platform-support.mdx#L161)).

Text in markup has a line policy and an overflow policy. `wrap="true"` wraps
and reserves the measured height, and a single line ends with an ellipsis by
default or is clipped. A `<text>` element can hold `<span>` children with
weight, monospace, italic, scale, underline and colour
([`native-ui.mdx` L262](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L262),
[L767-L779](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L767-L779)).

Layout is a flex system: `row` and `column` are flex containers, `stack`,
`panel` and `card` overlay their children, and there are scroll views, lists,
grids and tables ([`native-ui.mdx` L56-L77](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L56-L77)).
The sizing attributes are `gap`, `padding`, `grow`, `width`, `height`,
`min-width`, `max-width`, `main`, `cross` and `columns`
([`native-ui.mdx` L260](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L260)).
Rows and columns never wrap their children
([`ui.zig` L107](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/ui.zig#L107)).

Styling uses design tokens. A colour or radius attribute in markup must name a
token, and a wrong name is a check or compile error. There are 28 colour names
and five radius names, and two theme packs, `house` (the default) and `geist`.
By default the theme follows the system's light or dark setting, high contrast
and reduced motion, and re-themes when the user changes it
([`native-ui.mdx` L274-L286](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L274-L286)).
Raw colours and per-state styles exist only in the Zig builder.

## Element tree

The runtime keeps a retained tree of widgets. `WidgetKind` has 63 kinds, from
`row` and `text` to `chart`, `tree`, `split` and `combobox`
([`widgets.zig` L41-L166](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/widgets.zig#L41-L166)).
Two authoring paths build the same tree: a Zig builder, `canvas.Ui(Msg)`, and
Native markup. The builder derives each widget's id from its parent's id, its
kind and its key, so ids survive rebuilds and keyed reorders
([`ui.zig` L1-L20](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/ui.zig#L1-L20)).

Native markup is XML-like. `{draft}` is a binding to the model, `on-press="add"`
names a message, and `on-toggle="toggle:{t.id}"` names a message with a payload:

```html
<column gap="12" padding="16">
  <row gap="8" cross="center">
    <text-field text="{draft}" on-input="draft_edit" on-submit="add" grow="1" />
    <button variant="primary" on-press="add">Add task</button>
  </row>
</column>
```

Source: [`native-ui.mdx` L22-L40](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L22-L40),
shortened. The grammar also has `<for each key as>`, `<if test>`, `<else>`,
templates with `<use>` and `<import>` ([`native-ui.mdx` L290-L330](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L290-L330)).

Markup has two engines that share one grammar. An interpreter builds the tree
at run time and serves development and hot reload. A compile-time engine parses
the file while the app compiles and emits a `build` function with the same
output, reporting an invalid view with a line and column
([`ui_markup_compiled.zig` L1-L10](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/ui_markup_compiled.zig#L1-L10)).
In a TypeScript app, scriptc, an external TypeScript-to-native compiler,
compiles markup and bindings to native code
([`typescript/index.mdx` L23-L27](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/typescript/index.mdx#L23-L27)),
and `native check` verifies every binding, loop iterable, key field and message
against the model
([`native-ui.mdx` L933-L941](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L933-L941)).

The same tree is the accessibility tree. Every interactive element needs an
accessible name from its text, its `text` attribute or its `label`, and an
unnamed control is a validation error
([`native-ui.mdx` L917-L923](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/native-ui.mdx#L917-L923)).
A `WidgetAccessibilityNode` holds an id, a parent id, one of 21 roles besides
`none`, a label, a text value, a selection, a numeric value, bounds and state
and action flags
([`types.zig` L2501-L2578](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/types.zig#L2501-L2578)),
and a snapshot carries at most 64 nodes per view
([`types.zig` L307](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/types.zig#L307)).
On macOS the host publishes one `NSAccessibilityElement` per widget and keeps
the elements keyed by widget id between frames
([`appkit_host.m` L488-L499](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/macos/appkit_host.m#L488-L499)).

## Input

Each platform host turns operating-system events into engine events. A pointer
event has a phase (`hover`, `down`, `move`, `up`, `cancel` or `wheel`), a point,
a delta, a click count, a pointer id, a button and modifier flags
([`events.zig` L45-L85](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/events.zig#L45-L85)).
A keyboard event has a phase (`key_down`, `key_up` or `text_input`), the focused
widget id, a key name and text
([`events.zig` L107-L147](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/events.zig#L107-L147)).
The runtime hit-tests the laid-out tree and dispatches a message. Event handlers
are typed message values, and `update` is the only place where state changes
([`ui.zig` L11-L13](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/ui.zig#L11-L13),
[`app-model.mdx` L7-L13](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/app-model.mdx#L7-L13)).

## Headless rendering

Apps test without a window server. `NullPlatform` is a headless platform stub
that records loaded sources and dispatched events and creates no windows
([`testing/index.mdx` L143-L152](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/testing/index.mdx#L143-L152)).
The layout engine runs without a window server, while OS windows and GPU
presentation still need live automation tests
([`testing/index.mdx` L5](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/testing/index.mdx#L5),
[L57](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/testing/index.mdx#L57)).

An automation server drives a running app through files in a directory. The
runtime writes `snapshot.txt`, `accessibility.txt`, `windows.txt` and
`screenshot-<view>.png`, and a screenshot of a canvas is rendered through the
CPU reference renderer
([`automation.mdx` L29-L68](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/automation.mdx#L29-L68)).
Commands include `widget-click`, `widget-drag`, `widget-wheel`, `widget-key`,
`widget-pinch`, `resize`, `assert` and `screenshot`
([`automation.mdx` L82-L165](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/automation.mdx#L82-L165)).
Session recording writes a journal of platform events and effect results, and
replay runs it without the network, processes or files
([`automation.mdx` L266-L270](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/automation.mdx#L266-L270)).

## Phones, embedded devices and no_std

iOS and Android run the same engine as the desktop, and the CPU reference
renderer draws every frame there; the hosts only copy or present the pixels.
The documentation states that GPU rendering on mobile is "a later phase"
([`platform-support.mdx` L153](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/platform-support.mdx#L153),
[L388](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/docs/content/docs/platform-support.mdx#L388)).
This path has been verified on a simulator and an emulator, not on devices.

The engine reaches a host through a C ABI named `native_sdk_app_*`, which covers
lifecycle, viewport, frame pumping, RGBA pixel readback, touch, text and IME
input, focus state and accessibility semantics
([`native_sdk_app.h` L1-L7](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/ios/native_sdk_app.h#L1-L7)).

Nothing in this repository runs without an operating system: every presenter
uses a platform framework, and `NullPlatform` needs no window server but still
runs in a hosted process. The code is Zig, which has no `no_std` split like
Rust's, so the question for Inuit is what the drawing code takes from Zig's
standard library.

| File | What it takes from Zig's `std` | Allocation |
| --- | --- | --- |
| `reference.zig` (CPU renderer, 1,753 lines) | `std.math` (clamp, mul, isFinite, pow), `std.unicode`, `std.mem.asBytes`, `std.hash.Wyhash`, `std.debug.assert` | None. The caller supplies the pixel and scratch buffers |
| `vector.zig` (path and glyph rasteriser, 1,070 lines) | `std.math.isFinite`, `std.math.clamp`, `std.math.pi` | None. Fixed-capacity buffers on the stack |
| `font_ttf.zig` (TrueType parser) | `std.mem.eql`, `std.fmt.comptimePrint` | None found |
| `widget_layout.zig` (layout, 3,310 lines) and the markup engines | The full library | Yes. 76 of the 154 non-test files under `src/primitives/canvas` reference an allocator |

Sources: [`reference.zig`](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/reference.zig),
[`vector.zig` L1-L6](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/vector.zig#L1-L6),
[`font_ttf.zig`](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/font_ttf.zig).
The counts come from `rg` in the clone. Only two files under the canvas core
touch the operating system, and both are tooling entry points that emit a
model contract ([`root.zig` L616](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/root.zig#L616),
[`ui_markup_contract.zig` L1950](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/primitives/canvas/ui_markup_contract.zig#L1950)).

## What Inuit should borrow

- One display list that feeds a GPU presenter and a CPU renderer, with an
  explicit `unsupported` kind and a fall back to the CPU path.
- A CPU renderer that writes into caller-supplied buffers and allocates
  nothing, with a raster core that needs only arithmetic and `sqrt`.
- An injected text measurement seam with a deterministic fallback. A host with a
  text API can install it; a guest without one keeps the estimator.
- A plain accessibility snapshot built from the same tree that draws. It serves
  the OS accessibility API, the automation files and the agent at once.
- Headless tests by default, a null platform, screenshots through the CPU
  renderer and a recorded session that replays without side effects.
- Validation as an error. An unnamed control, a misspelled token or a binding
  that does not exist stops the build and names the line.

## What Inuit should avoid

- The size: 383,431 lines of Zig, 140,464 of them in the canvas core. Inuit's
  core has to build inside a guest with no operating system, so it cannot carry
  a layout, markup, terminal, markdown and chart stack of this size.
- Two engines for one markup language, an interpreter and a compile-time
  compiler. Inuit would do better to read one intermediate form.
- Layout that depends on the host's text measurement. Widths differ between
  platforms, and golden tests need the same runner image. The same scene must
  have the same layout on every Inuit consumer.
- A text pipeline with no shaping, kerning or hinting. It serves the bundled
  Latin faces, and the estimator measures every line where no provider exists.
- Platform-native controls and WebViews composed into the same window. That
  composition needs an operating system, and Space has none.

## Not verified

- I did not build or run Native SDK, and I looked at no screenshot. Every
  statement about pixels comes from the source and the documentation.
- The macOS host has a "GPU composite mode" behind the environment variable
  `NATIVE_SDK_GPU_COMPOSITE` ([`appkit_host.m` L641-L660](https://github.com/vercel-labs/native/blob/4d47c2cfcd256e7835a31342058cb321d5c75217/src/platform/macos/appkit_host.m#L641-L660)).
  I read the composite function but did not determine which path a default
  build takes for each command kind.
- The GitHub API lists 5 contributors, counting commit authors on the default
  branch only. It reports a push on 2026-12-21 while the last commit on `main`
  is from 2026-11-09; I did not find which branch was pushed.
- npm download counts for `@native-sdk/cli` were not read.

## Sources

All paths are in `vercel-labs/native` at `4d47c2cfcd256e7835a31342058cb321d5c75217`, read 2026-12-21.

- Root files: `README.md`, `AGENTS.md`, `CHANGELOG.md`, `LICENSE`, `build.zig.zon`, `packages/native-sdk/package.json`, `third_party/sqlite/README.md`, `third_party/webview2/README.md`, `third_party/cef/README.md`.
- Documentation: `docs/content/docs/introduction.mdx`, `platform-support.mdx`, `frontend.mdx`, `web-engines.mdx`, `native-ui.mdx`, `native-controls.mdx`, `native-surfaces.mdx`, `fonts.mdx`, `automation.mdx`, `testing/index.mdx`, `app-model.mdx`, `embed.mdx`, `typescript/index.mdx`.
- Canvas core: `src/primitives/canvas/root.zig`, `commands.zig`, `render.zig`, `frame.zig`, `gpu.zig`, `reference.zig`, `vector.zig`, `font_ttf.zig`, `text_metrics.zig`, `text_layout.zig`, `text_atlas.zig`, `ui.zig`, `widgets.zig`, `widget_layout.zig`, `events.zig`, `ui_markup_compiled.zig`, `ui_markup_view.zig`, `ui_markup_contract.zig`.
- Platform and runtime: `src/platform/types.zig`, `null_platform.zig`, `macos/appkit_host.m`, `macos/appkit_host.h`, `windows/gpu_surface_renderer.cpp`, `linux/gtk_host.c`, `linux/gtk_pixels.h`, `ios/uikit_host.m`, `ios/native_sdk_app.h`, `android/android_host.c`, `src/runtime/flow.zig`, `src/embed/host.zig`.
- https://api.github.com/repos/vercel-labs/native (also `/releases`, `/contributors` and `/commits`), read 2026-12-21.
- https://native-sdk.dev/docs/platform-support (live page, last updated 2026-10-16; its text matches the repository's `platform-support.mdx`), read 2026-12-21.
