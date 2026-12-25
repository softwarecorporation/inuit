# Inuit, Rune and GPUI on a 320-row screen

On December 24, 2026, Inuit submitted a label edit in **322 µs**, Rune in
395 µs and GPUI in 2,599 µs. The December 25 run measured **Inuit alone**
at 590 µs under heavier load. Neither run measured time to display.

## December 24 comparison

Both December runs used a previous companion fixture, not the current example data.
Five release rounds rotated the three programs on one M5 Pro. Each added
an exclamation mark to a label and then removed it.
The table gives the median of five run statistics, with their ranges in brackets.

| Measure | Inuit `ac7dc8c1` | Rune `2e1b499` | GPUI 0.2.2 |
|---|---:|---:|---:|
| First submission, ms | 19.9 [18.1–20.4] | 20.1 [17.7–237.9] | 57.3 [51.3–65.7] |
| Unchanged submission, µs | 59 [56–63] | 283 [273–308] | 2,571 [2,459–2,745] |
| Edited submission, µs | 322 [310–358] | 395 [378–437] | 2,599 [2,570–2,762] |
| Edited submission p95, µs | 408 [376–609] | 469 [414–679] | 2,797 [2,667–2,941] |
| Edited process CPU, µs | 322 [310–358] | 395 [378–438] | 2,635 [2,609–2,824] |
| Edited GPU, µs | 109 [56–257] | 433 [124–433] | 317 [317–317] |
| Peak RSS, MiB | 31.5 [31.5–31.5] | 44.4 [44.3–44.8] | 62.5 [62.4–62.6] |
| Peak footprint, MiB | 102.3 [102.2–102.3] | 103.9 [103.8–104.3] | 123.1 [123.0–123.3] |

Inuit used 1.6 MiB less peak footprint than Rune. Their first submission,
edit p95 and GPU ranges overlapped. All 4,215 frames passed the sequence,
dimensions, draw count and GPU checks. GPUI drew in a window. Inuit and Rune
drew offscreen. Submission ends at Metal commit and excludes drawable wait.

## December 25 Inuit run

Across five runs of `39ebc398`, edited submission took 590 µs [490–669],
peak footprint reached 103.4 MiB [102.9–103.6] and peak RSS reached 32.7 MiB
[32.2–32.9]. The one-minute load average was 18.0 versus 7.2–7.8 on December 24.
The runs cannot separate code changes from machine load. All 1,405 frames
passed the same checks. The edit changed 102 pixels and reverting it restored
the original PNG byte for byte.

The [stage benchmark](../../crates/inuit/examples/bench.rs) separately times
software rendering from empty scratch through `inuit_render`. The [raw history](history.json)
records both medians and minima. Each chart shows the shortest sample.

| Screen | Median software render | Shortest software render |
|---|---:|---:|
| [Previous companion fixture](companion.svg) | 2,567 µs | 2.12 ms |
| [Panel](panel.svg) | 580 µs | 415 µs |
| [Keycap](keycap.svg) | 46 µs | 39 µs |

## Where the pictures differ

Separate captures with Inuit `20dae05` confirmed that all three drew the edit.
It changed 102 RGB pixels in Inuit, 121 in Rune and 108 in GPUI. Of 1,316,640
unedited pixels, 66,085 differed between Inuit and Rune and 91,528 between
Inuit and GPUI. Registering Geist weights 400, 500 and 600 separately in GPUI
reduced the latter count to 66,800. The timing table uses the variable font.
These results do not establish pixel parity.

## Repeat the 320-row trace

The [rows example](../../crates/inuit/examples/rows.rs) runs the Inuit side
on macOS with Metal, Geist and a 390 × 844 point viewport at 2×. Capture
separately because reading back pixels redraws the scene.

Both input flags work on any platform. The edited file inserts one `!` after
`Ridge map` in the second row (id 1) and preserves every other byte. The
previous edit also sorted the top-level JSON keys. Compare both files when
checking reference programs. The December results above have not been rerun.

```sh
INUIT_INAUGURATION=required cargo build --locked --release -p inuit --example rows
rows=${CARGO_TARGET_DIR:-target}/release/examples/rows
out=$(mktemp -d)
"$rows" --workload > "$out/rows.json"
"$rows" --edited-workload > "$out/rows-edited.json"
shasum -a 256 "$out/rows.json" "$out/rows-edited.json"
# macOS only:
"$rows" --capture "$out" > "$out/check"
cmp "$out/rows-140.png" "$out/rows-280.png"
/usr/bin/time -l "$rows" > "$out/frames" 2> "$out/memory"
```

Record both input hashes for each comparison. The current
example data differs from the fixture used for the December measurements.
Frame 0 includes host and Metal setup, excluding process launch and template
lowering. Compute the median and nearest-rank p95 separately for unchanged
frames 21–140 and alternating edits 161–280. Use wall time to commit minus
drawable wait for submission. Read peak memory from `/usr/bin/time -l`.

The instrumented reference programs are external. They used `WORKLOAD` set
to the generated file, `GPUI_SCALE=2` and `CAPTURE` unset. Rune used
`2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac`. The GPUI 0.2.2 crate archive
has SHA-256 `979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707`.
The revisions alone do not reproduce the instrumentation.

### Checking the input correction on Linux

In 12 alternating release pairs on Linux x86-64, median process CPU per warm
update was 654 µs [632–704] with sorted keys and 662 µs [633–912] with the
one-byte edit. Peak process RSS was 14.96 MiB [14.77–15.23] and 15.03 MiB
[14.84–15.19]. These ranges overlap. A separate harness timed `set_data`
through entry to the `ScreenFrames` draw callback for frames 161–280. It
excluded drawing and submission. Separate software captures matched between
versions before, during and after the edit. The edit changed 102 pixels and
reverting it restored the original image.

## Replaying styled text

For 64 unchanged two-colour labels, headless replay reduced median time
including software paint from 1,947 to 1,095 µs in ten alternating M5 Pro
pairs (`ae9783d` and `2307513`). Forced misses took 1,909 and 1,908 µs.
Sharing repeated glyph and cell runs in `53c609e` reduced the extra live
allocation from 512,008 to 293,524 bytes. These measurements exclude windows
and guest rendering.

## Calling the field editor through the public ABI

Across eight alternating M5 Pro release pairs (`9b421ba` and `4aaec4b`),
Inauguration reduced median `inuit_edit` insertion from 76.2 to 55.8 ns
and backspace from 91.9 to 78.0 ns. Moving right rose from 58.5 to 66.6 ns.
These calls include validation and copying, excluding drawing. Reading fields
directly in `3969f2c` saved 432 bytes of guest code and 112 bytes of stack
in the manifest test. All 68,268 edits matched Rust.
