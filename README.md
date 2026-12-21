# Inuit

Inuit is a hardware-accelerated renderer for every platform, driven by `.inui` files.

## What it is

- **One file format.** `.inui` uses the Crepus format. A `.crepus` template
  renders unchanged, and React is an input, as it is in Crepuscularity.
- **A renderer of its own.** Inuit draws the screen itself on every platform:
  Linux, macOS, Windows, iOS, Android and embedded devices. Metal and Vulkan
  do the drawing where they exist, through the lowest layer each system offers.
  The processor alone draws where no graphics processor exists. Today the
  processor draws everywhere, Metal draws on macOS, and the optional Vulkan
  backend draws offscreen.
- **Separate from Crepuscularity.** Crepuscularity lowers a template; Inuit
  renders the result.

## Status

The first two milestones are reached. Rover's companion screen is drawn from an
`.inui` file to a picture and an element tree, and a scripted tap prints the
JSON line the iOS companion sends. Pictures are drawn from PNG and JPEG files,
and a C interface and a payload serve a guest with no operating system: Space
ran that payload in such a guest and drew all of its templates with it. A
guest can also have the scene of a screen described for a device of its own,
and can paint any list of records with the processor. The same screen shows in
a window on macOS, drawn with Metal, and a test compares that picture with the
picture of the processor, pixel by pixel. A field takes typing: in the window
a click on an input gives it the focus and what is typed shows with a caret,
through the system's own text input, so the input methods of Chinese and
Japanese work. A script can type into a field headlessly, and each change
prints a line.

Milestone 4, reaching phones, has begun. The same screen is drawn on a phone:
`inuit-ios` shows it in a view of a UIKit program, on iOS and Mac Catalyst, and
`inuit-android` on the surface of an Android program with Vulkan. Each has a
plain C interface, which [`docs/design/phones.md`](docs/design/phones.md)
describes. Rover's companion screen and pairing screen were drawn by Inuit in a
host app for Mac Catalyst, in Geist, and a click and real typing reached the app
as event lines. The Android library drew the same two screens in a host app on
the Android emulator, and a tap, the keys of its keyboard and a hardware
keyboard reached the app as event lines. Nothing has run on a phone or in a
simulator yet.

Milestone 3 is in progress. `inuit-gpu` with `--features vulkan` takes the
same records on Linux and Windows. Both targets have been cross-checked;
the [pixel tests](crates/inuit-gpu/tests/parity.rs) ran on macOS through
MoltenVK. Run `cargo test -p inuit-gpu --features vulkan --test parity`
with a Vulkan driver and loader. Outside macOS set `INUIT_TEST_FONT` to a
readable TrueType font. The command-line renderer still uses the processor
for headless output. [Linux display](docs/design/linux-display.md) describes
the remaining window and direct scanout work.
[The architecture](docs/design/architecture.md) lists the milestones in order
and says what is built.

## Design

Inuit is a line of small crates, and one shape passes through all of them.

![The path of a screen, from an .inui file to the screen](docs/design/pipeline.svg)

- **One list of records.** Everything visible becomes one drawing record of
  64 bytes, with numbers only and no pointer. A record is a rounded rectangle,
  a glyph copied from a page of masks, or a picture copied from a page of
  pixels. It also names the rectangle it is confined to.
- **Every backend draws the same list.** The processor's painter in
  `inuit-soft` and the Metal backend in `inuit-gpu` read the same records. The
  distance from a point to a rounded rectangle, and the coverage of a pixel,
  are one function each in the painter and the same two in the shader, so the
  pictures agree. A test compares them.
- **The lowest layer of each system.** Metal is called through bindings to
  the Metal framework, with no graphics library above it. If Xcode's Metal
  tools are available, the build embeds a compiled shader. Otherwise Metal
  compiles the same source when the renderer starts. The window on macOS
  is made with AppKit directly, with no window library between. Vulkan is
  next, and on Linux a frame will also reach a screen through the kernel's
  own calls.
- **Nothing is allocated behind the caller's back.** The five crates at the
  core build without the Rust standard library and work only in memory the
  caller lends them. A call that runs out of room says how much it needed.
  This is what lets the same renderer run in a guest with no operating system.
- **Several consumers, one scene.** Rover draws the records with Metal on a
  desktop and will draw them on its phones. Space draws them with the processor
  inside its guest, and can also hand them to a device of its own through the
  scene export.

## Benchmarks

Each stage of a frame was timed in a release build on the Mac of 2026-12-21.
The number is the shortest of at least 20 frames, which is the steadiest figure
on a machine that other projects were building on. The companion screen is
780 by 1688 pixels.

![Time of each stage of drawing the companion screen](docs/benchmarks/companion.svg)

![Time of each stage of drawing the keycap screen](docs/benchmarks/keycap.svg)

| Stage of the companion screen | Time | What it does |
| --- | --- | --- |
| lower | 130 µs | Turns the `.inui` file into View IR. A host does this with Crepuscularity's parser. A guest receives View IR. |
| read | 17 µs | Reads View IR with its context and resolves every binding. |
| layout | 259 µs | Gives every node a rectangle. |
| records | 970 µs | Writes the drawing records, and makes a mask for every glyph because the frame starts from empty working memory. |
| paint | 556 µs | Fills the pixels with the processor alone. |
| render | 1.90 ms | A whole frame of a guest: read, layout, records and paint. |
| frame | 263 µs | A whole frame on a host, where the glyph masks of the last frame are kept. |
| metal | 22 µs | The processor's part of a frame drawn with Metal: it gives the records to the graphics processor. |
| gpu | 0.3 ms | The wait for the graphics processor to finish, at most in these runs. A window does not wait, because it makes the next frame meanwhile. |

![How drawing the companion screen changed from one revision to the next](docs/benchmarks/improvement.svg)

**The painter of the processor was the slow part, and is no longer.** It took
11.0 of the 11.9 milliseconds a guest needed for one frame of the companion
screen, because it computed the coverage of every pixel of every rectangle,
even the opaque middle of one. It now fills that middle in whole spans and
leaves the per-pixel work to the edges. Painting fell from 11.0 milliseconds to
0.56, and a whole frame of a guest from 11.9 to 1.9.

**Keeping pages saved most of Metal's time.** The Metal backend used to make a
new texture for every page of glyph masks and every picture on each frame, and
to upload it again. A page now keeps its texture while its content does not
change. The processor's part of a Metal frame fell from 410 to 22 microseconds
for the companion screen, and from 367 to 14 for the keycap.

**An unchanged frame costs almost nothing.** A guest that keeps a cache between
frames, as [`guest-cache.md`](docs/design/guest-cache.md) describes, does not
read or lay out a screen again when its data has not changed: 33 microseconds
for the companion screen, against 1.9 milliseconds for a frame built from empty
memory. The program `crates/inuit-abi/examples/frame.rs` measures these.

**What is slow now.** Making a mask for every glyph is the largest part of a
frame built from empty memory, at 1.0 of its 1.9 milliseconds. The cache removes
it on later frames, and the next step is to lay out only the nodes that changed.

To measure again and add a revision to the history:

```sh
cargo run --release -p inuit --example bench --write docs/benchmarks
```

The program is `crates/inuit/examples/bench.rs`. It writes its numbers to
`docs/benchmarks/history.json` and draws the charts from them.

## What Inuit takes from other renderers

Inuit was designed after a study of twenty renderers and of five questions that
cross them: clipping to rounded corners, text input on every platform, putting a
frame on a screen, animation and memory in a guest. All of it is kept under
[`docs/research/`](docs/research/). The table names what each renderer gave to Inuit.
[The comparison](docs/design/comparison.md) has more on each.

| Renderer | What Inuit takes from it | Where it is in Inuit |
| --- | --- | --- |
| [Rune](docs/research/rune.md) | Every visible thing is one plain record in a flat list. One shader draws the list, and a painter on the processor reads the same list. | `inuit-scene`, `inuit-soft`, `inuit-gpu` |
| [GPUI](docs/research/gpui.md) | Each effect is a short formula evaluated for every pixel, the same on a graphics processor and on the processor. | `distance` and `coverage` in the painter, and the same two in the shader |
| [Halcyon](docs/research/halcyon.md) | The renderer reads only a list built on the processor, and the list holds no handle to a graphics processor. | `inuit_scene::build` |
| [Native SDK from Vercel Labs](docs/research/vercel-native.md) | A renderer on the processor that allocates nothing and draws into buffers the caller supplies. | `inuit_soft::paint` |
| [Clay](docs/research/clay.md) | A layout engine that works in one block of memory the caller supplies. | `Scratch` in `inuit-core` |
| [Masonry](docs/research/masonry.md) | Each node carries its role for a person who cannot see the screen. | `Role` on every node |
| [Vello](docs/research/vello-sparse-strips.md) | A twin of each stage that runs on the processor, so a test can compare the two pictures. | The parity test in `inuit-gpu` |
| [UI SDK from Vercel Labs](docs/research/vercel-ui.md) | One list of the live components, which a program reads to drive the page. | `tree_json`, and scripts of taps |
| [Vulkan and the kernel's display calls](docs/design/linux-display.md) | The same records drawn with Vulkan, and a design for a frame that reaches a screen through DRM and KMS. | `inuit-gpu` with the feature `vulkan`, and its module `kms` |

Inuit goes further than Halcyon, which has no painter on the processor to read
its list. Its record is 64 bytes, where Rune's is 128. And where Clay calls an
error handler when its memory runs out, Inuit says how much it needed, so the
caller can lend more and ask again.

The best parts not taken yet are these, in the order they matter:

1. **Draw again only what changed**, as Chromium's compositor does with its
   damage rectangles.
2. **Keep glyph masks and measured text from one frame to the next** inside a
   guest, as Rune, Taffy and Clay do.
3. **Compile shaders when Inuit is built**, as Impeller does, so that no frame
   waits for a shader compiler.
4. **Fill solid spans without computing a coverage for each pixel**, as Vello's
   processor painter does.
5. **Take the target value apart from the value on screen**, as Core Animation
   does, so that an animation keeps time when the program stalls.

## Build and run

The build was made with Rust 1.98.1 and 1.100.1 and, on macOS, Xcode. The edition is 2024.

```sh
cargo build
cargo test

# Rover's companion screen, drawn to a picture and an element tree
cargo run -p inuit-companion -- --snap companion.png --tree companion.json

# The same screen, with one tap on the second row replayed and the result drawn
cargo run -p inuit-companion -- --script examples/companion/tap-items-1.json \
  --after companion-after.png --after-tree companion-after.json

# Any View IR file or .inui file, with the context that binds it
cargo run -p inuit -- render screen.json --context context.json --snap screen.png

# A screen with a field, with typing replayed and the result drawn
cargo run -p inuit -- render examples/field/Search.inui --context examples/field/context.json \
  --script examples/field/type-files.json --after field-after.png --after-tree field-after.json

# The companion screen in a window on macOS, drawn with Metal. A click in the
# window prints the line a tap prints. A click on an input gives it the focus,
# and each change of its text prints a line. Escape closes the window.
cargo run -p inuit -- window examples/companion/CompanionScreen.inui \
  --context examples/companion/context.json

# Measure each stage of a frame
cargo run --release -p inuit --example bench

# An .inui file drawn with Geist at every weight, and Geist Mono for its monospace text
cargo run -p inuit -- render screen.inui --font "examples/fonts/Geist[wght].ttf" \
  --mono "examples/fonts/GeistMono[wght].ttf" --snap screen.png
```

A screen is drawn with the font of `--font`, a TrueType or OpenType file, and
with the system font when none is named. A variable font gives every weight
itself, as `examples/fonts/Geist[wght].ttf` does. A font that is not variable
draws its weights of 600 and above from `--font-bold`, when one is named, and
the other weights from `--font`. Text of the monospace family is drawn with
`--mono`. The fonts under `examples/fonts` are under the SIL Open Font
License, and `examples/fonts/README.md` says where each came from.

The core also builds for a target with no operating system:

```sh
cargo build --target x86_64-unknown-none -p inuit-soft
```

When several threads build Inuit on one Mac, each goes through
`scripts/build-slot.sh`, which lets two builds run at once and none start
below 25 GB of free space.

The library for a phone is built for its targets and packed with its header:

```sh
# iOS and Mac Catalyst, as one XCFramework in target/Inuit.xcframework
sh scripts/inuit-apple.sh

# Android, as libinuit_android.so for three ABIs in target/inuit-android
sh scripts/inuit-android.sh
```

[`docs/design/phones.md`](docs/design/phones.md) says what an Xcode project
and an Android project do with them, and what a program on each phone calls.

## Drawing inside an AppKit panel

Run `cargo run -p inuit-window --example panel` on macOS. The example owns
the `NSPanel` and event loop. On the main thread, create a screen with
`inuit::ScreenFrames::new(host, template, data)` and call
`inuit_window::attach(&parent, rect, Box::new(screen))` with the panel's
content view. Keep the returned view, call `set_frame(rect)` in the parent's
points when it resizes, and `detach()` when the panel closes. The view takes
keyboard focus and the first bound field accepts typing immediately.

Before attaching, keep `let handle = screen.handle();` and pass
`Box::new(screen.on_event(callback))` to `attach`. Each call receives one
JSON object as `&str`, without a trailing newline. Changes and taps use the
headless lines. Enter, Escape, Tab and the up and down arrows give lines like
`{"key":"enter","type":"key"}`. Replay one with `{"press":"enter"}`.
Call `handle.set_data(bytes)` with a replacement JSON object. Identical
bytes return `Ok(false)` without parsing the data or requesting a frame.

The [panel example](examples/panel/Panel.inui) shows three commands at a
time. Move the pointer over a row to see `hover:bg-[#354d77]`, scroll with
the wheel, or use the arrow keys. The host chooses the row and calls
`handle.scroll_into_view("results[4]")` to reveal it by key.

## Consumers

- **Rover** uses Inuit for its screens on desktops and phones.
- **Space** uses Inuit inside a freestanding x86_64 guest that has no operating
  system, so the same renderer also has to work without the Rust standard
  library and without a graphics processor. The processor's painter serves
  there as the guest's graphics processor.

## Research

Inuit is built from a study of existing renderers. The studies live under
`docs/research/`, and the design they lead to lives under `docs/design/`.

## Repository

`softwarecorporation/inuit`, a public repository.

Inuit's own code is under the ISC licence, whose text is in [`LICENSE`](LICENSE).
The same code is also used by Inauguration, under that repository's licence,
MPL-2.0. Third-party code is listed in `THIRD_PARTY.md`, and each part of it is
under MIT, Apache-2.0, ISC or BSD. When refreshing the list with
`scripts/third_party.py`, pass `--all-features` to `cargo metadata` to include
the optional Vulkan bindings and shader compiler.
