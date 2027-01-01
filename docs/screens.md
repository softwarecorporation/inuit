# Writing Inuit screens

## Bind a template to data

Run the [companion example](../README.md#run-the-companion) from the repository
root. In the commands below, `inuit` stands for `cargo run -p inuit --bin inuit --`.
Pass the path to a JSON file with `--context`, for example
`--context examples/companion/context.json`. The flag does not accept inline JSON.

The [template](../examples/companion/CompanionScreen.inui) binds each button
to one entry in the `items` array in [context.json](../examples/companion/context.json):

```text
list inset
  section
    span text-xl font-semibold
      "{title}"
    for item in {items}
      button @click="choose:{item.id}"
        span "{item.label}"
```

For an unordered list, use `ul` with `li` children. Each row keeps its
own styling and live bindings. Inuit does not add bullet characters.
Inuit refuses event handlers on `ul` and `li`. Put a button in a row
to handle a click.

Changing `item.label` changes what the button says. Changing `item.id`
changes the event the program receives. Use `input #search bind=query` for
an editable value, `textarea #notes bind=notes` for multiple lines, or
`type=password` to mask a field. The [search example](../examples/field)
includes a script that types into the field.

To reuse a component, put its `.crepus` file beside the template. Use
`include` or a tag with the file's name. The [include examples](../examples/includes)
show both forms passing a `key` prop to `tray-label`.
Use `include library.crepus#Tray` to select a named section. Supplied props
override that section's literal defaults. A class suffix such as `gap-{spacing}`
needs a constant value, not a live model path.
A default `slot` keeps the caller's bindings. Loop variables shadow props
with the same name. In the top-level file, `slot` names a sibling `slot.crepus`
component if one exists. Otherwise the built-in `slot` takes no attributes
and draws its fallback children in a stack. A scrolling `div`, `pre` or static
`motion` keeps its content stack inside the scroll container, so a row can
scroll vertically. In particular, `div overflow-y-auto` adds a scroll node
and one level to its descendants' positional paths. Use explicit IDs for
stable references. Responsive direction, gap and alignment apply to that
inner stack. Inuit refuses animation and event handlers on `motion`.

Live templates can compare numeric paths with each other or with signed
JSON numbers, as in `if {balance >= -0.25 && balance < 1.5e0}`.
Write a 64-bit ID as a plain integer to keep every digit in labels, actions
and comparisons. For example, `if {id > 9007199254740992}` matches
`9007199254740993`. A decimal point or exponent selects floating point.
Conditions treat `true`, `false`, `null`, `Null`, `none` and `None` as
Crepus literals even when the model has fields with those names.

For display-only text and containers with static classes,
`inuit_crepus::lower_snapshot(source, &data)`
evaluates [scoped declarations and branches](../examples/template-expressions).
Snapshots keep the direction of a `stack` and the container around a raw
text expression, even after the expression becomes a literal. Inside a
paragraph, a span around an expression keeps its inline style instead.
Call it again when the data changes. It rejects controls, handlers, bindings,
and includes.

For Crepus templates, `inuit render`, `inuit window` and `inuit ir --for-inuit`
call `inuit_crepus::lower_for_frame_at(path, &data)`. Plain `inuit ir` uses
Crepuscularity's own lowering. The frame commands use live lowering unless a
`let` or `default` declaration anywhere in the file requires a display
snapshot. Snapshots reject includes because included controls could
change while computed text stays frozen. Live files can include other live
files, but included files cannot declare locals. Lower again when the data
changes. Use `lower_for_inuit_at` to require a live template.

## Live declarations

`lower_for_inuit` and `lower_for_inuit_at` keep a read-only `let` or `default`
in the document. Pass the same document with new data on each frame.

```text
$: default name = "Guest"
$: let title = name.trim.upper
match {title}
  GUEST =>
    span "Welcome"
  _ =>
    $: let label = title
    span "Hello {label}"
```

In JSX use `<let-default name="name" value="Guest"/>` and
`<let name="title" value={name.trim.upper}/>`. A declaration reads the old
scope and changes only following siblings and their children. Each loop
iteration and selected arm has its own scope. `default` fills an absent name,
even when the fallback comes from another binding. An existing null, false
or empty string counts as present. A missing path yields null.

Use a string, boolean or null literal, or a dotted path to a scalar. Paths
can use string `trim` and `upper`, and `len` or `length` on a string or list.
String length counts Unicode characters. Numeric literals, arithmetic, calls,
collection-valued locals and writing through a local are unsupported. Live
lowering refuses declarations in included files and component libraries. Each
declaration encloses the rest of its block in View IR and counts toward the
depth limit. For other expressions use a display snapshot.

## Match a live value

Both forms below read `row.kind` each time the data changes. The first matching
arm wins. An unquoted `_` or a `case` without a pattern matches anything.
With no matching arm the screen keeps an empty column.

```text
match {row.kind}
  "file" =>
    span "File"
  _ =>
    span "Other"
```

```html
<match on={row.kind}>
  <case pattern="file"><span>File</span></case>
  <case><span>Other</span></case>
</match>
```

Use a string or boolean field, not a computed expression. Patterns are text,
not variable names. Numeric subjects fail live quoted comparisons. For numbers,
computed properties such as `name.upper`, empty patterns, list display strings
such as `[2 items]` or control characters other than newline and tab, use
`lower_snapshot`. Live lowering uses a column and one nested `if` per literal
arm. At most 21 literal arms fit. Enclosing elements and arm contents count
toward the same 48-level View IR limit, so fewer may fit.

## Progress

Use `progress value=62 max=100 label="Transfer"` to show how much work has
finished. The optional label sits above the bar. The bar uses the available
width, stays empty below zero and fills at or above `max`. The default value
is zero and the default maximum is 100. A maximum must be positive.
Use `progress value={amount + 5} max={total}` for live numbers. Each frame
reads the paths and adds the terms, so `amount` of 25 gives a value of 30.
Screen readers get the value clamped between zero and `max`. A missing or null
path uses the default for that field. Finite numeric strings work as numbers.
Other live arithmetic fails at lowering. Width and height size the whole
control. The track itself is 8 points high.

By design, a `progress.crepus`, `picker.crepus` or `tabs.crepus` beside the
current template takes precedence over the corresponding built-in tag.
Inside that component file, the same tag refers to the built-in control.
Inuit refuses the screen if the component does not read every prop supplied
at the call site or if the caller supplies children without a slot to take
them. A slot cannot forward `tab` children into a wrapper's built-in `tabs`.
For example, adding `tabs.crepus` beside a screen that uses `tabs bind=page`
with `tab` children makes Inuit refuse that screen. Put the `tab` elements
directly inside the component's built-in `tabs` instead.

An indented `"{caption}"` supplies a live label. With `label="{caption}"`,
a missing path leaves the label empty.
A present value must be a string, and the binding must be a path.
A bar accepts text only as a child. Numeric constants such as `{(25)}`
are evaluated when the template is read.
`progress :value=30` and `progress value=30` draw the same bar. Progress,
pickers and tabs accept `aria-label` and read sizes such as `w-[{width}px]`
and `h-[{height}px]` from each frame.
See [the Crepus example](../examples/controls/progress.crepus).

## Picker

```crepus
picker bind=mode
  span value="matrix" "Matrix"
  span "Stalwart"
```

With `{"mode":"stalwart"}` the second segment is selected. Crepus derives
`stalwart` from the label when there is no `value`. An empty picker has no
buttons. A disabled picker still displays the selection but sends no events.
A picker without a binding or change handler disables its buttons. Each
option needs a unique key. Use `label` or `aria-label` to name the group.
The selected option or tab exposes `Selected` as its accessibility value,
including when an unknown tab key opens the first panel.
A tap reports the option value as `key` and the `@change` handler (by default
the binding path) as `event`. Set the bound string to that key in the next
frame to change the selection. See [the example](../examples/controls/picker.crepus).
Use `option value={mode_value} label={mode_label}` to read both strings
from the current frame. A tap reports the resolved value. `:value="manual"`
sets the same key as `value="manual"`. The picker reads `w-[{width}px]`
and `h-[{height}px]` from the current frame, too.
Instead of `label`, indent `"{mode_label}"` under the option. Option values
must be strings: `value={("a")}` is equivalent to `value="a"`.
With no explicit value, a live caption of `Fast I/O` gives `fast_i_o`.
Supply a value when the key should stay the same as the caption changes.
If a nonblank label produces no ASCII letters or digits, its key is the
original zero-based position, such as `#1`. A blank implicit label or an
unresolved or blank explicit value leaves the option out of that frame.
An empty or stale selection checks no button.

## Tabs

```crepus
tabs bind=page
  tab value="photos" label="Photos" icon="photo.on.rectangle"
    div "Photos screen"
  tab value="files" label="Files"
    div "Files screen"
```

Set `page` to `files` to show the Files panel. A missing or unknown value
opens the first available panel. A blank or unresolved key omits the tab
and its panel for that frame. With no remaining tabs there are no choices
or panels. As with a picker, the caller handles the reported key and updates
the binding. Without a binding or `@change` handler, the buttons are disabled.
Tab keys must be distinct after the frame resolves the bindings. Both pickers
and tabs require a plain binding path such as `views[0].page`.
`disabled=true` prevents tab changes. The [example](../examples/controls/tabs.crepus)
keeps the platform icon name in View IR; Inuit draws the text label only.
`tab value={tab_value} label={tab_label} icon={tab_icon}` reads all three
strings from the frame before choosing the active panel.
Without a `label` attribute, the first direct text child of a `tab` or `page`
also names the tab. The text stays in the panel. If `value` is absent, the
caption supplies the key: both `"Files"` and `"{caption}"` with `caption`
set to `Files` give `files`. A nonblank caption with no ASCII letters or
digits uses `#` and its original zero-based position, even if earlier tabs
are missing. Bound option and tab values must resolve to strings. A number
or boolean causes the frame to fail.
Write options and tabs as direct elements. Both Inuit and native Crepus
ignore control flow directly inside a picker or tabs container.

## Pictures

Use `image href="noon.svg"` for a local file or `image href={photo}` for a
bound source. Paths resolve relative to the template. Inuit reads PNG, JPEG,
SVG, and base64 data addresses without fetching network resources. See the
[picture examples](../examples/pictures) and [path masks](design/inauguration.md#path-masks).

The [SVG reader](../crates/inuit-image/src/svg/mod.rs) accepts UTF-8 XML
without a DTD, up to 64 levels deep and 256 attributes per element. The host
rasterizes the image at the screen scale. It skips unsupported subtrees,
including text, scripts, filters, and external images.

For a monochrome icon in a caller-built scene, keep one `inuit::SvgMask::decode`
result per source and scale. Put `mask.page()` in the mask pages and add
`mask.blit(page_index, [x, y], clip, color)` to the records. The origin and
clip use device pixels. The mask uses the final SVG alpha, not the brightness
of its colours. Ordinary `image` elements keep their original colours.

If only the `0xRRGGBBAA` tint changes, update the record and reuse the mask,
page mark and repaint history. If the source or scale changes, decode a new
mask and update the page mark for backends that use it.

- For direct software repaint, if samples may have changed at the same mask
  index, pass `previous = None` on the next call to `inuit_soft::repaint`,
  `repaint_with_scratch` or `repaint_region_with_scratch`, even if the page
  dimensions are unchanged. These functions do not read page marks.
- For `ScrollCache`, change the `revision` passed to `repaint` or call
  `invalidate()` before replaying the replacement.

During decode the RGBA picture and one-byte-per-pixel mask coexist. If the
mask reservation fails, `decode` returns `ImageError::NotSupported`. Keep
the previous mask until the replacement succeeds.

- Set `width`, `height`, and `viewBox` on the root. Missing dimensions come
  from the view box or default to 300 × 150. Use numbers or `px`. The default
  fit is `xMidYMid meet`. Use `preserveAspectRatio="none"` to stretch.
- Nest groups with `g`. Use `rect`, `circle`, `ellipse`, `line`, `polyline`,
  `polygon`, or `path` with absolute or relative M, L, H, V, C, S, Q, T, A,
  and Z commands. Transforms include `translate`, `scale`, `rotate`, `skewX`,
  `skewY`, and `matrix`. Angles are in degrees.
- Set fills and strokes with presentation attributes or inline `style`.
  Use `fill-rule="evenodd"` for holes. Strokes accept width, cap, join, and
  miter limit. Group opacity applies after the group paints its children.
- Use `url(#id)` for a `linearGradient` or centred `radialGradient` in a
  top-level `defs`. Gradients accept stops, `gradientTransform`, and either
  object bounding box or user space coordinates. Outside the gradient,
  `spreadMethod="pad"` holds the end colours by default. Use `repeat` to
  restart the gradient or `reflect` to reverse every other interval.
  Set `href="#base"` (or `xlink:href`) to borrow another gradient's stops
  and attributes. Local stops replace the whole list. Each attribute can
  override its own default. Inuit follows up to 64 definitions including
  the first, stops at cycles or missing IDs and never loads external files.
  A stop with `stop-color="currentColor"` uses the nearest `color` on the
  stop, its original gradient, its `defs` or the root `svg`, defaulting to
  black. Borrowing stops does not recolor them.

### Offline pictures for embeds

`lower_for_inuit` and `lower_snapshot` refuse embeds that need a host
surface. To show a still picture instead, call
`inuit_crepus::lower_snapshot_with_surfaces(source, &data, &surfaces)`.
The [indented embed](../examples/template-content/embed.crepus) and
[markup island](../examples/template-content/island.crepus) both use
`card.html` with `adapter="webview"`.

Supply one `OfflineSurface` per distinct source on the selected branches.
Its `src` must match exactly. Inuit never opens the name as a file or URL.
Only `webview` without extra props qualifies. A missing or duplicate source
is an error.

Set `width` and `height` to positive pixel counts and `rgba` to tightly
packed rows of straight RGBA bytes. Pass the returned View IR and picture
context together to `Host::frame` in place of the original data. Inline
pixels take space in the JSON reader's arena. Use `Host::with_room` for
larger pictures.

Each pixel occupies one layout point. A smaller parent can clip the picture
with `overflow-hidden`. The picture has no actions, focus or live web content.
Lower a new snapshot to change the pixels.

## Perspective meshes

Open [mesh.inui](../examples/effects/mesh.inui) to try two buttons that cross
in depth. Click left of the crossing for `port` and right for `starboard`.
Reversing the children changes only exact depth ties.

```sh
cargo run -p inuit --bin inuit -- window examples/effects/mesh.inui \
  --font examples/fonts/Geist-Regular.ttf
```

Give a stack `mesh-3d`, a width and a height. Use a uniform corner radius
to round the viewport. Each direct child is a leaf button, stack or spacer
with an opaque background and one or more `triangle-[ax,ay,az,bx,by,bz,cx,cy,cz]`
classes. The box holds up to 64 triangles across all children. Put transforms
and opacity on the stack that owns the camera. Give buttons a label for screen
readers. Children supply the geometry, colour and action, without a 2D face.

The camera sits at the origin and looks along positive z. Positive x goes
right and positive y goes down. The default `camera-[1,1,16]` sets the focal
factor, near plane and far plane. At z = 1 with this camera, one unit spans
half the shorter side. Doubling z halves the size. The focal factor and near
plane must be positive, and the far plane must exceed the near plane.
Each coordinate and camera value must be finite and between −4096 and 4096.

Both sides of each triangle draw. The nearest face between the two planes
owns the pixel and receives its tap. A button with no winning pixels in the
clipped mesh drops out of Tab order. A later 2D sibling still paints and
receives pointer input in the usual order. See [how the camera works](design/architecture.md#perspective-inside-one-box).

## React input

Give `inuit ir`, `render` or `window` a `.jsx` file and the default component's
props as a JSON object. For example:

```sh
inuit render examples/react/rows.jsx --context examples/react/rows.json --tree rows.tree.json --snap rows.png
```

[Rows](../examples/react/rows.jsx) defines `Row` beside the default function:

```jsx
function Row({ name, onClick }) {
  return <button onClick={onClick}><span>{name}</span></button>;
}
```

`<Row key={row.id} name={row.name} onClick={onPick} />` takes `onPick` from
[the program data](../examples/react/rows.json). Its value `"pick"` names the same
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
`<React.Fragment key={…}>` and object literals — with quoted keys and
`{ key }` shorthand — and spreads. A later prop
wins over an earlier one, and a spread of `null` or `false` adds nothing, as
in React. A fragment key names its single host root, as a component key does.
An explicit fragment renders its `children` prop where it stands and refuses
any other prop by name; a component, parameter or row named `React` shadows it.
Nested JSX replaces an explicit
`children` prop even when a condition hides the nested child, before the
prop's value is inspected; with no nested JSX a host renders the scalars of
that prop, as a component and a fragment do, and an array or object in the
prop is refused where the value stands: at the expression of a direct
`children` attribute, or at the tag when the prop arrived through a spread,
was overwritten by one, or carries an unnamed value. Indenting JSX
keeps the spaces around `{name}` in `Hello {name} today`. [Card](../examples/react/card.jsx)
shows `children`, `className` with Crepus utilities and `style`. [Groups](../examples/react/groups.jsx)
spreads props over and inside `React.Fragment`, in both orders, and leaves out
`null` and `false` spreads. [Spread](../examples/react/spread.jsx) spreads
over a host with a quoted key, a shorthand and a `children` prop. Styles accept
`#RRGGBB` for `color` and `backgroundColor`, and nonnegative integer points
for `width`, `height`, `minWidth`, `maxWidth`, `minHeight`, `maxHeight`,
`padding`, `borderRadius` and `fontSize`. For example, `style={{minWidth: 0,
maxHeight: 48}}` sets the same bounds as `min-w-[0px] max-h-[48px]`.
Percentage strings are not accepted for these bounds.
The reader accepts whole numbers in decimal and exponent notation: `12`,
`12.0` and `1.2e1` set the same radius. `fontWeight` takes an integer from
1 to 1000. See the [style tests](../crates/inuit-crepus/tests/web_hosts.rs).
Use Crepus text tags, `div`, `view`, `group`, `section`, `list`, `scroll`,
`hstack`, `vstack`, `zstack` and `button`. A boolean path can guard JSX with `&&`.
`rows.map(row => <Row key={row.id} … />)` follows array order. The row
parameter hides a same-named component parameter only inside the map. Each key names
one host root and must be unique among siblings. Use letters, digits, `_` or
`-` for IDs, keys and actions. Numeric keys `1`, `1.0` and `1e0` all name
the same row as `"1"`. The string `"01"` names a different row.

This subset excludes imports, hooks, classes as components, member component
tags other than `React.Fragment` (so `<Fragment>` and `<Foo.Bar>` are refused),
arbitrary calls, inline event functions, arithmetic, string escapes, entities
and general CSS.
The reader reports a line and column. Run `sh crates/inuit-crepus/tests/cli-react.sh target/debug/inuit`
to compare both trees and PNGs with the paired Crepus templates.

## Overlapping controls

These examples assume start alignment and start justification.
In a column, `-mt-4` moves the child and its following siblings up. A
negative bottom margin moves only the following siblings up. In a row,
the same rules apply to the left and right margins. A top margin in a
row changes the child's vertical position without shifting siblings along
the row.

Where siblings overlap, the later one paints on top and receives taps.
You can scroll to the far edge of an earlier, larger child through a
wrapper unless the wrapper clips its content or scrolls independently.
Crepus ignores negative padding classes and keeps the last valid padding.

Give `zstack` a fixed width and height. Each child starts at the same padded
corner. Use nonnegative `ml` and `mt` offsets to position it independently.
Later children paint on top and take taps where they overlap. Add
`overflow-hidden` to crop both drawing and taps at the stack edge.

```text
zstack w-[336px] h-[208px] overflow-hidden
  img src="{landscape}" ml-[16px] mt-[8px] w-[352px] h-[176px]
  button @click="directions" mt-[128px] w-[200px] h-[64px] "Lake trail"
```

[Overlay.inui](../examples/overlay/Overlay.inui) puts both controls in a scrolling page.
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

[Grid.inui](../examples/grid/Grid.inui) lays seven tiles in four columns and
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

## Fonts and text

A screen is drawn with the font of `--font`, a TrueType or OpenType file, and
with the system font when none is named. A variable font gives every weight
itself, as `examples/fonts/Geist[wght].ttf` does. A font that is not variable
draws its weights of 600 and above from `--font-bold`, when one is named, and
the other weights from `--font`. Text of the monospace family is drawn with
`--mono`. The fonts under `examples/fonts` are under the SIL Open Font
License, and `examples/fonts/README.md` says where each came from.

For [variable text](../examples/typography/Specimen.inui), try
`span font-[537] wdth-[85] slnt-[-9] opsz-[32] tracking-[-0.5px] "Waterline"`.
Weight accepts integers from 1 to 1000. Width is a percentage, slant is in
degrees and optical size is in points. `italic` and `not-italic` set `ital`.
The font decides which axes exist and how far they move. Use a font with
all four numeric axes, such as Roboto Flex, for the 460 × 308 specimen.
Tracking adds signed space between clusters, including in static fonts.

For `font-serif`, call `host.set_serif_font(bytes, index)?` or lend the
font to `host.borrow_serif_font(&bytes, index)?`. Both select the same face
for [whole paragraphs and inline spans](../crates/inuit/tests/serif.rs). For a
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
see [five examples compared with HarfBuzz](../examples/shaping/README.md).
There is no vertical layout or language-specific feature selection.

Host fields use UTF-8 positions. Arrows follow visual grapheme order. Taps on
shaped text keep a mark with its base and split a ligature's advance evenly
between its letters. A selection draws a rectangle for each visual run on
each line, leaving unselected letters between the runs untouched.
On both host and guest, Backspace and Delete first snap selection ends to
whole graphemes. A selection that collapses inside a joined emoji acts
like a single caret.

On hosts, [nested spans](../examples/inline/paragraph.inui) can change weight,
family, size and colour within one paragraph. The parts of a `text` node
inherit the enclosing style. Bindings resolve before Inuit counts UTF-8 bytes.
An inline `a` keeps its text in the paragraph. Each of its parts, including
nested spans and bindings, carries the same paragraph-local `link` number
as a string and an `onClick` action (`@click` takes precedence over `href`).
The paragraph wraps as a whole. Each line shares a baseline and leaves room
above and below it for the largest ascent and descent on that line. A host
can supply the paragraph's `caret` and `anchor` in [the field state](../examples/inline/context.json).
These are display positions, not an editable multiline field.

Try the same paragraph in [indented](../examples/inline/links.inui) or
[HTML](../examples/inline/links-html.inui) form. The [tap script](../examples/inline/tap-links.json)
hits both lines of the guide, each half of `EastWest`, then the red link.
The host reports `/guide` twice, `/east`, `/west` and `show:delays` as events.
The program decides how to open a destination. Tab and Shift+Tab visit each
anchor once, even when it wraps or changes style. Enter activates the link.

```sh
cargo run -p inuit --bin inuit -- render examples/inline/links.inui --width 410 --height 230 \
  --scale 2 --font examples/fonts/Geist-Regular.ttf --script examples/inline/tap-links.json
```

Space builds without `atlas` or `shaping`. Its `SingleFace` measurer keeps
the paragraph's face, weight and axes. Each part can change
[font size and letter spacing](../crates/inuit-abi/tests/rtl_marks.rs#L24-L46) or
[foreground colour](../crates/inuit-abi/tests/cache.rs#L7), including when a
binding moves the boundary without changing the words. When the caller sets
`inuit.focus` for an inline link, Space [underlines each wrapped line](../crates/inuit-abi/tests/cache.rs#L83)
in the link's colour. Activation still needs the host. Fields and focused
links [reuse cell storage for shaping](design/guest-cache.md) when
the paragraph has no line limit.
Space uses the first paragraph's direction for alignment and arrow keys.
Single-line Hebrew fields keep numbers in reading order and move the caret
with the selected glyphs. They use the font's [Hebrew anchors](../crates/inuit-abi/tests/rtl_marks.rs)
for vowel points and dots, but do not substitute alternate letters or ligatures.
[Single-line fields](../crates/inuit-abi/tests/field.rs) can also mix unmarked
Hebrew words and ASCII words separated by spaces, as in `A א B`.
Inline labels can mix unmarked Hebrew with either ASCII letters or ASCII
digits across lines. Spaces separate numbers, and each number reads left
to right. An ellipsis appears at the reading end of the last visible
line, outside the links. This also works for printable ASCII labels such
as `Item-04` and `1.2.3` when the font supplies an ellipsis. Space places zero-advance
marks using the font's mark-to-base and adjacent mark-to-mark anchors.
Space draws `e` plus a combining acute as `é` when the font has that glyph,
even if it also has a separate accent. [Selection and inline colours](../crates/inuit-abi/tests/cache.rs)
still use the original byte offsets, even after directional controls.
Other missing nonspacing marks add no width. A mark stays with its base
even when the base alone exceeds the row.
Arabic reads correctly on a host with an Arabic font, **not yet in Space**.
HarfRust builds without `std` but needs a global allocator. The guest needs
a shaper and bidi resolver that work entirely in memory the caller lends.

The host atlas paints [colour glyphs](../crates/inuit-text/tests/fixtures/colour/screen.inui)
on first use, from either the main font or a fallback. It reads COLR v0
layers with CPAL palette zero (black for foreground), CBDT PNG and BGRA
strikes, plain or gzip SVG in Inuit's SVG subset, and PNG or JPEG in `sbix`.
The font still sets the advance. Software and Metal draw the same untinted
picture. For COLR v1 fonts such as Android's Noto Color Emoji, the atlas
also reads transformed glyph layers with solid, linear or radial fills.
It supports `SourceIn` over an unbounded solid backdrop: the backdrop's
alpha applies once to the combined source, including overlapping shapes.
The atlas accepts up to eight non-nested groups per composite glyph. For
129–256 painted layers it checks the size before allocating masks: at most
256 pixels per em, 512 segments per outline, 1,048,576 total mask pixels
and a combined extent of 1024 × 1024 pixels. Larger composites fall back
as a whole. If a 129–256 layer composite runs out of caller scratch, the
atlas releases its temporary masks and tries the glyph's SVG. It caches
the first successful picture at that size, even if a later frame has more
scratch. Without a decodable SVG it returns the original `Full`. Smaller
supported composites still return `Full` directly on exhaustion.
For other composites, nested glyph clips or sweep gradients,
it skips the whole COLR drawing and tries SVG, bitmap, then outline. TIFF
and PDF strikes remain unsupported.

Less scratch can cost more host heap and change the pixels. On Linux x86-64,
the first 4× software frame with the Noto Color Emoji 2.055 lizard at 128 px
peaked at 28.9 MB of additional heap with 512 KiB of scratch (SVG), versus
1.5 MB with 4 MiB (COLR). These figures count live allocation requests above
the pre-frame baseline, including the software buffer, not process memory.
The freestanding guest builds masks in caller memory without this decoder.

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
field, [clicking before the first letter](../crates/inuit/tests/composition_tap.rs)
clears the selection so the next character goes at the start.

In a replay, `{"key":"search","press":"alt+right"}` moves to the end of
the next word. Add Shift (`alt+shift+right`) to select that range instead.
[Inauguration](../inaug/input/edit.in) walks whole graphemes for these moves.
The [word movement test](../crates/inuit/tests/typing.rs) covers both directions.

## Accessibility and control paths

Give a button or input a spoken name with `label="Search files"`. A button
with an empty body or only `let` and `default` declarations shows the label
centered unless you set its alignment. A declaration inside the button cannot
shadow a name in its `label` attribute. Inuit still checks the declaration's
value on each frame, even on a mesh button. The label follows responsive text
alignment, line limits and overflow. Padding and margins apply once, to the
button. A mesh button keeps only the spoken name.
Inuit trims outer whitespace each time
it reads a bound label, but preserves it in ordinary text. `label="{name}"` displays the
braces literally, while `label={name}` reads the current name. Without a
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
Set `style.htmlFor` on a text label or label group to the control's `style.id`.
If the group has no name and its only child is a text node, the group uses
the child's trimmed, nonblank name. The reader gets the link in both
directions. `style.ariaLabel` takes precedence over a
linked label. A field reports its current value separately from its name,
with secure values masked. `style.formValue` supplies the initial value when
the binding is absent.

AppKit uses the semantic `role`, `required` state and range (`formMin`,
`formMax`). Its help text gives `invalid` state and `formStep`. The
[accessibility export](design/abi.md#reading-accessibility-records-on-a-phone-or-in-a-guest)
also includes `inputType` and `formName`. Give repeated buttons distinct
actions, such as `open:{row.id}`, so a queued reader action follows a row
that moves. A held pointer works differently: if another keyed row moves
under it, releasing the pointer activates neither row.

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

## Keyboard and touch input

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
Send the whole object even when editing one label. If several valid updates
arrive before the next frame, the last one wins.
For new data or typing, `ScreenFrames` resolves bindings again, then reuses
rectangles, text and records where the subtree and its placement still match.
A wider label can move its neighbours. A new node count, size or scale starts
a full layout. [The architecture](design/architecture.md) describes what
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

The [panel example](../examples/panel/Panel.inui) shows three commands at a
time. Move the pointer over a row to see `hover:bg-[#354d77]`, scroll with
the wheel, or use the arrow keys. The host chooses the row and calls
`handle.scroll_into_view("results[4]")` to reveal it by key.

## Adaptive classes

Use a width prefix to start a utility at a minimum viewport width in points.
The boundary counts: `sm:` applies at 640 points on both 1× and 2× screens.

For `div`, `motion` and `pre`, Inuit refuses `sm:overflow-x-auto` or `sm:overflow-y-auto`
on its own because a variant cannot add a scroll container to the element tree.
Putting `overflow-x-auto` on the base element instead enables horizontal
scrolling and clips both axes at every width, even below 640 points. Content
outside the vertical bounds stays out of reach. A variant such as `sm:flex-row`
can still change the layout inside the scroll container.

| Prefix | `sm:` | `md:` | `lg:` | `xl:` | `2xl:` |
|---|---:|---:|---:|---:|---:|
| Minimum width | 640 | 768 | 1024 | 1280 | 1536 |

```text
div gap-2 sm:flex-row sm:gap-4 bg-white dark:bg-black
  span text-black dark:text-white "Field recordings"
  button #export disabled={locked} bg-blue-600 dark:sm:bg-blue-400 hover:bg-blue-500 disabled:bg-gray-400
    "Export audio"
```

Set `{"inuit":{"appearance":"dark"}}` in the context to select `dark:`.
`light:` applies for `"light"` or if appearance is missing or unknown. The
host supplies this value. Inuit never reads a palette name or the OS setting.

Inuit applies base utilities first, then matching widths from narrow to wide,
then the matching appearance and its widths. `dark:sm:` and `sm:dark:` mean
the same thing. Within a group, normal utility order applies. Hover, focus
and press override the result. A disabled control uses its disabled style
instead. Put adaptive prefixes before `hover:`, `focus:`, `active:` or
`disabled:`. A focused button keeps keyboard focus when crossing a
breakpoint and picks up the new focus style without another Tab.

These variants style individual nodes, not fragments inside a text run.
Use `inuit ir --for-inuit` to keep them in View IR. Each `adaptive` entry
contains a complete presentation for a minimum `tier` (0 through 5) and
an optional `dark` flag. Children, actions and bindings stay on the node.
The host and guest supply the logical width when reading the tree. A direct
`read_view_ir` call can pass `inuit_core::lower::Viewport { width, scale }`
instead of just a scale, which selects the narrowest tier.

## Styling controls and groups

A held button or input darkens its background by 12%. A clear control
darkens its hover fill or uses 15% black if it has none. Use
`active:bg-[#394665]` to choose the pressed style instead.
Leaving the button cancels the click. A button
or input with `disabled` or `disabled={locked}` shows its `disabled:`
classes instead, for example `disabled:bg-[#29293c]`. It takes no focus,
typing or taps. A host can replay `{"press-down":"save"}` and
`{"press-up":"save"}` with one `inuit::PressScript` per script.

In either Crepus syntax, `div disabled={locked}` disables the controls
inside it when `locked` is true. The same rule applies to `view`, `group`,
`hstack`, `vstack`, `zstack`, `section`, `list` and `scroll`. In a loop,
`disabled={row.locked}` applies per row. The container's `disabled:` classes
style the container itself. A class alone does not disable it.

An input that names no background is filled with `#f4f4f5`. When its text is
light and it sits on a dark surface, give it `bg-transparent`: nothing is then
filled over the surface inside it. The
[dark field example](../examples/dark-field/README.md) shows it with a
placeholder and with a query.

For a joined choice, use an `hstack gap-0` and give the three buttons
`rounded-l-[5px]`, `rounded-none` and `rounded-r-[5px]`. `rounded-lg`
sets all four corners of a box. Insert `t`, `r`, `b`, `l`, `tl`, `tr`, `br`
or `bl` before the size to set one side or corner. The last class that
names each corner wins, so `rounded-lg rounded-bl-none` squares only the
bottom left.

Use `border-2 border-dashed border-[#465950]` for a dashed border. The
pattern restarts on each square side and continues around rounded corners.
`border-solid` switches back to a continuous line. Neither style sets the width.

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
`invisible` sets opacity to zero. See [Groups.inui](../examples/effects/Groups.inui).
Opacity, blur and transforms share a limit of eight nested groups. Inuit warns
and draws the ninth group's content without its group effects.

`rotate-12` turns the whole box clockwise by 12 degrees. `scale-150` enlarges
both axes by half; `scale-x-75` changes just the width. Crepus treats numbers
above 10 as percentages and smaller factors such as `scale-2` as multipliers.
Inuit scales before turning around `origin-center`, an edge (`origin-left`)
or a corner (`origin-top-left`). Siblings keep their layout positions. A
zero scale hides the subtree and removes its hit area. See the turned ticket
and scaled button in [turned.inui](../examples/effects/turned.inui).

`blur-sm`, `blur`, `blur-md`, `blur-lg`, `blur-xl`, `blur-2xl` and `blur-3xl`
soften a box and its children together, with radii of 4, 8, 12, 16, 24, 40
and 64 points. Use `blur-[6px]` for a custom radius or `blur-none` to cancel.
Inuit rounds the scaled radius to device pixels. It warns and skips a blur
inside another blur or above 64 device pixels, keeping the content and its
opacity. The background behind the box stays sharp. See [Blur.inui](../examples/effects/Blur.inui).

Combine `overflow-hidden` with `rounded-[32px]` or any of the corner classes
to clip children to a panel. Rounded lists and scroll views clip automatically.
Each ancestor keeps its own corners as the content moves. Taps outside the
curve pass through to the node underneath. The example clips a 320 × 160
picture to a 280 × 136 panel.

Draw the [example](../examples/effects/Gradient.inui) with:

```sh
cargo run -p inuit --bin inuit -- render examples/effects/Gradient.inui --width 320 --height 544 --scale 2 --font examples/fonts/Geist-Regular.ttf --snap effects.png
```
