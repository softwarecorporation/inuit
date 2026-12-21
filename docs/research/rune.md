# Rune companion trial

Rover's companion screen runs in a Rune window on macOS from 196 lines of Rust,
and the same binary renders it headlessly to a PNG and an element tree in under
a second. A tap on a row prints one JSON line in the shape `apps/ios-companion/README.md`
describes. Rune was used as a reference for rendering ideas only; it was not built
for a phone and is not judged as a replacement.

## Measurements

| What | Value |
| --- | --- |
| Rune revision | `2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac` of `https://github.com/anomalyco/rune` (branch `dev`, committed 2026-12-21 19:49:27 +1100) |
| Toolchain | Rust 1.99.1, the version Rune pins. It was already installed; nothing was installed for this trial |
| App code | 196 lines of Rust (`companion/src/lib.rs` 193, `main.rs` 3), plus 21 lines of Cargo manifest |
| Same screen elsewhere | `CompanionScreen.crepus` 32 lines; generated SwiftUI 56 lines |
| Cold build | 50 dependency crates in 200 s of wall time, 6 jobs. The 51st, `rune-rand`, compiled in the next build |
| Warm build | App crate and link in 3.1 s |
| Debug binary | 184.6 MB |
| Build folder | `target/` 1.1 GB |
| Rune source held by Cargo | 641 MB in `~/.cargo/git`, copied from the local clone |
| Reference clone | `upstream/rune`, 655 MB |
| crates.io downloads | None. The 21 crates were already in Cargo's cache |
| Headless run | 0.88 s for 72 frames; 26 layout nodes, 377 glyphs, 384 draw records |
| Free disk | 67 GB at the start, 49 GB at the end. About 2.4 GB of that is this trial |

Other builds were running on the machine during the trial, with a load average
between 35 and 97 on 15 cores, so the cold build time is an upper bound. The
shared compiler cache served 2 compiles at most during the trial.

## Evidence

All paths are relative to this folder.

| File | Shows |
| --- | --- |
| `evidence/macos-window.png` | The screen in a real macOS window, before a tap |
| `evidence/macos-window-after-tap.png` | The same window after a tap on the second row |
| `evidence/headless-after-tap.png` | Headless render after a scripted tap, 780 by 1688 pixels |
| `evidence/headless-tree.json` | The element tree: 26 elements and the accessibility tree |
| `logs/build-macos-deps.log` | Cold build of the dependencies |
| `logs/build-macos-app.log` | Warm build of the app |
| `logs/headless.stdout` | The JSON line the tap printed |
| `logs/headless.stderr` | Rune's frame statistics |
| `logs/macos-window-script.log` | The JSON line printed in the real window |

The line the tap printed:

```json
{"action":{"args":{"name":"Check the forecast"},"label":"Remind me","on":"run_tool","tool":"add_reminder"},"id":"1b8b24e6-8947-497e-adda-87de86232fc5","type":"action"}
```

It has the same keys and the same sorted order as the README's example. The `id`
is lower case because it comes from Rune's UUID code; Swift writes upper case.

## What did not work

- `xcrun` failed at first. The shell pointed `SDKROOT` and `DEVELOPER_DIR` at an
  Xcode Beta that is no longer on the machine. The prefix from the brief fixed it.
- The first `cargo build` began downloading Rune's whole repository into Cargo's
  cache, a second copy of a repository already cloned. I stopped it, removed the
  partial 320 MB copy, and pointed Cargo at the local clone instead.
- The first compile of the app failed with five errors. Four were ordinary Rust
  mistakes in my code. The fifth came from adding a dependency while a build was
  running.
- The first headless render let the JSON line run past the right edge of its box.
  Rune wraps text at spaces and does not break inside a long word unless the text
  says `.wrap_anywhere()`. The element tree reported the fault in its `warnings`
  list before I saw it in the picture.
- My first version showed the row's `value` as its tag. The SwiftUI app shows the
  kind of action, so I changed it to match.
- `crepus inspect apps/companion-shared/CompanionScreen.crepus --mode ir` answers
  `component not found: CompanionScreen`.
- The window's traffic lights sit directly above the title. My view does not pad
  for the title bar.
- The window capture is at 1x, because the display is not Retina, so its text
  looks thinner than in the 2x headless picture.

## What was skipped

- The iOS simulator and the Android emulator, as the later scope asked.
- A click with the real mouse on the window. A system authorisation dialog named
  SecurityAgent covered the row, so no click was sent. Rune's `--window-script`
  replayed the same tap inside the real window instead.
- Release builds, the web target, Linux and Windows.
- A connection to Rover. The app prints each message and shows it. It sends
  nothing over the network.

## How Rune works

### Drawing

At the end of a frame every visible thing is one 128-byte record in a flat list.
A record holds a rectangle, four corner radii, a fill, a border, a few
parameters, texture coordinates, a clip rectangle and four words that describe a
soft edge. One shader draws all of them as instanced quads: rounded rectangles,
borders, shadows, gradients, images and glyphs. The list contains no pointers
and no window or GPU code, so the same data feeds two painters.

The GPU painter runs on wgpu, or on Rune's own Metal backend, which a Mac app
uses by default. The CPU painter fills a pixel buffer in tiles across threads and
mirrors the GPU shader function by function. Its job is the first frame, drawn
before a GPU device exists, and machines with no GPU. When a frame contains
something it cannot draw, such as a blur, it names that thing and refuses the
frame rather than approximating it.

A window that is at rest draws no frames. Colours animate in OKLab, and only the
changed part of a frame is redrawn.

### Text and layout

Text is laid out in two stages. Shaping turns characters into glyphs, then line
breaking decides where each line ends. Rune stores each result under a hash of
the text, its styles, the scale and the width. When only the width changes, it
repeats the second stage and reuses the first. Glyphs are rasterised into one
greyscale atlas, and on a Mac the smoothing is written to match Core Graphics.

Layout is a separate crate with no dependencies. It computes flex, grid and block
layout in 30,860 lines, keeps its data in arrays, and walks the tree with an
explicit stack so that a deep tree cannot overflow the call stack. Its rules
differ from a browser's in three ways that matter for a screen written in
web-like markup. Text stays on one line unless it is told to wrap. Items do not
shrink by default. A border takes no space.

### Element tree

A view is a plain function that returns a tree of builders: `col()`, `row()`,
`el()` and `text()`, each styled by method calls. A `.key("row-1")` call gives a
node an identity that survives rebuilds, and the tree dump shows paths such as
`screen/rows/row-1/#0`. The runtime flattens the tree into an array of retained
nodes, measures it, and applies only the measured result. Views run when state
changes and never just to animate, because springs and tracks advance on their
own between rebuilds.

The same tree is the source of accessibility. My five rows became buttons named
by their labels in the accessibility section of the tree dump, with no extra code.

### Input

A press handler is a closure that receives the app's state and changes it. Rune
queues these changes and runs them between frames, then rebuilds the view. Hover
and press effects update without a rebuild. Keys follow a written order of
thirteen steps, from the input method to the focused control to paging. Timed
and modal behaviour is written as state machines whose older replies are ignored
because each request carries a number.

### Headless

The same runtime and renderer draw offscreen on a clock that an agent controls.
`--snap` writes a PNG, `--tree` writes the elements with their rectangles, roles,
keys and focus plus a `warnings` list and the accessibility tree, and `--script`
replays taps and keys from a JSON file. A unit test gets the same control through
`Runtime`, which can find an element by key and press it. My run needed 0.88 s and
no window.

## Ideas worth thinking about for a renderer of Rover's own

1. Headless first. A screen that can render to a picture and a tree in under a
   second, with scripted input, lets an agent check its own work. The tree's
   `warnings` list found a layout fault that I had missed in the picture.
2. One flat list of draw records shared by a GPU painter and a CPU painter. The
   CPU painter gives Rover's panel a first frame before Metal is ready and lets
   tests compare pixels without a GPU. An explicit answer to "what needs the
   GPU" keeps the two painters honest.
3. A layout engine that stands alone and uses web-like rules: row, column, gap,
   padding, wrap. These map one to one onto the words a `.crepus` file uses.
4. Text layout in two stages, cached by a hash, so a width change does not
   reshape.
5. A retained tree with keys, where handlers change state and views run only on
   a change.
6. Roles and labels declared on the same node that draws, so accessibility comes
   from the screen itself.

Rune's size is the part not to copy. Its repository holds 4.7 million lines of
Rust in 96 crates, tests included, and the top crate alone holds 1.1 million. A
screen like the companion needs a small fraction of that: 26 layout nodes and
384 draw records.

## A `.crepus` screen in Rune

Rune does not read a template or HTML to build a screen. It builds element trees
from Rust code, or from a sandboxed JavaScript `render(view)` function in a
plugin. The markup it reads is document content such as markdown, and HTML is
read only as styled text inside a text field.

A screen written in `.crepus` therefore reaches a Rune window by one of two roads:

- A new target in Crepuscularity that compiles the template into Rune's builder
  code. This is how GPUI does it today: `crepuscularity_gpui::view_file!("assets/settings.crepus")`
  in `src/settings_window.rs`. The template stays the one source for SwiftUI,
  Compose and the desktop.
- Hand-written Rust views, which is what this trial did. It took 193 lines for a
  32-line template, and every change to the template then has to be copied by
  hand into Rust.

## Inuit

Inuit has its own repository, `softwarecorporation/inuit`, and reads `.inui`
files, which use the Crepus format. The owner chose that on 2026-12-21, after an
earlier idea of placing it under Inauguration's `apps/`. Rover and Space are its
consumers, and Space runs it in a guest that has no operating system and no GPU.
I did not create it and did not edit Inauguration. When this was written, the
repository held a README, agent guidance and a copy of this report, and no code.

### What to borrow from Rune

- The renderer: a flat list of plain draw records, one shader, and a CPU painter
  that consumes the same list.
- The text and layout stack: two-stage text layout with a hash cache, and a
  layout engine that has no dependencies.
- The element tree: builder functions, keys for identity, and a measured tree as
  the only input the runtime accepts.
- The headless mode: picture, tree and scripted input on a virtual clock,
  available in every debug build.

### Crates that could be used directly

Rune's own crates are MIT, © 2026 Anomaly, and live in one repository with no
releases, so they come from a pinned git revision. The smallest ones carry
little of Rune with them.

| Crate | Role | Size and dependencies | License |
| --- | --- | --- | --- |
| `rune-layout` | Flex, grid and block layout | 30,860 lines, no dependencies | MIT |
| `rune-justify` | Line breaking for text | 1,943 lines, no dependencies | MIT |
| `rune-json` | JSON reading and writing | 6,339 lines, no dependencies | MIT |
| `rune-rand` | Random numbers and UUID v4 | 983 lines, no dependencies | MIT |
| `rune-motion` | Springs and tweens | 33,827 lines, needs `rune-alloc` and `serde` | MIT |
| `rune-core` | Colour, tokens, state machines, tasks | 50,594 lines, needs three Rune crates | MIT |
| `rune-paint` | The 128-byte draw record | 9,538 lines, needs `bytemuck` and two Rune crates | MIT |
| `rune-cpu-boot` | CPU painter | 30,149 lines, needs five Rune crates | MIT |
| `rune-text` | Shaping and glyph rasterising | 208,179 lines, needs twelve Rune crates | MIT |
| `rune-gpu` | GPU backends | 136,340 lines | MIT |

Two of these need care. `rune-cpu-boot` and `rune-paint` were written to match
Rune's shaders and renderer, so they fit a new renderer only with changes.
`rune-layout` carries type names and comments that refer to Taffy, the layout
engine Rune used before it wrote its own.

Crates from crates.io that the build already uses:

| Crate | Role | License |
| --- | --- | --- |
| `bytemuck` | Casting between plain data types | Zlib OR Apache-2.0 OR MIT |
| `raw-window-handle` | Passing a window to a GPU library | MIT OR Apache-2.0 OR Zlib |
| `libc` | System calls | MIT OR Apache-2.0 |
| `proc-macro2`, `quote`, `syn` | Support for procedural macros | MIT OR Apache-2.0 |
| `futures-core`, `futures-util` | Futures | MIT OR Apache-2.0 |

Established crates for the same roles that Rune does not use. I read these
license strings from crates.io on 2026-12-21.

| Crate | Role | Version | License |
| --- | --- | --- | --- |
| `taffy` | Flex and grid layout | 0.17.0 | MIT |
| `parley` | Text layout | 0.14.0 | Apache-2.0 OR MIT |
| `skrifa` | Reading font outlines | 0.50.0 | MIT OR Apache-2.0 |
| `harfrust` | Shaping | 0.16.2 | MIT |
| `wgpu` | GPU drawing | 31.0.1 | MIT OR Apache-2.0 |
| `winit` | Windows and input | 0.31.0-beta.5 | Apache-2.0 |
| `accesskit` | Accessibility | 0.25.2 | MIT OR Apache-2.0 |
| `metal` | Metal from Rust | 0.33.0 | MIT OR Apache-2.0 |

All of these licenses are permissive. None requires code that links them to be
published.

### Building without an operating system

Space needs Inuit's layout, scene and software drawing to build with `alloc`
only and without a GPU. I read Rune's crates at the pinned revision for that.

| Crate | Standard library today | What a port would touch |
| --- | --- | --- |
| `rune-alloc` | Not used. `no_std` with `alloc` | Nothing |
| `rune-json` | Not used. `no_std` with `alloc` | Nothing |
| `rune-layout` | Used | `Rc`, `HashSet`, `OnceLock`, atomics and `panic`, in a handful of places |
| `rune-justify` | Used in two calls, both in a timing routine | A clock and `black_box` |
| `rune-rand` | Used in one place | One conversion to `io::Error` |
| `rune-motion` | Used in 11 files | Many places |
| `rune-paint` | Used in 10 files | Many places |
| `rune-core` | Used in 74 files | Many places |

I did not try any of these ports. `procwatch`, which several Rune crates depend
on, watches a host process and is not for a guest.

### Fixture

The `fixture/` folder beside this report holds the companion screen as a
fixture: its input, the layout of 26 elements before and after a tap, the JSON
line the tap sends, and two reference pictures. `fixture/README.md` says what
any renderer can check and what belongs to Rune. The folder stays in Rover, and
Inuit decides whether to import it. Its two input files are copies from Rover's
`apps/companion-shared/`; Rune produced the rest at the pinned revision.

### A first milestone

Draw the companion screen on macOS from `CompanionScreen.crepus` and
`rover-screen.jsonl`, in a window and headlessly.

The renderer needs seven kinds of node: column, row, text, box, spacer, scroll
and button. It needs row and column layout with a gap and padding, text in the
system font that can wrap and can break inside a long word, rounded boxes with a
fill and a border, hit testing, and one event: a press that hands a string to
the app. It needs three commands: `--snap` for a picture, `--tree` for the
element tree, and `--script` for scripted taps.

The milestone is done when:

- The picture shows the title, the subtitle and five rows, each with a label and
  the kind of action as its tag.
- A scripted tap on the second row prints the same JSON line as the SwiftUI app,
  apart from a new `id`.
- The tree has no warnings, and the long JSON line stays inside its box.
- A CPU painter alone draws the same picture, with no GPU.

For comparison, the Rune version needed 196 lines of app code and drew the
screen as 26 layout nodes and 384 draw records.

### How `.crepus` would target it

A `.crepus` file names elements by indentation and styles them with short class
names: `span text-xl font-semibold`, `hstack gap-3`, `list inset`. It binds text
with `"{title}"`, repeats with `for item in {items}`, and attaches an event with
`@click="choose:{item.id}"`. Every one of these is a node kind, a list of flat
properties, a piece of text or an event string.

The seam that keeps the two projects apart is a plain description of a tree that
Inuit defines: a node kind, a property list, text, children and event names.
Crepuscularity gets a new target that lowers its intermediate form into that
description, the same seam that `view_file!` opens for GPUI today. Nothing in
Inuit reads `.crepus`, and nothing in Crepuscularity knows how Inuit draws.

Until that target exists, the first milestone can build the tree by hand or from
a small fixture in that description. A web view, which the human also asked for
under "web code must render as if it were native", does not fit a property
list. It needs a place in the tree where the platform draws, which is a later
step.
