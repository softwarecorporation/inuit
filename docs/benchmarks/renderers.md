# Inuit, Rune and GPUI on a 320-row screen

On December 26, 2026, Inuit submitted a one-byte label edit in **640 µs**
on the current 320-row fixture. The Rune and GPUI numbers below use an older
fixture. These runs measure submission, not time to display.

## Stationary selection on Linux

This separate [320-button list](../../examples/bench-selection/list.inui)
measures a change from no selection to one blue rectangle, without scrolling.
From the repository root, with the Inauguration compiler on `PATH`, Python 3,
Xvfb, xauth and ImageMagick's `import`, run:

```sh
xvfb-run -a -s '-screen 0 780x1688x24 -noreset -nolisten tcp' python3 examples/bench-selection/run.py
```

The [release client](../../crates/inuit/examples/selection.rs) sends hover,
down and up through `ScreenFrames`, rebuilds the JSON after the click and
draws at 2×. Each cycle selects and clears the same row. Repeat row 2 for
15 cycles, alternate 9 and 2 for 30, then repeat 9 for 15 (zero-based).
Each pattern has 30 selections and 30 clears, equally split between targets.
The middle block always alternates, so order and warm-up can affect the result.

The [driver](../../examples/bench-selection/run.py) requires one matching click
per tap and checks every RGB pixel of the X root against independently drawn
rectangles at startup and after every tap. Each change covers exactly 200 × 100
pixels. This checks visible differences, not bytes transferred. Only a complete
run prints JSON. `select_cpu_ns` sums client process CPU for the 30 selections
of each pattern. `frames` also records clears. CPU includes pipe handling,
input, data, rendering and X11 submission, excluding startup, server and reader.
`root_ns` includes scheduling and the external screenshot command through the
first matching readback. It bounds X server visibility, **not presentation**.
The next tap waits for verification. After the final clear, `memory_kib` gives
Linux's approximate peak RSS (`VmHWM`) and retained `Rss` and `Pss` from
`smaps_rollup` for the whole client. Record driver availability when comparing
runs: Xvfb alone does not force software painting.

## December 26 Inuit run

Five release runs of `f6c6fa7d` on the M5 Pro used the current hiking data.
The one-minute load average was 17.02. The table gives medians across runs
and the range of each statistic. All 1,405 timed frames passed the sequence,
dimensions, draw count and GPU checks. Separate captures changed 102 pixels
and restored the original PNG byte for byte.

| Measure | Median [range] |
|---|---:|
| First submission, ms | 41.4 [31.7–50.1] |
| Unchanged submission, µs | 111 [97–122] |
| Edited submission, µs | 640 [546–722] |
| Edited submission p95, µs | 1,368 [1,289–1,614] |
| Edited process CPU, µs | 618 [538–686] |
| Edited GPU, µs | 255 [255–256] |
| Peak RSS, MiB | 31.7 [31.6–32.5] |
| Peak footprint, MiB | 102.3 [102.1–103.1] |

The edit took 50 µs longer than the December 25 median, while peak RSS and
footprint were 1.0 and 1.1 MiB lower. The input and edit changed, and the
ranges overlap. These differences cannot establish a performance change.

The [stage benchmark](../../crates/inuit/examples/bench.rs) separately times
software rendering from empty scratch through `inuit_render`. The [raw history](history.json)
records both medians and minima. Each chart shows the shortest sample.

| Screen | Median software render | Shortest software render |
|---|---:|---:|
| [Companion](companion.svg) | 2,483 µs | 2.12 ms |
| [Panel](panel.svg) | 652 µs | 482 µs |
| [Keycap](keycap.svg) | 48 µs | 44 µs |

## December 24 comparison

The December 24 and 25 runs used a previous companion fixture.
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

Median software rendering took 2,567 µs for the previous companion fixture,
580 µs for the panel and 46 µs for the keycap.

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
checking reference programs. The December 26 SHA-256 hashes are:

- Original: `5213cb7f8d26eef80999b6d8fd65c9356007ee0fc53623db345795f967cb7997`
- Edited: `7ee25d4b97d61cd02cdf12a3fd4bb3b40bcda5873048c2123e731b3fd8e5e9d3`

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

Record both input hashes for each comparison.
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
