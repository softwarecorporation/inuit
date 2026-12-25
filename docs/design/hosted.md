# Drawing a screen on a host

Link `libinuit_host.a` on a 64-bit Mac to draw one frame in the calling
process. The [header](../../crates/inuit-host/include/inuit_host.h) gives the
size and offset of each field. Use native C alignment. Only pointers cross
the call as arguments, so Inauguration can put the bits of each 32-bit float
in memory without passing a float in a register. The [guest interface](abi.md)
is separate and needs neither this library nor an operating system.

```c
uint32_t inuit_host_render(const InuitHostRequest *request, InuitHostReport *report);
uint32_t inuit_host_replay(const InuitHostReplayRequest *request, InuitHostReplayReport *report);
```

## What to lend

Zero the request and set `version` to 1. Pass a readable request and a writable
report. Keep all input bytes unchanged until the call returns. Each output
and the report must have their own writable memory, separate from the inputs.
Lengths and capacities count bytes, without a terminating zero. A pointer to
zero bytes may be null. Inuit frees its working memory and keeps no pointer.

- `screen` holds a UTF-8 `.inui` template (`kind` 0) or View IR JSON (`kind` 1).
  `context` holds one JSON object, even if it is just `{}`.
- `fonts` holds four files as bytes, each with a zero-based face `index`.
  Slot 0 is the default font, or the system font if empty. Slot 1 supplies
  bold when the default is not variable. Slot 2 is monospace. Slot 3 is a
  fallback for missing glyphs. Leave unused slots empty, without shifting
  the other files down.
- `folder` is a UTF-8 directory for relative picture names, by default the
  current directory. Like the command, Inuit also reads absolute paths and
  embedded pictures. Use trusted screens: the directory is not a sandbox.
- `width` and `height` count points. `scale` is positive device pixels per
  point. Each scaled side must reach one pixel and the scaled area must not
  exceed 67,108,864 pixels (256 MiB of raw pixels).

## What comes back

The return value equals `report->code`. A null request or report returns 1.

| Code | Result |
| --- | --- |
| 0 | `png_len` and `tree_len` give the bytes written. `message_len` is zero. |
| 1 | Inuit refused the request or could not draw it. Both output lengths are zero. |
| 4 | Neither output was written. `png_len` and `tree_len` give the exact capacities needed for this frame. |

If you already have spare memory, lend it on the first call. The
[Inauguration replay binding](../../bindings/inauguration/guest/replay.in) divides
the unused end of its input allocation between the PNG, tree and events.
Otherwise start with empty buffers. On `INUIT_HOST_NO_ROOM`, lend the
reported sizes and call again. Each call renders afresh, so keep the inputs
and picture files the same. On refusal, `message_len` gives the full length
of the UTF-8 diagnostic. Only the first `min(message_len, message.capacity)`
bytes are written, which may split a character.

## Send input and read the events

For `inuit_host_replay`, fill `request.frame` as for `inuit_host_render`.
Lend `steps` as a UTF-8 JSON array. Each object describes one input:

| Step | What reaches `ScreenFrames` |
| --- | --- |
| `{"x":12.5,"y":18}` | A tap in points from the top left. Inuit multiplies both coordinates by `scale`. |
| `{"press":"tab"}` | A key. Use `tab`, `shift+tab`, `enter`, `escape`, `up`, `down`, `backspace`, `delete` or `cmd+a` (select all). `space` commits a space. |
| `{"type":"café"}` | Committed text for the focused field. Even `"tap"` is literal text here. |

Inuit applies each input to the screen left by the previous step. Tapping
a field gives it focus. Tapping a disabled control emits nothing. An empty
array draws without input. An unsupported key, malformed step or nonfinite
pixel coordinate refuses the whole call.

```c
InuitHostReplayRequest replay = {0};
InuitHostReplayReport result;
replay.frame = r; /* the initialized render request */
static const uint8_t steps[] = "[{\"press\":\"tab\"},{\"type\":\"abc\"},{\"press\":\"backspace\"}]";
replay.steps = (InuitHostBytes){steps, sizeof steps - 1};
if (inuit_host_replay(&replay, &result) != INUIT_HOST_NO_ROOM) return 1;
replay.frame.png = (InuitHostBuffer){malloc(result.frame.png_len), result.frame.png_len};
replay.frame.tree = (InuitHostBuffer){malloc(result.frame.tree_len), result.frame.tree_len};
replay.events = (InuitHostBuffer){malloc(result.events_len), result.events_len};
if (inuit_host_replay(&replay, &result) != INUIT_HOST_OK) return 1;
if (result.events_len) fwrite(replay.events.data, 1, result.events_len, stdout);
free(replay.events.data);
free(replay.frame.tree.data);
free(replay.frame.png.data);
```

`result.frame` describes the final PNG and tree. `events_len` counts all
event bytes, one JSON object per line including its final newline. A step
can emit zero or more lines. If any buffer is short, code 4 gives all three
sizes and writes none of the three outputs. Code 1 sets all three lengths
to zero. The diagnostic still uses `frame.message`.

No pointer or screen survives the call. To continue from the same snapshot,
append a step and replay the array. Dispatch only the new lines after a
successful call: earlier lines recur, and each change has a fresh UUID.
When a handler changes the model, supply the new context for the next draw.

After building both targets below, run `python3 crates/inuit-host/tests/replay.py
target/debug` on the Mac. It links a C caller and compares events (except
change UUIDs), PNG and tree with the command after each prefix of a script.

## Compare with `inuit render`

The call uses the command's template lowering, host, software painter and PNG
encoder. The tree is pretty-printed JSON with one final newline. With the same
inputs both buffers match `--snap` and `--tree` byte for byte, before any
script runs. The call does not reproduce the command's progress output.

On 64-bit macOS and GNU/Linux builds with the native library, the CLI and
host use [the Inauguration PNG writer](../../inaug/image/snapshot.in).
It converts BGRX rows to opaque RGBA in bands, reusing the previous
converted row when the input repeats within a band. It selects filter
zero and writes the signature, big-endian lengths and IHDR, IDAT and IEND chunks. It calls
`miniz_oxide_c_api` directly for compression at level six and for each CRC.
For the CLI and host, Inauguration starts with at most 64 KiB of output.
When it fills, the writer doubles the buffer up to the compression bound,
or goes straight to the bound if the stream has compressed less than 4:1.
Rust resizes the byte vector. Inauguration resumes the same stream at the
first unwritten byte, even when the last band fills the buffer.

The [shared frame helper](../../bindings/inauguration/guest/frame.in) calls the writer's
`inuit_png` export from `inuit-inaug` after rendering. The output replaces
layout scratch, leaving the pixel buffer intact. The writer reserves 57 bytes
for the PNG framing and limits DEFLATE to the remaining capacity. A zero
return means the caller must discard any partial output. The
[snapshot binding](../../bindings/inauguration/guest/snapshot.in) lends the
aligned tail of its packed inputs to layout, then reclaims the whole input
block for encoding. If only the compressed image exceeds that space, it
retries encoding without drawing twice.
[General](../../examples/settings/README.md#run-general-from-inauguration)
uses its own layout scratch to resolve taps. A short buffer retries the current
tap before changing the model, so a toggle happens only once.
When reading a PNG, the same library checks the CRC over the tag and payload
after Inauguration checks the chunk length and the four ASCII letters.
The Rust encoder remains the reference for [byte comparisons](../../crates/inuit/tests/drawn_both_ways.rs)
and the fallback for other builds. The freestanding guest returns pixels;
it links neither the hosted writer nor its compressor.

Save this example as `check.c`. It draws both example screens with the bundled
Geist font. The first call measures, and the second uses exactly that space.

```c
#include "inuit_host.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static InuitHostBytes load(const char *path) {
    FILE *f = fopen(path, "rb");
    if (!f || fseek(f, 0, SEEK_END)) exit(1);
    long n = ftell(f);
    if (n <= 0 || fseek(f, 0, SEEK_SET)) exit(1);
    uint8_t *p = malloc(n);
    if (!p || fread(p, 1, n, f) != (size_t)n || fclose(f)) exit(1);
    return (InuitHostBytes){p, (size_t)n};
}

static void save(const char *path, InuitHostBuffer buffer) {
    FILE *f = fopen(path, "wb");
    if (!f || fwrite(buffer.data, 1, buffer.capacity, f) != buffer.capacity || fclose(f)) exit(1);
}

int main(int argc, char **argv) {
    if (argc != 8) return 1;
    InuitHostRequest r = {0};
    InuitHostReport out;
    r.version = INUIT_HOST_VERSION;
    r.kind = INUIT_HOST_TEMPLATE;
    r.screen = load(argv[1]);
    r.context = load(argv[2]);
    r.folder = (InuitHostBytes){(const uint8_t *)argv[3], strlen(argv[3])};
    r.width = atof(argv[4]);
    r.height = atof(argv[5]);
    r.scale = 2;
    r.fonts[0].bytes = load("examples/fonts/Geist[wght].ttf");
    if (inuit_host_render(&r, &out) != INUIT_HOST_NO_ROOM) return 1;
    r.png = (InuitHostBuffer){malloc(out.png_len), out.png_len};
    r.tree = (InuitHostBuffer){malloc(out.tree_len), out.tree_len};
    if (inuit_host_render(&r, &out) != INUIT_HOST_OK) return 1;
    if (out.png_len != r.png.capacity || out.tree_len != r.tree.capacity) return 1;
    save(argv[6], r.png);
    save(argv[7], r.tree);
    free(r.png.data);
    free(r.tree.data);
    free((void *)r.screen.data);
    free((void *)r.context.data);
    free((void *)r.fonts[0].bytes.data);
    return 0;
}
```

From the workspace root, with the Mac SDK selected:

```sh
set -e
sh scripts/build-slot.sh cargo build -j 2 -p inuit -p inuit-host
bin=${CARGO_TARGET_DIR:-target}/debug
cc -Icrates/inuit-host/include check.c "$bin/libinuit_host.a" -o check \
  -framework AppKit -framework Metal -framework QuartzCore -framework Security -liconv
compare() {
  ./check "$1" "$2" "$(dirname "$1")" "$3" "$4" host.png host.json
  "$bin/inuit" render "$1" --context "$2" --font 'examples/fonts/Geist[wght].ttf' \
    --width "$3" --height "$4" --scale 2 --snap cli.png --tree cli.json
  cmp host.png cli.png && cmp host.json cli.json && echo "$1: PNG and tree match"
}
compare examples/companion/CompanionScreen.inui examples/companion/context.json 390 844
compare examples/bar/bar.inui examples/bar/results.json 620 520
```
