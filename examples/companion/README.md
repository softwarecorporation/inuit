
# Atlas trail guide

Open `CompanionScreen.inui` to change the layout and styling. The five routes
and actions come from `context.json`. The standalone CLI builds the same
context from `screen.jsonl`. Use `tap-items-1.json` to pick the second row.

## Run the companion from Inauguration

The [package](native/inauguration.package) declares the local `inuit-host`
Rust crate. `in build` links it into [replay.in](native/replay.in). The app
passes a 390 × 844 viewport at scale 2 to the
[replay binding](../../bindings/inauguration/guest/replay.in), which packs
the four inputs together and lends the unused space to
`inuit_host_replay` for the PNG, tree and events. The bundled tap takes
one call. Only a short buffer triggers a second call with the exact sizes
the [host ABI](../../docs/design/hosted.md) reports. The program launches
no renderer process.

On Apple Silicon, keep the usual engine compiler on `PATH`. Set `IN_BIN`
to a separate build of Inauguration with [native Rust packages](https://github.com/softwarecorporation/inauguration/blob/0c0b90ff089f8dc9a143010b06d828fd0b4a1db6/docs/in-language.md#rust-crates-in-native-packages).
The Mac CI compiler alone leaves `inuit_host_replay` unresolved. Pass the
file explicitly: an application `entry` in the manifest also reaches nested
static-library builds on that compiler.

```sh
cargo build --locked -p inuit --bin inuit
sh examples/companion/native/check.sh
```

The check taps **Ridge map** by position and compares all three outputs
with the CLI's keyed tap. It uses Python 3 to pad the inputs until only four
bytes remain and checks the retry against the same outputs. The program
reads a JSON array of steps on stdin,
the template, context and font on descriptors 3–5, and writes the PNG and
tree to 6 and 7 and event lines to stdout. Each text input must be shorter
than 64 KiB and the font shorter than 1 MiB. This example uses a hosted
allocator. The freestanding guest does not link it.

## Encode a snapshot directly in Inauguration

The [snapshot package](snapshot/inauguration.package) imports `inuit-abi`
and `inuit-inaug` as Rust crates. [main.in](snapshot/main.in) passes the
same viewport to the [snapshot binding](../../bindings/inauguration/guest/snapshot.in).
It reads View IR, context and font on descriptors 3–5, packs the three
byte slices together and lends the aligned remainder to layout.
Once rendering succeeds, [PNG encoding](../../inaug/image/snapshot.in)
can overwrite the inputs and use the full 1,152 KiB. If either stage runs out
of room, it retries that stage with 8 MiB before writing to stdout.
It does not link `inuit-host`. The CLI prepares the View IR before the run.

On Apple Silicon and x86-64 GNU/Linux, build the debug CLI as above, then
run `sh examples/companion/snapshot/check.sh`. Keep the engine compiler on
`PATH` (`60f62d6d` on Mac, `f65ca486` on Linux) and set `IN_BIN` to an
unmodified build of [Inauguration 1a7ec686](https://github.com/softwarecorporation/inauguration/commit/1a7ec686d03083f2500d629dd15389211674e63d).
The older Mac compiler leaves Rust package symbols unresolved and the Linux
pin cannot link `calloc` in the executable. The check compares both the
original and 100-row PNGs and rejects empty, malformed and oversized input.
The package enables the `miniz_oxide_c_api` feature of
`inuit-inaug`, so [frame.in](../../bindings/inauguration/guest/frame.in) calls the same compiled Inauguration
writer as the CLI without naming a crate with underscores in the manifest.

## What `inuit-companion` does

It reads the trail guide, draws the screen,
and prints the JSON line a tap sends. After a tap the screen shows the line
under "Activity log".

```sh
cargo run -p inuit --bin inuit-companion -- --snap companion.png --tree companion.json \
  --script examples/companion/tap-items-1.json \
  --after companion-after.png --after-tree companion-after.json
```

## What any renderer can check

- The screen has a title, a subtitle, a status line, five rows and a log entry.
- Each row is 350 points wide and starts 20 points from the left edge.
- A tap on the second row sends one line with the keys `action`, `id` and
  `type`, in that order. The `id` is new for each event.
- The element tree has no warnings.
