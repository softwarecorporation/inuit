# Native Inauguration apps

The [counter](../../examples/window/), [studio](../../examples/studio/) and
[trail list](../../examples/trails/) use one local Cargo dependency and import
`inuit.in`. Run from the Inuit root.
`in build` links the renderer into the native executable. The app needs no Rust
source, renderer process or JIT. The [native check](#check-the-native-apps)
requires the Inauguration engine by default.

Use `inuit_window(path, width, height, initial, view, update)` on the main thread.
`view(state: Int) -> void` calls `inuit_number`, `inuit_text` and `inuit_flag`
with the field names used in the template. Each synchronous view starts with
an empty object. `inuit_flag("active", state == 1)` binds a `Bool` for
`if {active}`. A false flag is present as JSON `false`; omit the call to leave
the field absent. Only the C bridge uses an `Int` bit (0 or 1).
`update(state: Int, event: String) -> Int` receives a named action and returns
the next state. The event is borrowed only until the callback returns.

`inuit_snapshot(path, output, width, height, scale, state, view)` uses the same
view. For an existing JSON object string, use `inuit_render_file(path, context,
output, width, height, scale)`. Both write PNGs. Dimensions and scale are positive
integers. Window and render calls return 0 on success, 1 for an input or host
error, or 2 for a caught Rust panic. Use trusted templates.

The binding uses the x86-64 GNU/Linux compiler's eight-byte length-prefixed
String ABI. The package embeds the examples' Geist
Regular font. It supports one integer state, scalar fields, lists of records and named events,
not arbitrary event payloads. It reads the template at startup.

## Bind a loop

The [trail example](../../examples/trails/trails.in) supplies typed `Trail`
records to the existing `for item in {items}` loop in
[CompanionScreen.inui](../../examples/companion/CompanionScreen.inui).
In `view`, call `inuit_rows("items")`, then `inuit_row()` for each record.
`inuit_text`, `inuit_number` and `inuit_flag` set fields on that row. `inuit_end_rows()`
returns to the enclosing row or the root object. With no rows, the loop gets an empty list.
After `inuit_row()`, call `inuit_rows("children")` to supply `for child in {item.children}`.
Close that list before writing more fields on `item`. The context allows 23 levels
of records and an empty list inside the last record. Templates have their own
depth limit. Missing rows, excessive depth and unmatched starts or ends fail the whole view.

Build `examples/trails/main.in` for the window or `examples/trails/snapshot.in`
for three PNGs. Click the first row twice: Cedar Creek moves down, then Ridge
Loop clears the list. The template uses the trail ID, not the row index.

## Declare actions

Build [declared.in](../../examples/trails/declared.in) instead of `main.in`
to run the same trail list without an event switch. Pass `declare() -> void`
as the last argument of `inuit_declared_window(path, width, height, initial,
view, declare)`. The binding runs it once before opening the window.

```in
fn declare() -> void {
  inuit_on_text("choose:17", "choose", "Cedar Creek");
  inuit_on("choose:42", "clear");
  inuit_text_action("choose", choose);
  inuit_action("clear", clear);
}
```

`choose(state: Int, trail: String) -> Int` receives the declared literal,
not a parsed event. `clear(state: Int) -> Int` receives only the state.
Both return the next state for the same `view`. The binding copies the
names and literal during registration. Borrow the text only during the call.

Each layout checks every nonempty event for an exact, unique binding and
export with matching argument count. An invalid initial layout or unavailable
handler engine returns 1 before the window opens. With `INUIT_INAUGURATION=off`,
use the original `inuit_window` explicitly. Declared windows never fall back
to parsing event lines.

## Trusted native boundary

Pass function names, never numbers. The `.in` compiler rejects function types
such as `fn(Int) -> void` and accepts even mismatched functions in `Int` slots.
The binding rejects null callbacks with status 1 before opening a window or
writing a snapshot. It cannot validate a nonzero address or its signature.
An invalid address or mismatched callback can cause undefined behavior.
Use exactly the callback signatures above, with the native C calling
convention. No callback may throw or unwind. Keep their code live until the window
closes or the snapshot returns.

Every input String must point to one live, readable allocation containing an
eight-byte little-endian unsigned byte length and that many UTF-8 bytes, with
no terminator required. Keep the buffer immutable through the entire call,
including a blocking window call. The binding rejects null inputs, invalid
UTF-8 and lengths over 64 MiB, but cannot check the allocation's extent.
The binding owns the event buffer in the same format. Read it only during
`update`; never retain, modify or free it. Field setters copy their arguments
while `view` runs.

## Check the native apps

On x86-64 GNU/Linux, install Cargo, Xvfb, xauth, xdotool, ImageMagick 7 and jq.
The tested pairing uses two source builds of `in`. Put the engine compiler
(`f65ca486`) first on `PATH` for Cargo. Set `IN_BIN` to the absolute path of
the application compiler (`1a7ec686`) for the examples and callback probe.
From the Inuit root, run:

```sh
CARGO_BUILD_JOBS=6 INUIT_INAUGURATION=required cargo build --locked -p inuit --bin inuit
xvfb-run -a -s '-screen 0 640x480x24' bash bindings/inauguration/check.sh
```

For a display-free check, build the same CLI and run
`bash bindings/inauguration/check.sh --headless` with `jq` and `timeout` on
`PATH`. It links the window programs, runs the callback probe and compares
the snapshots against the CLI in `${CARGO_TARGET_DIR:-target}/debug`.
It skips native clicks and window captures. On Apple Silicon, the application
compiler must emit `PAGE21` and `PAGEOFF12` relocations for callback addresses.
The unpatched 0.9.323 compiler emits a branch relocation and fails to link.

To test the Rust fallback, set `INUIT_INAUGURATION=off` on both commands.
The application compiler still builds the `.in` programs.

The check compares native window pixels after each click and headless PNGs
against `inuit render`. It checks that clicks follow the trail ID after a
reorder in both window APIs and rejects missing exports, duplicate exports,
argument mismatches, null actions and malformed lists. It also exercises UTF-8 paths, labels and events, a
missing template, invalid JSON, a non-object context, an invalid size and
each null callback position independently.
