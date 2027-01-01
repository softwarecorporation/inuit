# Horizontal edge sums slowed down frame construction

Keep `Edges::horizontal` in Rust for now. Both experiments took longer
than their matched baseline on Apple silicon on 31 December 2026.

| Experiment | Median extra time per 26 screens | Median change | Slower pairs |
| --- | ---: | ---: | ---: |
| [Direct](layout-edges-direct.csv): call `.in` for `left + right` | 13.646 µs | +5.88% | 23 of 24 |
| [Folded](layout-edges-folded.csv): sum both axes while updating child extents | 2.167 µs | +0.93% | 38 of 48 |

An instrumented pass counted 1,113 horizontal sums and 924 vertical sums.
The folded experiment replaced two native calls with one for 175 children
in non-wrapping stacks. It updated the main sum and cross maximum together
and left other call sites alone. Neither experiment changed the baseline
used for the other.

## How to read the samples

Each pair ran two release processes in alternating order, one from Inuit
`65b5a06b` and one with the candidate, with Inauguration required. The
direct trial used the usual bindings. To fit the disk budget, both sides
of the folded trial built only the `objc2-app-kit` features needed by the
window crate. Compare within each trial, not across their absolute times.

Setup lowered 24 of 40 public Crepus examples at 390 × 844. The other 16
failed before layout. Two wide View IR screens at 640 × 160 brought the
total to 26. After setup and one warm-up pass, each process timed repeated
passes through `Host::frame` at scale 1, consuming layout nodes and scene
records. These times exclude lowering and painting. Frame counts, node
counts and record counts matched the baseline.

Each CSV row gives the pair number, first process and process medians in
nanoseconds (25 passes per process for direct, 51 for folded). Subtract
the baseline from the candidate in each row and take the median. For the
percentage, divide each difference by its own baseline before taking the
median. A positive difference counts as a slower pair.

## Native clamp also slowed frame construction

Routing layout and grid bounds through `inuit-math-clamp-bits` instead of
Rust's `inuit_core::math::clamp` added a median 3.3545 µs per 26-screen
pass. We did not keep the change. Individual pairs varied widely, but
the median and mean both show a slowdown in either running order.

Each [CSV row](layout-clamp.csv) pairs two process medians. The Rust and
native columns below summarize those medians separately. For each pair,
subtract Rust from native, then divide that difference by the pair's Rust
time for the percentage. Take the median of each series independently.

| First process | Rust median, µs | Native median, µs | Median difference, µs | Median change | Slower pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Both orders | 234.3125 | 237.771 | +3.3545 | +1.43% | 42 of 48 |
| Rust | 234.958 | 237.8335 | +3.3965 | +1.46% | 23 of 24 |
| Native | 233.1665 | 237.375 | +3.146 | +1.36% | 19 of 24 |

The range spans the smallest and largest paired differences. The last
column divides the mean difference by the mean Rust time. This gives
longer baseline runs more weight than averaging the individual percentages.

| First process | Difference range, µs | Mean difference, µs | Change in mean time |
| --- | ---: | ---: | ---: |
| Both orders | −50.041 to +18.625 | +2.746 | +1.16% |
| Rust | −2.916 to +9.625 | +3.658 | +1.56% |
| Native | −50.041 to +18.625 | +1.833 | +0.77% |

On 31 December 2026 an Apple M5 Pro running macOS 27.0 ran both release
builds in an exclusive benchmark slot. Both used Inuit `74be7254`, required
Inauguration (compiler build `d43e8499`) and the same reduced AppKit
bindings as the folded trial. Only the candidate routed layout through
the existing native math entry. Each process ran 51 measured passes after
warm-up using the workload and paired calculation above.

Both layout modes passed. On ARM64 the native suites checked 6,666,959
layout calls and 15,719,616 math calls. The freestanding x86-64 build
passed. QEMU reported zero differences in 630,216 layout cases, 126 cases
of kind 54 and 223,688 math cases. Separately on the Mac, 1,455 records
and every software and Metal pixel matched across 28 screens. Both paths
refused the same 10 other screens.

## Specializing layout restoration did not beat edit noise

The candidate passed the concrete layout reader through `layout_cached_by`
and `Placer` instead of calling it through `dyn Fn`. The borrowed restore
path lost its indirect call on ARM64, but the `rows` executable grew by
34,640 bytes. The median `ScreenFrames` edit saving was **0.9685 µs**,
below the 4.7085 µs control noise. We did not keep the change.

Each of the [48 pairs](layout-restore.csv) ran two release processes on
the [320-row Metal trace](renderers.md#repeat-the-320-row-trace), alternating
which build ran first. Each process took the median time to Metal commit
before the GPU wait for frames 21–140 (unchanged) and 161–280 (60 edits and
60 undos). Subtract baseline from specialized within each pair and divide
by that pair's baseline for the percentage. Take each median separately.
Ranges include every paired difference. All times are in µs.

| Frames | First | Baseline | Specialized | Difference | Change | Difference range | Faster / tied / slower |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Edit | Both orders | 164.53125 | 163.62525 | −0.9685 | −0.59% | −11.3125 to +7.1255 | 31 / 0 / 17 |
| Edit | Baseline | 164.08325 | 163.750 | −0.0105 | −0.01% | −11.3125 to +7.1255 | 12 / 0 / 12 |
| Edit | Specialized | 166.32275 | 163.50025 | −1.95875 | −1.18% | −7 to +2.375 | 19 / 0 / 5 |
| Unchanged | Both orders | 39.1775 | 39.333 | +0.03125 | +0.08% | −27.9165 to +1.708 | 23 / 1 / 24 |
| Unchanged | Baseline | 39.1145 | 39.312 | −0.01025 | −0.03% | −0.833 to +1.396 | 12 / 1 / 11 |
| Unchanged | Specialized | 39.23975 | 39.3435 | +0.06275 | +0.16% | −27.9165 to +1.708 | 11 / 0 / 13 |

The [earlier controls](metal-borrow-controls.csv) are 24 runs of `f0abe265`
that form 12 adjacent pairs. The nearest-rank 90th percentile of absolute
differences was 4.7085 µs for edits and 2.4375 µs for unchanged frames.
Neither order's median saving cleared its threshold.

At 19:18 UTC on December 31, 2026, the exclusive run started on a 15-core
Apple M5 Pro running macOS 27.0. Load averages were 5.67, 7.30 and 6.61,
with 65% free memory, 25.955 GiB free disk and no thermal or performance
warnings. Both builds used Inuit `ecc0d28c`, Rust 1.98.1, standard AppKit
bindings and required Inauguration 0.9.323 (`d43e8499`).

All 26,976 timed frames matched the expected dimensions and record counts.
Separate captures matched at frames 140, 279 and 280, including exact undo.
Both layout modes and 57 host tests per mode passed. ARM64 compared
6,666,959 layout helper calls. The two rendering paths agreed on 1,455
records and every software and Metal pixel across 28 screens, and on 10
refusal comparisons. The freestanding x86-64 build passed. QEMU found no
differences in 630,216 layout cases, 126 cases of kind 54 or 223,688 math
cases. The additional grid checks passed.
