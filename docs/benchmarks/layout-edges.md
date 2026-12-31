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
Rust's `inuit_core::math::clamp` added 3.35 µs per 26-screen pass. We did
not keep the change. The [48 pairs in run order](layout-clamp.csv) show
the slowdown with either process going first.

| First process | Rust median, µs | Native median, µs | Paired change, µs | Paired change | Slower pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Both orders | 234.313 | 237.771 | +3.355 | +1.43% | 42 of 48 |
| Rust | 234.958 | 237.834 | +3.397 | +1.46% | 23 of 24 |
| Native | 233.167 | 237.375 | +3.146 | +1.36% | 19 of 24 |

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
