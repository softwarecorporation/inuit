# Inuit

Inuit is a hardware-accelerated renderer for every platform, driven by `.inui` files.

## What it is

- **One file format.** `.inui` uses the Crepus format. A `.crepus` template
  renders unchanged. [React](#react-input) has a separate `.jsx` reader. A
  template is made of parts, the way the web is: an `include` names a
  component in a file beside the template, and a tag that is not one of the
  tags of the format names one in a file of the same name, as
  `tray-label key="⌘K"` includes `tray-label.crepus`. The attributes of the
  include or of the tag are the props of the component. Both spellings of
  [SwitchRow](examples/template-components) pass text, paths and event
  arguments to the same button. Nested tags and includes can forward both
  literals and paths. A default `slot` keeps the caller's bindings inside
  the component. Inuit refuses cycles, children without a slot and
  props the component never reads. A loop variable shadows a prop of the
  same name. [Field handlers](examples/template-handlers) keep their names
  and arguments in IR; the host still reports generic edits and does not
  check declared signatures or stale calls.
  View IR keeps an image's `alt`, a node's `role` and `invalid`, and the
  style fields `ariaLabel`, `htmlFor`, `required`, `formMin`, `formMax`,
  `formStep`, `formValue`, `formName` and `inputType`. Every element can
  carry `role` and `aria-label`, including each root of a component tag.
  Write field `name` and `type`, label `for`, `min`, `max`,
  `step` and `value` as in HTML. A binding such as `alt="{title}"` stays
  in the tree for the reader to resolve in its row.
  [Raw text](examples/template-content) such as `{"plain <b>"}` draws the
  characters literally. Like Native, Inuit refuses raw HTML (`{=body}`).
  `embed` (`<island />` in markup) reports the missing host surface, even
  when Native could emit a `webView` for `adapter="webview"`.
  For a display-only frame, call `inuit_crepus::lower_snapshot(source, &data)`
  with a JSON object. The host evaluates [scoped declarations and branches](examples/template-expressions)
  with Crepus before sending View IR. Call it again when the data changes.
  This reader accepts text and containers with static classes. It refuses
  controls, handlers, bindings and includes. The live reader keeps bindings
  and evaluates numeric `<`, `<=`, `>` and `>=` comparisons in the current
  row, for example `if {row.count >= 2 && row.count <= limit}`. It accepts
  numeric paths and unsigned integer literals. It does not evaluate `let` or `match`.
- **A renderer of its own.** Inuit draws the screen itself on every platform:
  Linux, macOS, Windows, iOS, Android and embedded devices. Metal and Vulkan
  do the drawing where they exist, through the lowest layer each system offers.
  The processor alone draws where no graphics processor exists. Today the
  processor draws everywhere, Metal draws on macOS, and the optional Vulkan
  backend draws offscreen.
- **Separate from Crepuscularity.** Crepuscularity lowers a template; Inuit
  renders the result.
- **Written in Inauguration.** That is the point of `.inui`. Inuit's own code
  is being moved from Rust to Inauguration, in steps that keep every test
  passing and every picture the same. A crate or library in another language is
  used only as Inauguration handles it. The code is Rust today.
  [Inuit in Inauguration](docs/design/inauguration.md) says what Inauguration
  still lacks and the order in which the parts move.
  The [hosted C interface](docs/design/hosted.md) draws a screen without starting a child process.
  The [native click experiment](docs/design/logic.md#a-tap-calls-a-declared-function)
  runs General through Inauguration without adding a public program API.

## Status

The first two milestones are reached. Atlas's companion screen is drawn from an
`.inui` file to a picture and an element tree, and a scripted tap prints the
JSON line the iOS companion sends. Pictures are drawn from PNG, JPEG and SVG files,
and a C interface and a payload serve a guest with no operating system: Space
ran that payload in such a guest and drew all of its templates with it. A
guest can also have the scene of a screen described for a device of its own,
and can paint any list of records with the processor. The optional
[guest queries](docs/design/abi.md#controls-and-focus) list the controls of a
screen and find the next control that can be used and is on the screen, without
handling a key or wrapping around. The same screen shows in a window on macOS,
drawn with Metal, and a test compares that picture with the
picture of the processor, pixel by pixel. A field takes typing: in the window
a click on an input gives it the focus and what is typed shows with a caret,
through the system's own text input, so the input methods of Chinese and
Japanese work. An input method is told what the field holds, as the program
reports it at each frame. A script can type into a field headlessly, and each change
prints a line. Write `textarea #notes bind=notes w-60 h-24` or
`<input multiline bind="notes" class="w-60 h-24" />` for a field that wraps.
Enter inserts a newline. Up and Down follow the visible rows. A tap can place
the caret even on a [row of spaces](crates/inuit-layout/tests/audit_space_wrap.rs)
in the single-face guest. [Inauguration](inaug/layout/layout.in) scrolls the
field to show the selection and composing text. If the range is taller than
the field, the caret stays visible. A [full row](crates/inuit/tests/shaped_fields.rs)
keeps the caret inside its edge without moving the next row. A single-line
[password field](crates/inuit/tests/secure_edit.rs) uses the right padding for
the caret before scrolling the text. Left, Right, Backspace and Delete treat a
letter with its marks, a flag or a joined emoji as one character.
In a [scrolled guest field](crates/inuit-abi/tests/scene.rs), a caret between
a letter and its accent appears before the letter. Selecting either part
highlights both.

A field written `type=password` or `secure` draws a bullet for
each UTF-16 unit in place of its text, with the focus and without it; the text
itself goes to the program alone. The editor reads the binding, never the
bullets. A tap counts one bullet per UTF-16 unit, as the keyboard does.

Milestone 4, reaching phones, has begun. The same screen is drawn on a phone:
`inuit-ios` shows it in a view of a UIKit program, on iOS and Mac Catalyst, and
`inuit-android` on the surface of an Android program with Vulkan. Each has a
plain C interface, which [`docs/design/phones.md`](docs/design/phones.md)
describes. Atlas's companion screen and pairing screen were drawn by Inuit in a
host app for Mac Catalyst, in Geist, and a click and real typing reached the app
as event lines. The Android library drew the same two screens in a host app on
the Android emulator, and a tap, the keys of its keyboard and a hardware
keyboard reached the app as event lines. The views also give the controls of a
screen to its screen readers. In the host for Mac Catalyst the accessibility
interface of the system listed each control of both screens, and a control
pressed through it, and typing into a field chosen through it, reached the app
as event lines. On the Android emulator TalkBack put its focus on the buttons
and the fields of both screens, and a double tap pressed a button. The UI tests
of Atlas's iPhone companion passed on a simulator with the library built at
`496b65a`: the test tool finds each field by its label, finds the field that
has the keyboard marked as focused, and its typing reaches the field. On the
Android emulator a keyboard made for a test composed `ni` in a field and then
confirmed `你好` there. Nothing has run on a phone yet, and no input method that
composes text has been tried on iOS.

Milestone 3 is in progress. `inuit-gpu` with `--features vulkan` takes the
same records on Linux and Windows. Both targets have been cross-checked;
the [pixel tests](crates/inuit-gpu/tests/parity.rs) ran on macOS through
MoltenVK. Run `cargo test -p inuit-gpu --features vulkan --test parity`
with a Vulkan driver and loader. The test uses bundled Geist if no system
font is available. Set `INUIT_TEST_FONT` to try another TrueType font.
The command-line renderer still uses the processor
for headless output. The [Linux host](docs/design/linux-display.md) uses
`WAYLAND_DISPLAY` when set, otherwise local X11 (`DISPLAY`). It tries Vulkan
first and falls back to software. Wayland follows the compositor's XKB keymap
and active layout. X11 uses the server's basic and shifted text mappings.
Both support common dead keys and Compose pairs.
The [offline GLES check](docs/design/linux-display.md#offline-gles-check) runs
the same compute shader on Mesa and presents two frames in an X11 test window.
The Linux host still uses Vulkan or software.
Direct scanout is separate work.
[Windows display](docs/design/windows-display.md) describes the Win32 host,
its inline IME composition, Vulkan swapchain and software fallback. To open the companion on
either platform, run `cargo run -j 2 -p inuit --bin inuit -- window examples/companion/CompanionScreen.inui --context examples/companion/context.json --font examples/fonts/Geist-Regular.ttf --width 360 --height 400`.
[The architecture](docs/design/architecture.md) lists the milestones in order
and says what is built.

### Pictures

`image href="noon.svg"` reads a file beside the screen. `image href={photo}`
reads its source from the current data. [Indentation](examples/pictures/Href.inui)
and [markup](examples/pictures/HrefMarkup.inui) use the same attributes.
`img` and `src` still work. Give an image just one source. Links keep their
own `href` action. Inuit never fetches a picture from the network.
Changing the host's picture folder makes it read relative names there on
the next frame, even when the new folder contains a file with the same name.
For galleries, the host [checks the next decoded name](docs/design/pictures.md#a-label-edit-can-reuse-the-order-of-decoded-pictures)
before searching the cache. Reordering images still resolves each one by name.
On hosts and in Space, a [bound RGBA picture](crates/inuit-abi/tests/cache.rs)
supplies its own width and height unless the layout sets them. Swapping a
wide picture for a taller one moves the rows below it.

Use `image href="path:v1:M 0 0 L 12 0 L 0 12 Z" w-3 h-3 text-[#143f5a]`
for a [filled mask](docs/design/inauguration.md#path-masks). Add
`[fill-rule:evenodd]` to cut holes between nested contours or
`[stroke-width:2px]` to draw just the outline with round joins and caps.
Inauguration scales the stroke and counts the edges before the renderer
reserves scratch space. To draw a bound mask between two local pictures, run:

```sh
inuit render examples/pictures/Href.inui --context examples/pictures/path.json --width 336 --height 120 --scale 2 --snap href.png
```

The host also accepts base64 data addresses.
`inuit-image` returns straight RGBA bytes. PNG accepts ordinary and Adam7
order for grayscale and RGB, with or without alpha, at 8 or 16 bits per
sample, and indexed colour at 8 bits. Grayscale and indexed colour also
accept packed 1-, 2- and 4-bit samples. Transparency keys match at the
original depth, ignoring unused high bits. Missing palette alpha entries
are opaque. Like libpng with `PNG_TRANSFORM_STRIP_16`, Inuit keeps the
high byte of each 16-bit sample, including alpha, without rounding. The
[PNG tests](crates/inuit-image/tests/png.rs) compare both landscapes with
libpng pixel by pixel.

Inauguration restores PNG Up rows eight bytes at a time. On a 513 × 256
image using only that filter, [median decode time](docs/design/inauguration.md#png-up-rows)
fell from 573 to 463 µs on macOS arm64 and from 2,631 to 2,160 µs on Linux
x86-64. Mixed-filter images spend less time in this code.

The [example screen](examples/pictures/Pictures.inui) puts an SVG beside
both PNGs. The host rasterizes SVG at the screen scale and reuses the picture
until the scale changes. The software and GPU painters receive the same RGBA
page. The [SVG tests](crates/inuit-image/tests/svg.rs) compare every pixel at
1× and 2× with librsvg, allowing for differences in edge coverage.

- The root `svg` takes `width`, `height` and `viewBox`. Missing dimensions
  come from the view box, otherwise 300 × 150. The view box fits centred
  (`xMidYMid meet`) or stretches with `preserveAspectRatio="none"`. Lengths
  use numbers or `px`.
- Groups (`g`) nest. Shapes are `path` (absolute and relative M, L, H, V,
  C, S, Q, T, A and Z), `rect` including rounded corners, `circle`, `ellipse`,
  `line`, `polyline` and `polygon`. Transform lists take `translate`, `scale`,
  `rotate` with an optional centre, and `matrix`.
- Presentation attributes and inline `style` set `fill`, `stroke`,
  `fill-rule` (`nonzero` or `evenodd`), `stroke-width`, `stroke-linecap`
  (butt, round, square), `stroke-linejoin` (miter, round, bevel),
  `stroke-miterlimit`, `fill-opacity` and `stroke-opacity`. Shape and group
  `opacity` apply after painting their contents. `display="none"` hides a subtree.
- Solid paints accept `none`, `currentColor` from `color`, RGB or RGBA hex
  (short or long), comma-separated `rgb()` and `rgba()`, the 16 basic HTML
  colours, grey, cyan, magenta, orange and transparent. `url(#id)` selects a
  `linearGradient` or centred `radialGradient` in a top-level `defs`.
  Gradients accept `stop` with offset, colour and opacity, percentages,
  object bounding box or user space coordinates and `gradientTransform`.
  End colours extend past the stops. No gradient links or separate focal points.

The reader accepts UTF-8 XML without a DTD, up to 64 levels deep and 256
attributes per element. `decode_svg` refuses malformed XML by name. The
host reports unsupported elements (including text, filters, scripts and
external images) by name and skips their subtrees. It ignores unrecognized
attributes. There is no stylesheet or external resource loading.

Picture buffers use `alloc` separately from the host's 4 MiB frame arena.
For a **separate 4 MiB heap budget**, the largest square RGBA8 Adam7 PNG is
723 × 723 and ordinary RGBA16 is 591 × 591. Count four output bytes and
the source bytes per pixel, one filter byte per nonempty pass row and one
spare byte. PNG limits these buffers to 128 MiB. SVG needs four bytes per
pixel plus another four per active opacity layer, XML and geometry storage,
and scanline scratch. The noon icon fits at 721 × 721 on this Mac. These
figures exclude the input file, stack and allocator overhead.

## HTML, JSX, TSX and Svelte

`inuit ir`, `render` and `window` also accept `.html`, `.jsx`, `.tsx` and
`.svelte` files. The [same card](examples/frontends) renders to identical
pixels and element trees in all four formats. The [Svelte search field](examples/frontends/search.svelte)
uses `bind:value`, `{#if}` and a named action. These are declarative subsets:
Inuit does not run JavaScript or a browser, apply stylesheets, or type-check
TSX. See [supported syntax and tests](docs/design/frontends.md).

Use `img src` or `image href` for local pictures. A standalone or inline
`<a href="/news">News</a>` sends `/news` to the program when activated.
The [shared native elements](docs/design/frontends.md#shared-native-elements)
also cover landmarks, labels, fields, dividers and line breaks. A field's
`value` supplies text; writing changes back requires a binding.

## React input

Give `inuit ir`, `render` or `window` a `.jsx` file and the default component's
props as a JSON object. For example:

```sh
inuit render examples/react/rows.jsx --context examples/react/rows.json --tree rows.tree.json --snap rows.png
```

[Rows](examples/react/rows.jsx) defines `Row` beside the default function:

```jsx
function Row({ name, onClick }) {
  return <button onClick={onClick}><span>{name}</span></button>;
}
```

`<Row key={row.id} name={row.name} onClick={onPick} />` takes `onPick` from
[the program data](examples/react/rows.json). Its value `"pick"` names the same
action as `@click="pick"`. Pressing North sends one line to the program:

```json
{"event":"pick","key":"north","path":"screen/list/north","type":"event"}
```

The host calls `let screen = inuit_crepus::ReactScreen::parse(source)?;` once.
It reads each action, for example `if event["event"] == "pick" { state["shown"] = json!(true); }`,
then calls `screen.render(&state)?` once per new snapshot. Pass that View IR to
`Host::frame` with the same `Fields` drawing context to keep keyboard focus.
Changing only the data of an already lowered screen does not re-run JSX.
Space receives View IR alone. No JavaScript runs on either side.

Use named functions with a single JSX return and one `export default function`.
A function can end with a semicolon and a newline. The reader accepts
`props.name` or `{ name, children }` parameters, plain text, `<>…</>`,
object literals and spreads (last prop wins). Nested JSX replaces an explicit
`children` prop even when a condition hides the nested child. Indenting JSX
keeps the spaces around `{name}` in `Hello {name} today`. [Card](examples/react/card.jsx)
shows `children`, `className` with Crepus utilities and `style`. Styles accept
`#RRGGBB` for `color` and `backgroundColor`, and nonnegative integer points
for `width`, `height`, `padding`, `borderRadius` and `fontSize`.
Use Crepus text tags, `div`, `view`, `group`, `section`, `list`, `scroll`,
`hstack`, `vstack`, `zstack` and `button`. A boolean path can guard JSX with `&&`.
`rows.map(row => <Row key={row.id} … />)` follows array order. The row
parameter hides a same-named component parameter only inside the map. Each key names
one host root and must be unique among siblings. Use letters, digits, `_` or
`-` for IDs, keys and actions. Numeric keys `1`, `1.0` and `1e0` all name
the same row as `"1"`. The string `"01"` names a different row.

This subset excludes imports, hooks, classes as components, arbitrary calls,
inline event functions, arithmetic, string escapes, entities and general CSS.
The reader reports a line and column. Run `sh crates/inuit-crepus/tests/cli-react.sh target/debug/inuit`
to compare both trees and PNGs with the paired Crepus templates.

## Overlapping controls

Give `zstack` a fixed width and height. Each child starts at the same padded
corner. Use nonnegative `ml` and `mt` offsets to position it independently.
Later children paint on top and take taps where they overlap. Add
`overflow-hidden` to crop both drawing and taps at the stack edge.

```text
zstack w-[336px] h-[208px] overflow-hidden
  img src="{landscape}" ml-[16px] mt-[8px] w-[352px] h-[176px]
  button @click="directions" mt-[128px] w-[200px] h-[64px] "Lake trail"
```

[Overlay.inui](examples/overlay/Overlay.inui) puts both controls in a scrolling page.
Run `inuit render examples/overlay/Overlay.inui --context examples/overlay/context.json --width 384 --height 288 --scale 1 --snap overlay.png`.

## Growing children

When a child reaches its maximum width in a row or maximum height in a
column, the other growing children divide the remaining room by grow factor.
The gap and each child's margins stay the same.

## Wrapping rows

Use `flex flex-row flex-wrap` to move children to a new line when they run
out of room. A fixed height such as `h-[32px]` stays 32 points on any line.
Stretch fills an automatic height within its line, after margins.

## Grid

[Grid.inui](examples/grid/Grid.inui) lays seven tiles in four columns and
three rows. Render it with `inuit render examples/grid/Grid.inui --width 376 --height 296 --snap grid.png`.

```text
div grid grid-cols-3 grid-rows-2 gap-x-2 gap-y-3
  div col-span-2 bg-[#ff795e]
  div row-span-2 bg-[#61c6ae]
  div col-span-2 bg-[#759dfa]
```

`grid-cols-3` divides the width left after gaps into three equal tracks.
`grid-cols-[80px_auto_2fr_1fr]` gives the first track 80 points, sizes the
second to content and divides the rest two to one. `grid-rows-` takes the
same forms. Without a row count, content sets the row heights.

Use `col-span-2 col-start-3` for two columns starting at line 3, or
`col-span-full` for all explicit columns. `col-end--1` ends at the last
explicit line. Rows use `row-` instead of `col-`. Lines start at 1. Set
either end to `auto` to let placement choose it. Cells without a position
fill the next free space in row order, skipping occupied spans.
Inauguration resolves the two lines before placement. Reversed lines
cover the same tracks in either order. Equal lines occupy one track.
Inauguration divides space once per axis. Automatic columns shrink to
wrap content, while automatic rows can overflow.
In a scrolling grid, `row` scrolls horizontally and `column` vertically.
The clip stays at the viewport even when a maximum width or height limits it.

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
  pictures agree. The [parity test](crates/inuit-gpu/tests/parity.rs) stacks
  translucent draws to catch small rounding errors in shadows and edges.
- **The lowest layer of each system.** Metal is called through bindings to
  the Metal framework, with no graphics library above it. If Xcode's Metal
  tools are available, the build embeds a compiled shader. Otherwise Metal
  compiles the same source when the renderer starts. The window on macOS
  is made with AppKit directly. On Linux Inuit sends Wayland or X11 messages
  over a local socket without a window library.
- **Nothing is allocated behind the caller's back.** The six crates at the
  core build without the Rust standard library and work only in memory the
  caller lends them. A call that runs out of room says how much it needed.
  This is what lets the same renderer run in a guest with no operating system.
- **Several consumers, one scene.** Atlas draws the records with Metal on a
  desktop and will draw them on its phones. Space draws them with the processor
  inside its guest, and can also hand them to a device of its own through the
  scene export.

## Benchmarks

Repeated frames and edits exercise different paths. A host can replay an
identical screen, while an edit still binds the data and updates the tree.
See [what the host keeps](docs/design/architecture.md#what-the-host-keeps)
when comparing a redraw with a first frame or a changed row.
The [benchmark](crates/inuit/examples/bench.rs) rejects failed guest renders
and empty draw lists before publishing timings for these screens.

Each stage of a frame was timed in a release build on the Mac of 2026-12-22
at a load average of about 67, after the changes described below, on the
revision `070a27a`. The number is the shortest of at least 20 frames, which is
the steadiest figure on a machine that other projects were building on. The
companion screen is 780 by 1688 pixels. In the history of the charts this run is
named `keeps-text`.

![Time of each stage of drawing the companion screen](docs/benchmarks/companion.svg)

![Time of each stage of drawing the keycap screen](docs/benchmarks/keycap.svg)

![Time of each stage of drawing the panel](docs/benchmarks/panel.svg)

| Stage of the companion screen | Time | What it does |
| --- | --- | --- |
| lower | 125 µs | Turns the `.inui` file into View IR. A host does this with Crepuscularity's parser. A guest receives View IR. |
| read | 28 µs | Reads View IR with its context and resolves every binding. |
| layout | 78 µs | Gives every node a rectangle. |
| records | 1.04 ms | Writes the drawing records and makes glyph masks from empty working memory. |
| paint | 614 µs | Fills the pixels with the processor alone. |
| render | 1.94 ms | A whole frame of a guest: read, layout, records and paint. |
| frame | 84 µs | `Host::frame` lays out the whole screen and writes records with a warm glyph atlas. |
| changed | 52 µs | `set_data` through delivery of the new records for one changed row in a live screen. |
| metal | 27 µs | The processor's part of a frame drawn with Metal: it gives the records to the graphics processor. |
| gpu | 431 µs | The wait for the graphics processor to finish, as its median: its shortest reading was not the time of a frame. A window does not wait, because it makes the next frame meanwhile. |

![How drawing the companion screen changed from one revision to the next](docs/benchmarks/improvement.svg)

**The painter of the processor was the slow part, and is no longer.** It took
11.0 of the 11.9 milliseconds a guest needed for one frame of the companion
screen, because it computed the coverage of every pixel of every rectangle,
even the opaque middle of one. It now fills that middle in whole spans and
leaves the per-pixel work to the edges. Painting fell from 11.0 milliseconds to
0.5, and a whole frame of a guest from 11.9 to 1.6.

**Keeping pages saved most of Metal's time.** The Metal backend used to make a
new texture for every page of glyph masks and every picture on each frame, and
to upload it again. A page now keeps its texture while its content does not
change. The processor's part of a Metal frame fell from 410 to 22 microseconds
for the companion screen, and from 367 to 14 for the keycap.

**A layout keeps what it measured.** `Host::frame` lays a screen out again on
every frame, and every stack around a text asked for its size again: a text in
a row of the companion screen was measured 24 times in one frame. Each node
now keeps the last four sizes measured for it under different constraints, and
the last four layouts of its text for different rooms, so a text is measured
twice. The stage `layout` fell from 220 to 38 microseconds and `frame` from
230 to 51. A whole frame of a host, read to records, fell from 248 to 64. The
table above is measured on a later revision, where other changes raised them
again, as the next two paragraphs say.

**A host keeps the shaping and the lines of its texts.** Shaping a text, which
the layout of a bidirectional line needs, cost more than everything else
around it: a steady frame of the companion screen rose to 322 µs, and one of a
list of 320 rows to 15.6 ms. A host now keeps the shaping of each text and the
lines it was broken into for each room it was measured at, so that a text
measured again is only copied. A measurement of a stack no longer places its
children, and the layout engine lends a node instead of copying it. By Inuit's
own program with Metal, at the shortest, a steady frame fell from 322 to
126 µs for the companion screen, from 985 to 319 µs for 20 rows, from 3.6 to
1.0 ms for 80 rows and from 15.6 to 3.6 ms for 320 rows. A paragraph of 6000
characters fell from 1.54 to 0.32 ms.

**Layout runs through Inauguration.** The first port at `4467461` raised
the companion's layout time from 38 to 78 µs. Counting gaps, limiting a
child's size and measuring available space now use typed `f32` arithmetic
inside [the binding](inaug/layout/layout.in). The Mac and freestanding guest
check the same cases, including rounding boundaries and signed zeros.
The individual calls got faster. Repeated companion runs showed no clear
change in whole-frame time or peak memory.

**Metal clears to the colour of the page.** The first record of a screen is
usually a plain rectangle over the whole target. The target is now cleared to
its colour and the record is not drawn. The graphics processor's time for a
frame of the companion screen fell from 307 to 139 microseconds.

**Rows beyond the screen write no record.** A node that lies outside the
screen writes nothing, and its glyphs are not looked for in the atlas. A list
of 320 rows of the companion's kind writes the same 378 records as one of 20.

**An unchanged frame costs almost nothing.** A guest that keeps a cache between
frames, as [`guest-cache.md`](docs/design/guest-cache.md) describes, does not
read or lay out a screen again when its data has not changed: 33 microseconds
for the companion screen, against 1.6 milliseconds for a frame built from empty
memory. A changed frame reuses unchanged subtrees. Grid placement and
directional gaps depend on classes, so a branch change rechecks them even
when the text stays the same. One changed row of the companion screen takes 55
microseconds where it took 260, and 125 pixels are painted again where 92,418
were. The program `crates/inuit-abi/examples/frame.rs` measures these.

**A live screen keeps unchanged rows.** The `changed` benchmark alternates
“Ridge map” and “Ridge map!” in the companion's second row, and an empty query
and “f” in the focused panel. It warms both states, then times `set_data` and
`ScreenFrames::frame` together, including field synchronization and excluding
paint and presentation. The shortest time fell from **264 to 23 µs** on
the companion and **48 to 17 µs** on the panel (`5c5061f` and `95f40c1` in the
history). Structural changes still read the documents again.

**One changed label in 320 rows.** On the M5 Pro, Inuit at `20dae05` took
**283 µs** to submit an edit, Rune 335 µs and GPUI 2,656 µs. Peak footprint
was 102.9, 104.4 and 123.6 MiB respectively. The [five runs and reproduction
steps](docs/benchmarks/renderers.md#repeat-the-320-row-trace) exclude screenshots
and display wait. Text rendering differs across engines.
The [coverage matrix](docs/design/coverage.md) tracks behavior separately.

**Scrolling still redraws the rows.** Moving a 320-row companion list by
12 points replays all 328 records in software. The [picture cache design](docs/design/pictures.md)
measures that frame and describes how to keep the pixels of unchanged rows.

**Inuit against two other renderers.** The same screen was drawn by GPUI 0.2.2
and by Rune on the same Mac at `070a27a`, under a load average of 47 to 51.
At its shortest, a steady frame cost the processor 126 µs in Inuit, 263 µs in
GPUI and 100 µs in Rune; after one row changed, 88 µs in Inuit, 360 µs in
GPUI and 235 µs in Rune. Median GPU times were 167 µs for Inuit, 244 µs for
GPUI and 334 µs for Rune. A steady frame cost Inuit 96 µs before
the shaping of the scripts of the world and the helpers through Inauguration
came in, and 322 µs before a host kept the shaping and the lines of its texts.
Inuit had the changes above when it was measured. [Benchmarks of Inuit against
GPUI and Rune](docs/benchmarks/renderers.md) gives every measure, says how
each number was taken and under what load, shows the same screen made heavier,
measures a gradient, a shadow and a rounded clip beside Rune, and says how the
three pictures differ.

On `9364512`, [specializing the Metal shader](docs/benchmarks/renderers.md#metal-spends-less-time-on-ordinary-draws)
cut the companion's median GPU time from 185 to 154 µs in alternating runs.
At 320 rows it fell from 318 to 240 µs, but CPU work still dominates that frame.

![Time of a frame of the companion screen in Inuit, GPUI and Rune](docs/benchmarks/renderers.svg)

To measure again and add a revision to the history:

```sh
cargo run --release -p inuit --example bench -- --write docs/benchmarks
```

The program is `crates/inuit/examples/bench.rs`. It writes its numbers to
`docs/benchmarks/history.json` and draws the charts from them.

## What Inuit takes from other renderers

Inuit was designed after a study of twenty-four renderers and of five questions that
cross them: clipping to rounded corners, text input on every platform, putting a
frame on a screen, animation and memory in a guest. All of it is kept under
[`docs/research/`](docs/research/). The table names what each renderer gave to Inuit.
[The comparison](docs/design/comparison.md) has more on each.

| Renderer | What Inuit takes from it | Where it is in Inuit |
| --- | --- | --- |
| [Core Animation](docs/research/core-animation.md) and [Rune](docs/research/animation.md) | A spring keeps the target separate from the value on screen and carries speed through a change of target. | [Keyed translation](docs/design/animation.md) in `inuit-layout` samples `inuit-anim` for drawing and taps. |
| [Rune](docs/research/rune.md) | Every visible thing is one plain record in a flat list. One shader draws the list, and a painter on the processor reads the same list. | `inuit-scene`, `inuit-soft`, `inuit-gpu` |
| [GPUI](docs/research/gpui.md) | Each effect is a short formula evaluated for every pixel, the same on a graphics processor and on the processor. | `distance` and `coverage` in the painter, and the same two in the shader |
| [Halcyon](docs/research/halcyon.md) | The renderer reads only a list built on the processor, and the list holds no handle to a graphics processor. | `inuit_scene::build` |
| [Native UI and the Native SDK from Vercel Labs](docs/research/vercel-native.md) | A renderer on the processor that allocates nothing and draws into buffers the caller supplies. | `inuit_soft::paint` |
| [Clay](docs/research/clay.md) | A layout engine that works in one block of memory the caller supplies. | `Scratch` in `inuit-core` |
| [Masonry](docs/research/masonry.md) | Each node carries its role for a person who cannot see the screen. | `Role` on every node |
| [Vello](docs/research/vello-sparse-strips.md) | A twin of each stage that runs on the processor, so a test can compare the two pictures. | The parity test in `inuit-gpu` |
| [The `ui` library of Vercel Labs](docs/research/vercel-ui.md) | One list of the live components, which a program reads to drive the page. | `tree_json`, and scripts of taps |
| [Vulkan and the kernel's display calls](docs/design/linux-display.md) | The same records drawn with Vulkan, and a design for a frame that reaches a screen through DRM and KMS. | `inuit-gpu` with the feature `vulkan`, and its module `kms` |

Inuit goes further than Halcyon, which has no painter on the processor to read
its list. Its record is 64 bytes, where Rune's is 128. And where Clay calls an
error handler when its memory runs out, Inuit says how much it needed, so the
caller can lend more and ask again.

Four ideas from the studies guide the next changes:

1. **Draw again only what changed in a window.** The guest repaints damaged
   regions and Metal reuses a [retained texture](docs/design/architecture.md#what-metal-redraws).
   Groups still force a full redraw. The scene can [skip fully covered draws](crates/inuit-scene/tests/hidden.rs).
2. **Reuse pixels while scrolling.** An opt-in [software cache](docs/design/pictures.md#software-can-reuse-visible-bands)
   cut paint time from 3.315 to 0.918 ms on the 320-row companion. It moves
   visible bands in place, including the straight rows of fixed rounded
   viewports during vertical scroll. GPU windows and offscreen tiles remain open.
3. **Schedule motion in the window loop.** On macOS 14 and later, a view's
   display link supplies [predicted times for keyed motion](docs/design/animation.md#the-macos-window-clock).
   Metal reports display separately. Other window backends still need a clock.
4. **Present through a test, a commit and the event of a page flip**, as the
   [study of the kernel's display calls](docs/research/linux-drm-compositors.md)
   describes, where Inuit meets a screen without a compositor.

The [language benchmark](docs/benchmarks/languages.md) compares Inauguration
and Zig with Rust on Inuit’s work, from reading the companion data to painting
the screen. It disables native ports in the Rust reference and checks results
before reporting times. [Inuit in Inauguration](docs/design/inauguration.md)
explains how the benchmark passes 32-bit floats in memory.

## Where the Inauguration code lives

Screens use `.inui`. The renderer uses `.in`, grouped by responsibility:

| Source | Responsibilities |
| --- | --- |
| [Data](inaug/data/) | Bindings, list addresses, JSON, numbers and caller-owned memory |
| [Input](inaug/input/) | Text editing, password masks, keys and the test-only handler bridge |
| [Layout](inaug/layout/) | Style values, sizing, stack, wrapped row and text alignment, caret scrolling, picture fit and software distance calculations |
| [Scene](inaug/scene/) | Geometry, visibility, paths, scrolling and colour |
| [Animation](inaug/animation/) | Springs, motion and display timing |
| [Image](inaug/image/) | PNG row operations |
| [Accessibility](inaug/accessibility/) | Screen-reader identity |

For example, [keyboard dispatch](inaug/input/keys.in) routes multiline keys,
distinguishes AltGr text from shortcuts and selects the guest edit.
[Editing](inaug/input/edit.in) decides which text to replace.
It calls [Rust core and unicode-segmentation](crates/inuit-inaug/utf8.rs) for character boundaries and
the native `memcpy` for each nonempty span. The [guest tests](crates/inuit-abi/tests/common/guest.rs)
link these same operations without an OS. The rest of the migration is tracked
in [Inuit in Inauguration](docs/design/inauguration.md).

## Build and run

The build was made with Rust 1.98.1 and 1.100.1 and, on macOS, Xcode. The edition is 2024.

[CI](.github/workflows/ci.yml) checks all features and runs the default
workspace tests on Linux, macOS and Windows. Linux x86_64 and macOS ARM64
set `INUIT_INAUGURATION=required`: the build fails if any file in `inaug/`
is missing from the linked libraries. Install `rustup target add x86_64-unknown-none`
for the guest comparisons on either host. Windows tests the Rust fallback.
Linux also builds `inuit-abi` and `inuit-soft` for `x86_64-unknown-none`
and the payload. Its [offline GLES check](docs/design/linux-display.md#offline-gles-check)
draws the Metal and Vulkan parity scenes on Mesa with Vulkan disabled. It
also compares six readbacks with software output when Mesa lacks a matching
format or refuses the context. The AppKit and Metal tests need a Mac with a
Metal device. Use `-- --show-output` to see skip messages.

The Inauguration implementation covers the editing of a field, the
colours, the working memory, the list that grows in it, the strings and the
arithmetic of a number of the JSON reader, the steps of a binding, the
addresses of the items of a list, [reader identity](docs/design/phones.md#what-a-screen-reader-reads),
the hidden text of a field, the arithmetic of
rectangles and of rounding, the entry by which a guest edits a field, the names
of the keys, the draws that a later rectangle hides, the reader of a decimal,
the class names that name a leading, a border, a radius and a gap, the
arithmetic of numbers of 32 bits in software, the small helpers of the layout,
the placing of a picture in its box, viewport visibility, motion offsets,
the [display clock](docs/design/animation.md#the-macos-window-clock), scroll bands,
[path masks](docs/design/inauguration.md#path-masks) and the distance and the
coverage of the painter in software, in `inaug/`. The distance and the coverage are written a
second time with numbers of 32 bits, in `inaug/scene/edge.in`, and give the bit the
Rust gives on a desktop and in a guest. Three parts are written with numbers of
64 bits: the end of a number of JSON in `inaug/data/number.in`, stack growth and
shrinkage in `inaug/layout/shrink.in` and the construction and sampling of
springs in `inaug/animation/spring.in`. The stack uses typed `Float` weights
and rounds each share to `f32` before changing a child's size. Capped growth
uses Inauguration for up to eight children and Rust for larger stacks.
Shrinking up to eight children needs no extra arena space, even in a longer
stack with fixed siblings.
**Inuit draws through most of them** when their library is linked: the colours,
the steps of a binding, the addresses of the items of a list, the hidden text of
a field, the strings of JSON and the memory they are read into, the editing of
a field, the end of a number of JSON, the shrinking of the children of a stack
and the springs, the class names of a style, the small helpers of the layout,
the placing of a picture, the rings of a border, viewport visibility and, where numbers are
computed in software, the distance and the coverage of the painter.
On a desktop the painter draws through the Rust: the compiler computes a number
of 32 bits in a score of instructions, and a frame would take five to seven
times longer through `inaug/scene/edge.in`. The
Rust of each part stays as the measure of its comparison, and it is called
when nothing is linked.

When the build finds Inauguration's compiler `in` on the PATH or in
`~/.cargo/bin`, the build of `inuit-inaug` compiles the files for the target
and links them. Without the compiler, with `INUIT_INAUGURATION=off`, for a
target the compiler has no static library for, or with the release `0.9.322`,
nothing is linked, the Rust is called, and the build says which way it built. The files of `inaug/` need a
compiler of the generation that has the type `f32`, the first of which is the
revision `0ed6b598` of Inauguration; the release `0.9.322` builds nothing of
them. A test compares each part with the Rust, and another
draws every screen under `examples/` through Inauguration and through the
Rust and finds the same records and the same pixels. With the compiler
installed, run `cargo test -p inuit-core --test inauguration -- --nocapture`
and `cargo test -p inuit --test drawn_both_ways -- --nocapture`.
[Inuit in Inauguration](docs/design/inauguration.md) says what moved, how the
build decides and what Inauguration could not do.

```sh
cargo build
cargo test

# Atlas's companion screen, drawn to a picture and an element tree
cargo run -p inuit-companion -- --snap companion.png --tree companion.json

# The same screen, with one tap on the second row replayed and the result drawn
cargo run -p inuit-companion -- --script examples/companion/tap-items-1.json \
  --after companion-after.png --after-tree companion-after.json

# Any View IR file or .inui file, with the context that binds it
cargo run -p inuit -- render screen.json --context context.json --snap screen.png

# A screen with a field, with typing replayed and the result drawn
cargo run -p inuit -- render examples/field/Search.inui --context examples/field/context.json \
  --script examples/field/type-files.json --after field-after.png --after-tree field-after.json

# A tap in a script names its node by key, as the iOS companion sends it
echo '[{"type":"tap","key":"items[1]"}]' > tap.json
cargo run -p inuit -- render examples/companion/CompanionScreen.inui --context examples/companion/context.json --script tap.json

# Open the companion on Linux with the bundled font. Close it through the
# window manager. To choose X11 in a Wayland session, unset WAYLAND_DISPLAY.
cargo test -p inuit-window --test linux -- --ignored --exact open_companion --nocapture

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

For [variable text](examples/typography/Specimen.inui), try
`span font-[537] wdth-[85] slnt-[-9] opsz-[32] tracking-[-0.5px] "Waterline"`.
Weight accepts integers from 1 to 1000. Width is a percentage, slant is in
degrees and optical size is in points. `italic` and `not-italic` set `ital`.
The font decides which axes exist and how far they move. Use a font with
all four numeric axes, such as Roboto Flex, for the 460 × 308 specimen.
Tracking adds signed space between clusters, including in static fonts.

For `font-serif`, call `host.set_serif_font(bytes, index)?` or lend the
font to `host.borrow_serif_font(&bytes, index)?`. Both select the same face
for [whole paragraphs and inline spans](crates/inuit/tests/serif.rs). For a
static serif, `set_serif_bold_font` or `borrow_serif_bold_font` supplies a
second face for weights of 600 and above. Without it, the regular face draws
every weight. A variable serif always supplies its own weights. Without a
regular serif face, Inuit uses the sans family, including its bold file.
Missing glyphs use the usual fallback list.

Both `inuit render` and `inuit window` accept `--fallback <file>` more than
once. For example, add `--fallback "/System/Library/Fonts/Apple Symbols.ttf"`
on macOS to draw ⌘⌥⌃⎋⏎ with Geist. The text's own font comes first. For a
missing character, including a space such as U+2006 in Pinyin composition,
the first fallback that has it supplies the glyph and advance. If none has it,
Inuit keeps the main font's missing glyph. A host prefers one face that covers
the whole grapheme, so a combining mark and its base use the same tables.

The `atlas` feature enables `inuit-text/shaping`. HarfRust applies the font's
default horizontal OpenType substitutions and positioning, including Arabic
joining, Indic reordering, marks, ligatures and kerning. `unicode-bidi` resolves
paragraph levels before wrapping and orders clusters on each line. A paragraph
starting in Hebrew or Arabic starts at the right. Supply a font for the script:
see [five examples compared with HarfBuzz](examples/shaping/README.md).
There is no vertical layout or language-specific feature selection.

Host fields use UTF-8 positions. Arrows follow visual grapheme order. Taps on
shaped text keep a mark with its base and split a ligature's advance evenly
between its letters. A selection draws a rectangle for each visual run on
each line, leaving unselected letters between the runs untouched.
On both host and guest, Backspace and Delete first snap selection ends to
whole graphemes. A selection that collapses inside a joined emoji acts
like a single caret.

On hosts, [nested spans](examples/inline/paragraph.inui) can change weight,
family, size and colour within one paragraph. The parts of a `text` node
inherit the enclosing style. Bindings resolve before Inuit counts UTF-8 bytes.
An inline `a` keeps its text in the paragraph. Each of its parts, including
nested spans and bindings, carries the same paragraph-local `link` number
as a string and an `onClick` action (`@click` takes precedence over `href`).
The paragraph wraps as a whole. Each line shares a baseline and leaves room
above and below it for the largest ascent and descent on that line. A host
can supply the paragraph's `caret` and `anchor` in [the field state](examples/inline/context.json).
These are display positions, not an editable multiline field.

Try the same paragraph in [indented](examples/inline/links.inui) or
[HTML](examples/inline/links-html.inui) form. The [tap script](examples/inline/tap-links.json)
hits both lines of the guide, each half of `EastWest`, then the red link.
The host reports `/guide` twice, `/east`, `/west` and `show:delays` as events.
The program decides how to open a destination. Tab and Shift+Tab visit each
anchor once, even when it wraps or changes style. Enter activates the link.

```sh
cargo run -p inuit -- render examples/inline/links.inui --width 410 --height 230 \
  --scale 2 --font examples/fonts/Geist-Regular.ttf --script examples/inline/tap-links.json
```

Space builds without `atlas` or `shaping`. Its `SingleFace` measurer keeps
the paragraph's font and spacing across all parts. Each part can change
[foreground colour](crates/inuit-abi/tests/cache.rs#L7), including when a
binding moves the boundary without changing the words. When the caller sets
`inuit.focus` for an inline link, Space [underlines each wrapped line](crates/inuit-abi/tests/cache.rs#L83)
in the link's colour. Activation still needs the host. Fields and focused
links [reuse cell storage for shaping](docs/design/guest-cache.md) when
the paragraph has no line limit.
Space uses the first paragraph's direction for alignment and arrow keys.
Single-line Hebrew fields keep numbers in reading order and move the caret
with the selected glyphs. They use the font's [Hebrew anchors](crates/inuit-abi/tests/rtl_marks.rs)
for vowel points and dots, but do not substitute alternate letters or ligatures.
[Single-line fields](crates/inuit-abi/tests/field.rs) can also mix unmarked
Hebrew words and ASCII words separated by spaces, as in `A א B`.
Inline labels can mix unmarked Hebrew with either ASCII letters or ASCII
digits across lines. Spaces separate numbers, and each number reads left
to right. An ellipsis appears at the reading end of the last visible
line, outside the links. This also works for printable ASCII labels such
as `Item-04` and `1.2.3` when the font supplies an ellipsis. Space places zero-advance
marks using the font's mark-to-base and adjacent mark-to-mark anchors.
Space draws `e` plus a combining acute as `é` when the font has that glyph,
even if it also has a separate accent. [Selection and inline colours](crates/inuit-abi/tests/cache.rs)
still use the original byte offsets, even after directional controls.
Other missing nonspacing marks add no width. A mark stays with its base
even when the base alone exceeds the row.
Arabic reads correctly on a host with an Arabic font, **not yet in Space**.
HarfRust builds without `std` but needs a global allocator. The guest needs
a shaper and bidi resolver that work entirely in memory the caller lends.

The host atlas paints [colour glyphs](crates/inuit-text/tests/fixtures/colour/screen.inui)
on first use, from either the main font or a fallback. It reads COLR v0
layers with CPAL palette zero (black for foreground), CBDT PNG and BGRA
strikes, plain or gzip SVG in Inuit's SVG subset, and PNG or JPEG in `sbix`.
The font still sets the advance. Software and Metal draw the same untinted
picture. For COLR v1 fonts such as Android's Noto Color Emoji, the atlas
also reads transformed glyph layers with solid, linear or radial fills.
It does not support nested glyph clips, sweep gradients, composite paint
nodes, TIFF or PDF strikes.

A program calls `host.add_fallback(bytes, index)?` in preference order. To
use the readable fonts Inuit finds on macOS, opt in at host setup:

```rust
for (bytes, index) in inuit::system_fallbacks() {
    host.add_fallback(bytes, index)?;
}
```

A host that takes a font with `Host::new`, `set_bold_font`, `set_serif_font`,
`set_serif_bold_font`, `set_mono_font` or `add_fallback` owns its bytes.
It gives them, and the four megabytes of memory
its frames lay out in, back when it is dropped. A host that borrows fonts with
`BorrowedHost::from_font` and the `borrow_` methods keeps them only for as long
as it lives.

At 412 points, the [About test](crates/inuit/tests/about_licence.rs) draws
the complete Inuit and Geist licences between two buttons. It moves two
stacks from the heading to the text so both screens have the same node count.
On a 64-bit Mac the smallest cold frame arenas were:

| Text position | Host | Guest C interface on the Mac |
| --- | ---: | ---: |
| Direct child of the root | 805,651 bytes | 813,231 bytes |
| Two stacks deep | 805,643 bytes | 813,223 bytes |

These figures exclude output pixels and the host's separate font and shape
caches. If layout runs out of the default 4 MiB, `Host::frame` returns
`FrameError::Full` instead of a partial frame. `needed` is the minimum for
the failed allocation, not a guarantee that all remaining work will fit.
The guest reports `NO_ROOM` and `needed` before it paints.

The core also builds for a target with no operating system:

```sh
cargo build --target x86_64-unknown-none -p inuit-soft
```

When several threads build Inuit on one Mac, each goes through
`scripts/build-slot.sh`, which lets two builds run at once, gives each of the
two build places one folder for the output of cargo that every thread shares,
and lets none start below 25 GB of free space. A thread that sets
`CARGO_TARGET_DIR` builds in the folder it names.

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
headless lines. Tab and Shift+Tab cycle through buttons and inputs in screen
order, scroll the target into view and send `{"focus":"#launch-at-login","type":"focus"}`
instead of a key line. An unnamed button reports its full path, such as
`screen/#0/body/rows[1]/#0`. Without controls, Tab remains a key. After the first
frame, `handle.focus_next(backward)` queues the same move and returns whether
the frame has controls. Replay `{"focus":"next"}` or `{"focus":"back"}`.
Keyboard focus draws a 1.5-point blue outline outside the control. Hover
still fills the row. Use `focus:bg-[#354d77]` to add a keyboard-only fill.
Clicking a field gives it a caret without the outline. In a single-line
field, [clicking before the first letter](crates/inuit/tests/composition_tap.rs)
clears the selection so the next character goes at the start.

In a replay, `{"key":"search","press":"alt+right"}` moves to the end of
the next word. Add Shift (`alt+shift+right`) to select that range instead.
[Inauguration](inaug/input/edit.in) walks whole graphemes for these moves.
The [word movement test](crates/inuit/tests/typing.rs) covers both directions.

Give a button or input a spoken name with `label="Search files"`. Without a
label, Inuit joins the text inside a button in reading order or uses an
input's placeholder. The key is the last fallback. The `accessibility` list
in `--tree` and `--after-tree` reports names, paths, rectangles in points,
focus, disabled and pressed states, and each input's value. The focused
element's `caret.selection` is one bounding rectangle in points around all
visible highlights. It can include gaps between selected runs. On macOS the
view exposes the controls to AppKit, and on iOS and Android the views expose
them to VoiceOver and to TalkBack. `handle.activate("launch-at-login")`
queues a tap for the next frame. Pass the full path when keys repeat.

In View IR, put a picture's description in `alt`. Omit it or use `alt: ""`
for decoration. An image inside a button contributes to its spoken name.
Set `style.htmlFor` on a text label to the control's `style.id`. The reader
gets the link in both directions. `style.ariaLabel` takes precedence over a
linked label. A field reports its current value separately from its name,
with secure values masked. `style.formValue` supplies the initial value when
the binding is absent.

AppKit uses the semantic `role`, `required` state and range (`formMin`,
`formMax`). Its help text gives `invalid` state and `formStep`. The
[accessibility export](docs/design/abi.md#reading-accessibility-records-on-a-phone-or-in-a-guest)
also includes `inputType` and `formName`. Give repeated buttons distinct
actions, such as `open:{row.id}`, so a queued press follows a row that moves.

Every node has a key and a path of its own. A child of a loop whose body has
several children is named from the item of its turn and its place in the body,
as `rows[1].#0` is. A child of a conditional that would share a name with a
sibling is named from the conditional's place and its own, as `#1.#0` is. A
loop inside the body of another loop names its items from where its list lies,
as `groups[1].tags[0]` is, because every turn of the outer loop would repeat
`group.tags[0]`.

A host that draws into the boxes Inuit places can be told where each one lies.
`screen.on_layout(callback)` calls the callback after every layout of a frame,
before the screen is drawn, with every node of the screen: its path, its key
and its rectangle in points from the top left. Each rectangle is where the node
is seen on the screen: the scroll of every box that holds the node is already
applied, so a row scrolled into view lies inside its box. A host that sets no
callback pays nothing for it. A frame drawn without a change lays the screen out again
and calls the callback again with the same places.
Wrappers around `ScreenFrames` should forward `Frames::accessibility`.

Enter, Escape and the four arrows give lines like
`{"key":"enter","physical":"enter","type":"key"}`. An arrow key is always a key event and never
text, in a panel of another program as well as in a window of Inuit's own.
Left and right also move the caret of the field that has the focus. Replay
one with `{"press":"enter"}` or `{"press":"left"}`.
To find where a key is lost on its way to Inuit's view, run the program with
`INUIT_TRACE_KEYS` set: the view then writes each key, and each change of the
modifiers, that it is given, with its key code and modifiers, to its error
output.
Call `handle.set_data(bytes)` with a replacement JSON object. Identical
bytes return `Ok(false)` without parsing the data or requesting a frame.
For new data or typing, `ScreenFrames` resolves bindings again, then reuses
rectangles, text and records where the subtree and its placement still match.
A wider label can move its neighbours. A new node count, size or scale starts
a full layout. [The architecture](docs/design/architecture.md) describes what
the screen owns and when it reuses a measurement.

A key that gives no text of its own is read from its place on the keyboard,
so an arrow key is always a key event and never text, in a panel of another
program as well as in a window of Inuit's own. Control, Option and Command
shortcuts always send a key line, even without a field. Modifiers appear in
`ctrl+alt+shift+cmd` order, as in `{"key":"shift+cmd+k","physical":"shift+cmd+k","type":"key"}`.
Replay `{"press":"ctrl+space"}` for Control-Space. Option can also type the
text AppKit supplies, so Option-Space is the key event `alt+space` and puts a
no-break space in the field, unless a key is being captured.
Command arrows still move the caret.

The keyboard of a phone counts positions in UTF-16 units. `Frames::field`
gives the text of the field that has the focus, its selection and what an
input method is composing in it, in these units. A view answers it with
`Input::Replace { range, text }`, which puts `text` in place of `range` of the
field's text and leaves the caret after what it wrote, and with
`Input::Select { caret, anchor }`, which moves the selection and changes no
text. A position inside a character is the start of that character, and one
past the end is the end of the text. Each change of the text prints the line
that typing prints. A selection that stays inside the text an input method is
composing keeps the composition; one outside it ends the composition.
When confirmation joins characters into one grapheme, a lone caret moves
past it and a selection expands to include the whole grapheme.
A tap in the same field outside the marked range confirms the text once,
just as a keyboard selection does. Leaving the field instead cancels the
preview and restores the last confirmed text without sending a change.
In mixed writing the underline follows each visual run of the marked text.
When the input method revises the mark, enclosing scroll views bring the
caret into view for the candidate window. A later scroll can hide it again.

A screen applies the inputs it is given when it draws a frame, so a view that
must answer the keyboard before then calls `screen.apply(&input)` and reads
`Frames::field` straight after. The input is applied once: do not give it to
`frame` again. Each change calls the event callback as a frame does, and
`needs_frame` returns true until the next frame is drawn. A tap, a drag or a
scroll needs the drawn screen and is refused.

A finger that scrolls sends `Input::FingerScroll { x, y, dx, dy }`, with the
place of the finger in device pixels and its movement in points. The list under
the finger scrolls as it does for a wheel, but no row is marked as hovered
where the finger is, a row that was hovered no longer is, and the press the
finger began ends without a tap. Lifting the finger after a scroll hovers
nothing. A finger that holds a row does hover it, as a mouse does, and the view
clears that row with `Input::Hover(None)`.

Every line of a key also names the key by its place on the keyboard, under
`physical`, with the same modifiers. The places are the key codes of Apple,
read as the layout of the United States names them: letters, digits,
punctuation, `space`, `tab`, `enter`, `escape`, `backspace`, `delete`, the
arrows and the function keys. The `key` name is the character that the layout
in use gives, so on a Russian layout the same line is
`{"key":"shift+к","physical":"shift+k","type":"key"}`. A program that keeps a
shortcut, such as a hotkey, keeps the `physical` name, which is the same on
every layout. A key that has no name in that layout, such as a key of the
numeric pad other than Enter, has no `physical`.

A modifier pressed on its own and released on its own is its own event,
`{"modifier":"shift","pressed":true,"type":"modifier"}` and the same line with
`pressed` false. The modifiers are `ctrl`, `alt`, `shift`, `cmd`, `caps-lock`
and `fn`. A modifier alone is never text and does not end a capture of a key.
Where the program that holds the panel is given a change of the modifiers
before Inuit's view, it hands the event over with `attached.handle(event)`, as
it does a key press.

To record a shortcut, call `handle.capture_next_key()` when recording starts.
The next press sends just its key line, for example `{"key":"x","physical":"x","type":"key"}`.
It neither types nor runs a command. A modifier alone keeps recording armed.
If you wrap `ScreenFrames`, forward `Frames::key_capture` to the screen along
with `frame` so the view can intercept the key before AppKit interprets it.

Inuit's view takes the release of every key and passes none to the view above
it. Where the program that holds the panel is given an event first, it hands
the event to Inuit: `attached.handle(event)` for a click, a drag, a key press
or a change of the modifiers, and `attached.key_equivalent(event)` for Command
with another key, which returns whether Inuit took it.

The [panel example](examples/panel/Panel.inui) shows three commands at a
time. Move the pointer over a row to see `hover:bg-[#354d77]`, scroll with
the wheel, or use the arrow keys. The host chooses the row and calls
`handle.scroll_into_view("results[4]")` to reveal it by key.

A held button or input darkens its background by 12%. A clear control
darkens its hover fill or uses 15% black if it has none. Use
`active:bg-[#394665]` to choose the pressed style instead.
Leaving the button cancels the click. A button
or input with `disabled` or `disabled={locked}` shows its `disabled:`
classes instead, for example `disabled:bg-[#29293c]`. It takes no focus,
typing or taps. A host can replay `{"press-down":"save"}` and
`{"press-up":"save"}` with one `inuit::PressScript` per script.

An input that names no background is filled with `#f4f4f5`. When its text is
light and it sits on a dark surface, give it `bg-transparent`: nothing is then
filled over the surface inside it. The
[dark field example](examples/dark-field/README.md) shows it with a
placeholder and with a query.

For a joined choice, use an `hstack gap-0` and give the three buttons
`rounded-l-[5px]`, `rounded-none` and `rounded-r-[5px]`. `rounded-lg`
sets all four corners of a box. Insert `t`, `r`, `b`, `l`, `tl`, `tr`, `br`
or `bl` before the size to set one side or corner. The last class that
names each corner wins, so `rounded-lg rounded-bl-none` squares only the
bottom left.

Give a box or button `bg-gradient-to-r from-blue-500 to-red-500` for a
two-colour linear gradient. Replace `r` with `l`, `t`, `b`, `tr`, `tl`, `br`
or `bl` to run towards another edge or corner. Crepus also accepts literal
colours such as `from-[#ec565c] to-[#ffc65e]`. All three classes are needed.
Use `bg-gradient-radial` with the same stops for a circular gradient. It
starts at the centre and reaches the second colour halfway across the shorter
side. Clipping, rounded corners and borders work as they do on solid fills.

Give the box `shadow-xl shadow-[#16244299]` to cast a coloured shadow.
Crepus sizes are `shadow-sm`, `shadow`, `shadow-md`, `shadow-lg`, `shadow-xl`
and `shadow-2xl`. They set blur and downward offset in points to 2/1, 4/2,
6/3, 10/4, 15/6 and 25/8 respectively. The default colour is `#00000040`.
`shadow-none` disables the shadow.

`opacity-50` blends a box and all its children once at half strength.
Crepus takes percentages, including `opacity-12.5`, clamped to 0–100.
`invisible` sets opacity to zero. See [Groups.inui](examples/effects/Groups.inui).
Opacity, blur and transforms share a limit of eight nested groups. Inuit warns
and draws the ninth group's content without its group effects.

`rotate-12` turns the whole box clockwise by 12 degrees. `scale-150` enlarges
both axes by half; `scale-x-75` changes just the width. Crepus treats numbers
above 10 as percentages and smaller factors such as `scale-2` as multipliers.
Inuit scales before turning around `origin-center`, an edge (`origin-left`)
or a corner (`origin-top-left`). Siblings keep their layout positions. A
zero scale hides the subtree and removes its hit area. See the turned ticket
and scaled button in [turned.inui](examples/effects/turned.inui).

`blur-sm`, `blur`, `blur-md`, `blur-lg`, `blur-xl`, `blur-2xl` and `blur-3xl`
soften a box and its children together, with radii of 4, 8, 12, 16, 24, 40
and 64 points. Use `blur-[6px]` for a custom radius or `blur-none` to cancel.
Inuit rounds the scaled radius to device pixels. It warns and skips a blur
inside another blur or above 64 device pixels, keeping the content and its
opacity. The background behind the box stays sharp. See [Blur.inui](examples/effects/Blur.inui).

Combine `overflow-hidden` with `rounded-[32px]` or any of the corner classes
to clip children to a panel. Rounded lists and scroll views clip automatically.
Each ancestor keeps its own corners as the content moves. Taps outside the
curve pass through to the node underneath. The example clips a 320 × 160
picture to a 280 × 136 panel.

Draw the [example](examples/effects/Gradient.inui) with:

```sh
cargo run -p inuit -- render examples/effects/Gradient.inui --width 320 --height 544 --scale 2 --font examples/fonts/Geist-Regular.ttf --snap effects.png
```

## Consumers

- **Atlas** uses Inuit for its screens on desktops and phones.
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
