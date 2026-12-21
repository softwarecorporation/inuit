# Supporting crates and toolkits: Xilem, Taffy, Parley, Fontique, Slint, Iced and Makepad

This study reads seven Rust crates that a renderer can be built from: Taffy for layout, Parley and Fontique for text and fonts, Xilem for diffing a view tree into widgets, and Slint, Iced and Makepad as complete UI toolkits. Space needs Inuit's layout, scene and software drawing to build with `alloc` only, so the sections on operating systems matter most. Nothing was built or run. Every claim comes from a source file, a manifest, a CI file or the crates.io API, read on 2026-12-21. Line counts marked `wc -l` include comments and blank lines; "crates.io counts" are the `code_lines` and `crate_size` fields of the crates.io API.

## Xilem

### Facts

| Item | Value |
| --- | --- |
| Repository | https://github.com/linebender/xilem (the `xilem`, `xilem_core` and `xilem_masonry` crates) |
| Revision read | `1d3c28180377af3482bfabdd34382b91c20b40da`, committed 2026-12-15T12:36:09Z, "Update Masonry to Imaging 0.0.3 and its Vello adapters to 0.0.4 (#1902)". The 0.5.0 release commit is `07621435189ae95f8cb0513066d745ef700b1774` (2026-12-02). The three crates differ by 6 files between the two revisions. |
| Version on crates.io | `xilem` 0.5.0, `xilem_core` 0.5.0 and `xilem_masonry` 0.5.0, published 2026-12-03 ([xilem](https://crates.io/api/v1/crates/xilem), [xilem_core](https://crates.io/api/v1/crates/xilem_core), [xilem_masonry](https://crates.io/api/v1/crates/xilem_masonry), read 2026-12-21) |
| License | `license = "Apache-2.0"` in the workspace manifest ([Cargo.toml L40](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L40)). The `LICENSE` file begins "Apache License, Version 2.0, January 2004". |
| Rust version | `rust-version = "1.100"` ([Cargo.toml L39](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L39)). crates.io also lists 1.100. |
| Size | crates.io counts 1,253 code lines in 5 files for `xilem` (90,374 bytes), 3,851 for `xilem_core` (55,866 bytes) and 6,200 for `xilem_masonry` (67,246 bytes). `wc -l` over `src/` at this revision gives 1,778, 5,475 and 8,746 lines. |

### Layout or drawing

Xilem does not lay out or draw. It is "a reactive layer on top of Masonry", which is
another study ([xilem/src/lib.rs L13](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem/src/lib.rs#L13)). Rendering comes from "Imaging", text from Parley, accessibility from AccessKit and windows from Winit ([L14-L19](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem/src/lib.rs#L14-L19)). The project calls itself "alpha" ([L21](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem/src/lib.rs#L21)).

A view is "a lightweight, short-lived representation of the state of a retained
structure" ([xilem_core/src/view.rs L25-L38](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view.rs#L25-L38)).

The `View` trait has four methods ([L68-L102](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view.rs#L68-L102)): `build` creates the element, `rebuild` updates the element "based on the difference between `self` and `prev`", `teardown` removes it and cancels work started in `build`, and `message` routes a message to the view that sent it.

The diff runs view by view. A `Button` holds a child view, a callback and a `disabled`
flag, and no widget ([xilem_masonry/src/view/button.rs L145-L150](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_masonry/src/view/button.rs#L145-L150)). Its `rebuild` calls `set_disabled` on the widget only when the flag changed, then rebuilds its child under a fixed id ([L190-L211](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_masonry/src/view/button.rs#L190-L211)). The driver keeps the previous view of each window and calls `next_view.rebuild(view, view_state, view_ctx, ...)` on it ([xilem/src/driver.rs L179-L203](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem/src/driver.rs#L179-L203)).

### Text

Xilem has no text layout of its own. Masonry depends on Parley for it
([masonry_core/Cargo.toml L32](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/Cargo.toml#L32)).
No file in `xilem_core/src` mentions a font, a shaper or Parley (search on 2026-12-21).

### Without an operating system

`xilem_core` is written for that case. It starts with `#![no_std]` and `extern crate
alloc` ([xilem_core/src/lib.rs L45-L47](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/lib.rs#L45-L47)), forbids unsafe code ([L44](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/lib.rs#L44)) and has no `std` feature. Its own text says: "Xilem Core supports running with `#![no_std]`, but does require alloc to be available" ([L28-L30](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/lib.rs#L28-L30)). It depends on `tracing` and `hashbrown` without default features, on `anymore` 1.0.0 (Apache-2.0 OR MIT) and, optionally, on `kurbo` ([workspace Cargo.toml L55-L75](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L55-L75)).

The rest of Xilem needs std. No file under `xilem`, `xilem_masonry`, `masonry`,
`masonry_core` or `masonry_winit` contains `no_std` (search on 2026-12-21). `masonry_winit`
depends on `winit` and on `wgpu` with its `metal` feature
([masonry_winit/Cargo.toml L29-L43](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_winit/Cargo.toml#L29-L43)), and the `xilem` crate depends on `tokio`
([xilem/Cargo.toml L37-L45](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem/Cargo.toml#L37-L45)).

### What Inuit should take

- The four-method `View` shape, where a view is plain data and the update compares it
  with its previous value ([view.rs L71-L79](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view.rs#L71-L79)).
- The rule that each view gives its child a fixed id, so messages find their way back
  ([button.rs L160-L163](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_masonry/src/view/button.rs#L160-L163)).
- `xilem_core` as a candidate dependency for a diff layer in Space, since it is `no_std`
  with `alloc` and Apache-2.0. The crate says it can be used to implement "the Xilem
  pattern in a different domain" ([lib.rs L13-L14](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/lib.rs#L13-L14)).

### What Inuit should keep at a distance

- The `xilem` and `xilem_masonry` crates, which need std, a window system and Masonry, and
  the view types with them. If Inuit receives a finished tree from a template compiler, as
  the Rune study proposes, it needs the diff rule, not the button and label views.

## Taffy

### Facts

| Item | Value |
| --- | --- |
| Repository | https://github.com/DioxusLabs/taffy |
| Revision read | `c74da34971bf2dceb597dedb937e7dbbf83a96dc`, committed 2026-12-16T18:29:38Z, "Release 0.17.0 (#1501)" |
| Version on crates.io | 0.17.0, published 2026-12-16 ([API](https://crates.io/api/v1/crates/taffy), read 2026-12-21) |
| License | `license = "MIT"` ([Cargo.toml L16](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/Cargo.toml#L16)) |
| Rust version | `rust-version = "1.85"`, edition 2024 ([Cargo.toml L9-L10](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/Cargo.toml#L9-L10)) |
| Size | crates.io counts 24,103 code lines in 53 files; the `.crate` file is 306,072 bytes. `wc -l` over `src/` at this revision gives 33,311 lines in 53 files. |

### Layout or drawing

Taffy lays out and does not draw. It implements the CSS block, flexbox and grid
algorithms ([src/lib.rs L3-L4](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/lib.rs#L3-L4)), each behind a feature: `block_layout`, `float_layout`, `flexbox`, `grid` and `grid_lanes` ([Cargo.toml L52-L63](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/Cargo.toml#L52-L63)).

It has two interfaces ([src/lib.rs L20-L58](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/lib.rs#L20-L58)):

- The high-level `TaffyTree` stores the nodes. It keeps the node data, the children lists and the parent list in three slot maps, plus one secondary map for node contexts ([src/tree/taffy_tree.rs L156-L171](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/tree/taffy_tree.rs#L156-L171)). A node record holds its `Style`, its unrounded and final `Layout`, a fixed-size cache and its out-of-flow children ([L101-L125](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/tree/taffy_tree.rs#L101-L125)).
- The low-level traits, such as `LayoutPartialTree`, let a host keep its own nodes and call the algorithms for one node at a time. Taffy's documentation recommends this for a framework that has its own tree ([L23-L24](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/lib.rs#L23-L24)).

The node's `display` style chooses the algorithm, and a node without children goes to the caller's measure function ([taffy_tree.rs L317-L345](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/tree/taffy_tree.rs#L317-L345)).

Taffy allocates. It takes `Vec`, `Box` and `String` from `alloc` or `std`
([src/util/sys.rs L12-L28](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/util/sys.rs#L12-L28), [L77-L96](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/util/sys.rs#L77-L96)), and flexbox builds a vector of lines while it runs
([src/compute/flexbox.rs L1284-L1290](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/compute/flexbox.rs#L1284-L1290)). The layout cache itself is a fixed-size array and does not allocate
([src/tree/cache.rs L206-L218](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/tree/cache.rs#L206-L218)).

The README compares Taffy with Yoga on a 2021 MacBook Pro with M1 Pro, using criterion,
for layout only ([README.md L103-L108](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/README.md#L103-L108)). The Taffy column is for commit `e747f6e`, not this revision. Three rows:

| Case | Nodes | Yoga 3.2.1 | Taffy at `e747f6e` |
| --- | --- | --- | --- |
| "huge nested", depth 4 | 10,000 | 3.2892 ms | 2.6947 ms |
| "big trees (deep, auto size)", depth 17 | 100,000 | 2.3502 s | 164.24 ms |
| "super deep", depth 100 | 300 | did not finish (>9 min) | 366.89 µs |

The rows are at [README.md L115](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/README.md#L115), [L128](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/README.md#L128) and [L130](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/README.md#L130). I did not run them.

### Text

Taffy has no text layout. A leaf node reports its size through a measure function
closure ([src/lib.rs L29](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/lib.rs#L29)). Its Parley example shows the two joined
([L41-L43](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/lib.rs#L41-L43)).

### Without an operating system

Taffy builds without std. The crate root says
`#![cfg_attr(not(feature = "std"), no_std)]` and then `extern crate alloc`
([src/lib.rs L64](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/lib.rs#L64), [L80-L81](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/lib.rs#L80-L81)). The `std` feature only forwards to `serde` and `slotmap`
([Cargo.toml L85](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/Cargo.toml#L85)). The `alloc` feature is a "Deprecated no-op: Taffy always depends on the `alloc` library" ([L86-L87](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/Cargo.toml#L86-L87)).

Without std, Taffy uses a `BTreeMap` in place of `HashMap` and its own `round`, `floor` and `ceil` ([src/util/sys.rs L77-L96](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/util/sys.rs#L77-L96), [L132-L182](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/util/sys.rs#L132-L182)). Its CI builds `--no-default-features --features taffy_tree,flexbox,grid,block_layout,content_size,alloc` with Rust 1.85
([.github/workflows/ci.yml L22-L31](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/.github/workflows/ci.yml#L22-L31)).

Every dependency is optional ([Cargo.toml L18-L24](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/Cargo.toml#L18-L24)), so the choice of features decides what comes in:

| Feature | Brings | License of the dependency |
| --- | --- | --- |
| `flexbox`, `block_layout`, `float_layout`, `calc`, `content_size` | Nothing | None needed |
| `grid` | `smallvec` | MIT OR Apache-2.0 ([Cargo.toml](https://github.com/servo/rust-smallvec/blob/0089d0a15bee4792a575b9c51e9d7ace39b3957c/Cargo.toml)) |
| `taffy_tree` | `slotmap` and `rustc-hash` | Zlib for `slotmap` ([v1.1.1 Cargo.toml](https://github.com/orlp/slotmap/blob/2d56154b9b628f7d7a506f24ebc4f55a13ec8fed/Cargo.toml)); Apache-2.0 OR MIT for `rustc-hash` ([2.1.5 Cargo.toml](https://github.com/rust-lang/rustc-hash/blob/10a4c073f35fa1d18d7b9d7b4389ecd92d4a9225/Cargo.toml)) |

`slotmap` builds without std but then has no `SparseSecondaryMap` ([slotmap lib.rs L78-L88](https://github.com/orlp/slotmap/blob/2d56154b9b628f7d7a506f24ebc4f55a13ec8fed/src/lib.rs#L78-L88)), which is why Taffy switches to the dense map ([taffy_tree.rs L3-L7](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/tree/taffy_tree.rs#L3-L7)). Inuit's rules name MIT, Apache-2.0, ISC and BSD. Zlib is not one of them.

### What Inuit should take

- The flexbox and block algorithms through the low-level traits, with default features
  off. That combination has no dependency at all.
- Dispatch on a `display` style, with one measure function for leaves
  ([taffy_tree.rs L317-L345](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/tree/taffy_tree.rs#L317-L345)).
- A layout cache that stores the last result and a few measurements per node
  ([cache.rs L206-L218](https://github.com/DioxusLabs/taffy/blob/c74da34971bf2dceb597dedb937e7dbbf83a96dc/src/tree/cache.rs#L206-L218)).

### What Inuit should keep at a distance

- `taffy_tree`, because `slotmap` is Zlib-licensed and Inuit can keep its own nodes.
- `grid`, `grid_lanes`, `serde`, `parse` and `debug`, which add code and dependencies that
  a first milestone does not use. Features can switch them off.

## Parley

### Facts

| Item | Value |
| --- | --- |
| Repository | https://github.com/linebender/parley (the `parley` and `parley_engine` crates) |
| Revision read | `72c81852240145492b47a1e3e26d4717bc616920`, committed 2026-12-18T15:24:29Z, "perf: Promote spanning features to global (#1038)". This is after the v0.14.0 tag `030e8f77d21a23591412c9b77d22d2c48cf65e40` (2026-12-02) and holds unreleased changes: 30 files differ under `parley/` and `fontique/`. |
| Version on crates.io | 0.14.0, published 2026-12-02 ([API](https://crates.io/api/v1/crates/parley), read 2026-12-21) |
| License | `license = "Apache-2.0 OR MIT"` in the workspace manifest ([Cargo.toml L32](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/Cargo.toml#L32)). Each source file carries `SPDX-License-Identifier: Apache-2.0 OR MIT`. |
| Rust version | `rust-version = "1.96"` ([Cargo.toml L31](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/Cargo.toml#L31)) |
| Size | crates.io counts 8,433 code lines in 31 files; the `.crate` file is 140,030 bytes. At this revision `wc -l` gives 12,682 lines in `parley/src` without tests and 8,941 in `parley_engine/src`. |

### Layout or drawing

Parley lays out styled text and does not draw. Its own description: a `Layout` "can
perform shaping, line-breaking, bidi-reordering, and alignment"
([parley/src/lib.rs L21](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L21)). The work has two stages, then the app reads the result.

| Stage | Call | What happens |
| --- | --- | --- |
| 1. Build | `builder.build(&TEXT)` | Pushes shaping boundaries, analyses the text, shapes the whole text and resolves style metrics ([builder.rs L623-L698](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/builder.rs#L623-L698)). |
| 2. Break and align | `layout.break_all_lines(MAX_WIDTH)` | Walks the shaped runs and cuts them into lines at the given width ([layout.rs L304-L307](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/layout/layout.rs#L304-L307), [line_break.rs L1649-L1656](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/layout/line_break.rs#L1649-L1656)). |
| 3. Read | `layout.lines()`, then `line.items()` | Yields glyph runs and inline boxes with positions. The caller draws them ([lib.rs L64-L78](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L64-L78)). |

A `Layout` "supports re-linebreaking and re-aligning many times", but a change to the text
or its styles needs a new `Layout` ([lib.rs L23-L25](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L23-L25)). A new width therefore repeats stage 2 only.

The caches are two objects that an app should create once. `LayoutContext` is "scratch
space that allows for reuse of allocations between layouts" and holds the style tables,
the analysis buffers and the shaper ([context.rs L21-L47](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/context.rs#L21-L47)). `FontContext` wraps a Fontique `Collection` and a `SourceCache` of font data ([font.rs L12-L15](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/font.rs#L12-L15)). Starting a builder prunes that cache to 128 entries ([context.rs L113](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/context.rs#L113)).

### Text

The shaper is HarfRust. "Parley is a library for rich text layout. It is backed by HarfRust
for text shaping" ([lib.rs L7-L8](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L7-L8)). The shaping module adds "and `icu` for text analysis" and shapes through `parley_engine::Shaper::shape_text`
([shape/mod.rs L4-L9](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/shape/mod.rs#L4-L9), [L110-L118](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/shape/mod.rs#L110-L118)). Fonts come from Fontique's `Query` ([shape/mod.rs L98-L108](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/shape/mod.rs#L98-L108)).

Line breaking uses `icu_segmenter` with compiled data ([parley_engine/Cargo.toml L41](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley_engine/Cargo.toml#L41)). The `complex-scripts` feature adds dictionary-based breaking for CJK, Thai, Khmer, Lao and Myanmar; without it "a lightweight segmenter is used that falls back to character-level breaks for those scripts" ([parley/Cargo.toml L30-L32](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/Cargo.toml#L30-L32)).

Parley places glyphs but does not rasterise them: a search for `raster`, `outline` and `skrifa` in `parley/src` on 2026-12-21 found nothing.

### Without an operating system

Parley is written for that case. Its root has `#![no_std]`, `extern crate alloc` and a
`std` import behind the `std` feature ([parley/src/lib.rs L110](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L110), [L126-L129](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L126-L129)). It refuses to compile without `std` or `libm` ([L123-L124](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L123-L124)). The `std` feature takes floating point functions from the standard library; `libm` takes them from `libm`, which "is not as efficient as the standard library"; `system` turns on system fonts through Fontique and needs `std`; `complex-scripts` adds dictionary line breaking ([parley/Cargo.toml L16-L32](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/Cargo.toml#L16-L32)).

Without `system`, Parley depends on `smallvec`, `linebender_resource_handle`, `fontique`, `parlance`, `parley_engine`, `hashbrown` and, with `libm`, `core_maths`
([parley/Cargo.toml L34-L41](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/Cargo.toml#L34-L41)). `parley_engine` brings HarfRust and five `icu` crates
([parley_engine/Cargo.toml L31-L42](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley_engine/Cargo.toml#L31-L42)).

Parley's CI runs clippy for `parley`, `parley_engine`, `parlance`, `fontique` and three more crates with `--features libm`, without `std`, `default`, `png`, `system` and `vello_hybrid`, for `x86_64-unknown-none` and `thumbv8m.main-none-eabihf`
([.github/workflows/ci.yml L153-L157](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/.github/workflows/ci.yml#L153-L157)). The file says the first target "doesn't support std and as such will error out if our dependency tree accidentally tries to use std" ([L48-L49](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/.github/workflows/ci.yml#L48-L49)). `x86_64-unknown-none` is a freestanding target of the same architecture as Space's guest.

### What Inuit should take

- The two-stage pipeline: shape once, break again for each new width
  ([lib.rs L23-L25](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L23-L25)).
- The split between one `LayoutContext` of scratch buffers and one `FontContext` of fonts
  ([context.rs L21-L24](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/context.rs#L21-L24)).
- The crate itself as a candidate text stack for Space, built with `libm` and without
  `system`. That build is Apache-2.0 OR MIT and checked by its CI for a freestanding target.

### What Inuit should keep at a distance

- The `system` feature, which needs std and an operating system's font APIs.
- The `editing` module, which adds cursors, selections and an editor of about 2,300 lines
  ([editing/cursor.rs](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/editing/cursor.rs), [selection.rs](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/editing/selection.rs), [editor.rs](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/editing/editor.rs)). It is part of the crate, so it cannot be switched off by a feature.
- The dependency count: HarfRust, five `icu` crates, Fontique and its font readers.

## Fontique

### Facts

| Item | Value |
| --- | --- |
| Repository | The URL named for this study, https://github.com/linebender/fontique, does not exist: `git clone` answered "repository not found" on 2026-12-21. crates.io gives the repository of `fontique` as https://github.com/linebender/parley, and the crate's sources are in its `fontique/` folder ([API](https://crates.io/api/v1/crates/fontique), read 2026-12-21). |
| Revision read | `72c81852240145492b47a1e3e26d4717bc616920`, committed 2026-12-18T15:24:29Z, the same revision as Parley |
| Version on crates.io | 0.14.0, published 2026-12-02 |
| License | `license = "Apache-2.0 OR MIT"` in the workspace manifest ([Cargo.toml L32](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/Cargo.toml#L32)) |
| Rust version | `rust-version = "1.96"` ([Cargo.toml L31](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/Cargo.toml#L31)) |
| Size | crates.io counts 4,931 code lines in 21 files; the `.crate` file is 64,755 bytes. `wc -l` over `fontique/src` at this revision gives 6,723 lines. |

### Layout or drawing

Fontique does neither. It is "Font enumeration and fallback"
([fontique/Cargo.toml L4](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/Cargo.toml#L4)). It lists the fonts of a system or of memory, and answers queries with a family and a font. The sources at this revision are these:

| Target | Backend | Source file |
| --- | --- | --- |
| Windows | DirectWrite: `DWriteCreateFactory`, `GetSystemFontCollection` and the system fallback | [dwrite.rs L141-L152](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/backend/dwrite.rs#L141-L152) |
| macOS and iOS | CoreText enumeration "with a directory scan of all Library/Fonts paths"; each font is found by its file URL | [coretext.rs L90-L125](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/backend/coretext.rs#L90-L125) |
| Linux and the BSDs | Fontconfig: `FcInitLoadConfig`, `FcConfigBuildFonts`, `FcConfigGetFonts` | [fontconfig.rs L614-L650](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/backend/fontconfig.rs#L614-L650) |
| Android | Reads `etc/fonts.xml` under the system root | [android.rs L73-L74](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/backend/android.rs#L73-L74) |
| Any other target, including `wasm32-unknown-unknown` | A dummy backend whose `family` and `fallback` return `None` | [backend/mod.rs L48-L90](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/backend/mod.rs#L48-L90) |

The choice is made by target in [backend/mod.rs L6-L31](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/backend/mod.rs#L6-L31). This revision has no backend that reads the fonts of a web browser.

Fonts can also come from memory. `Collection::register_fonts` takes a `Blob<u8>` and
returns the families and fonts it found ([collection/mod.rs L237-L243](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/collection/mod.rs#L237-L243)). A `SourceKind` is either `Memory(Blob<u8>)`, a `Path` that exists only with `std`, or `Deferred` for a font whose data arrives later
([source.rs L64-L74](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/source.rs#L64-L74)). A new `Collection` registers system fonts when the `system` feature is on and `system_fonts` is true ([collection/mod.rs L74-L89](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/collection/mod.rs#L74-L89)).

The font data cache is `SourceCache`, a map from source id to font bytes when `std` is on
([source_cache.rs L36-L45](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/source_cache.rs#L36-L45)).

### Text

Fontique does not shape or lay out text. It picks the font for a run: its public types are
`Query`, `QueryCandidate`, `QueryFamily`, `QueryFont` and `FallbackKey`
([fontique/src/lib.rs L80-L90](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/lib.rs#L80-L90)). Parley re-exports it and calls it while shaping
([parley/src/lib.rs L131](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/parley/src/lib.rs#L131)).

### Without an operating system

Fontique is written for that case. Its root has `#![no_std]` and `extern crate alloc`, and
it refuses to compile without `std` or `libm`
([fontique/src/lib.rs L38](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/lib.rs#L38), [L52-L58](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/src/lib.rs#L52-L58)). The `system` feature turns on `std` and the platform bindings: `windows`, `objc2` with its CoreText and Foundation parts, `yeslogic-fontconfig-sys` and `roxmltree`
([fontique/Cargo.toml L26-L38](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/Cargo.toml#L26-L38)). Without it, the dependencies are `read-fonts`, `linebender_resource_handle`, `smallvec`, `hashbrown` and `parlance`, plus `memmap2` with `std`
([L45-L51](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/fontique/Cargo.toml#L45-L51)). Parley's CI checks `fontique` for `x86_64-unknown-none` in the same job as Parley ([ci.yml L153-L154](https://github.com/linebender/parley/blob/72c81852240145492b47a1e3e26d4717bc616920/.github/workflows/ci.yml#L153-L154)).

In that build a `Collection` starts empty. Fonts must be registered from memory.

### What Inuit should take

- The split between the list of fonts (`Collection`) and the bytes of fonts (`SourceCache`).
- `register_fonts` with a `Blob<u8>`, which is the way to give Space a font that is
  compiled into the program.
- The query model with a fallback family per script and language.

### What Inuit should keep at a distance

- The four system backends, which need std and an operating system's libraries, and the
  dummy backend that a build for an unknown target gets.

## Slint

### Facts

| Item | Value |
| --- | --- |
| Repository | https://github.com/slint-ui/slint |
| Revision read | `3be3cc586e718a0c08f1611b575356799f6f9e0b`, committed 2026-12-21T08:28:21+01:00, "core: Let backends pass the sample time of mouse events (#15678)". The workspace version is 1.20.0 ([Cargo.toml L85](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/Cargo.toml#L85)), which is not published yet. |
| Version on crates.io | 1.19.1, published 2026-11-24 ([API](https://crates.io/api/v1/crates/slint), read 2026-12-21). Its license field is `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` and its Rust version is 1.95. |
| License | `license = "GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-4.0"` in the workspace manifest ([Cargo.toml L82](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/Cargo.toml#L82)). `LICENSE.md` says the framework is "triple-licensed": Royalty-free for "proprietary desktop, mobile, and web applications at no cost. Use in embedded systems is excluded", GNU GPLv3, or a commercial license ([LICENSE.md L17-L22](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/LICENSE.md#L17-L22)). "A Commercial license is required for embedded systems, regardless of disclosure" ([L32](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/LICENSE.md#L32)). The documentation and examples are MIT ([L8-L9](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/LICENSE.md#L8-L9)). |
| Rust version | `rust-version = "1.96"` at this revision ([Cargo.toml L84](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/Cargo.toml#L84)) |
| Size | crates.io counts 561 code lines in 5 files for the `slint` crate (155,632 bytes); that crate is a facade over internal crates. `wc -l` at this revision gives 81,116 lines under `internal/core`, 96,902 under `internal/compiler`, 16,852 under `internal/renderers/software`, 4,166 under `internal/renderers/femtovg`, 9,093 under `internal/renderers/skia` and 44,220 under `internal/backends`. |

### Layout or drawing

The markup language is `.slint`. The README calls it "a simple markup language" and shows
`export component HelloWorld inherits Window { width: 400px; height: 400px; Text { ... } }`
([README.md L8-L9](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/README.md#L8-L9), [L75-L87](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/README.md#L75-L87)). A `.slint` file is compiled ahead of time into Rust code. The `slint-build` crate runs in a build script, calls `i_slint_compiler::compile_source` and writes the output of `generator::rust::generate` into a Rust file
([api/rs/build/lib.rs L5-L10](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/build/lib.rs#L5-L10), [L555-L575](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/build/lib.rs#L555-L575)). The README says the expressions are "pure functions that the compiler can optimize" ([README.md L118-L121](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/README.md#L118-L121)).

The compiled tree is flat. "The item tree is an array of ItemTreeNode representing a static tree of items". An `Item` node stores the count and index of its children, the index of its parent and an offset into an array of items; a `DynamicTree` node stands for the many instances of a repeater
([internal/core/item_tree.rs L1303-L1334](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/item_tree.rs#L1303-L1334)). The Rust generator writes these arrays as code
([internal/compiler/generator/rust.rs L2712-L2742](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/compiler/generator/rust.rs#L2712-L2742)). The README says that "components with their elements, items, and properties are laid out in a single memory region, to reduce memory allocations" ([README.md L131-L133](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/README.md#L131-L133)). A property binding "is lazily evaluated on demand when calling `get()`", and reading other properties registers them as dependencies
([internal/core/properties.rs L981-L986](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/properties.rs#L981-L986)).

Layout is its own code for rows, columns and grids: `solve_box_layout` and `solve_grid_layout`
([internal/core/layout.rs L1245](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/layout.rs#L1245), [L1051](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/layout.rs#L1051)). Flexbox layout goes through Taffy 0.16 with the `flexbox`, `taffy_tree` and `alloc` features
([internal/core/Cargo.toml L167](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/Cargo.toml#L167), [layout.rs L1457-L1465](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/layout.rs#L1457-L1465)).

Items draw through one trait with `draw_rectangle`, `draw_border_rectangle`, `draw_image`, `draw_text`, `draw_text_input`, `draw_path` and `draw_box_shadow`
([internal/core/item_rendering.rs L718-L762](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/item_rendering.rs#L718-L762)). Three renderers implement it. The software renderer "uses the CPU with no additional dependencies" ([README.md L139](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/README.md#L139)). FemtoVG draws "through OpenGL, or through WGPU with Metal, Vulkan, and Direct3D" ([femtovg README L4-L8](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/renderers/femtovg/README.md#L4-L8)). Skia draws "through OpenGL, Vulkan, Metal, or Direct3D, and falls back to software rendering", at the cost of "a larger binary and a heavier build" ([skia README L4-L8](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/renderers/skia/README.md#L4-L8)).

The window backends are winit, Qt and a Linux KMS/DRM backend, selected by features
([api/rs/slint/Cargo.toml L184-L261](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/Cargo.toml#L184-L261)). A testing backend runs "automated UI tests that run headless in CI" and has an MCP server that lets an agent drive a running app
([internal/backends/testing/README.md L2-L6](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/backends/testing/README.md#L2-L6)).

### Text

With `std`, Slint lays out text with Parley 0.14.0 and Fontique through the `shared-parley` and `shared-fontique` features, which the default `std` feature turns on
([internal/core/Cargo.toml L28-L43](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/Cargo.toml#L28-L43), [L94](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/Cargo.toml#L94), [L103](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/Cargo.toml#L103), [L188](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/Cargo.toml#L188)). The module that wraps them re-exports `parley` and `fontique` and uses `std` types
([internal/core/textlayout/sharedparley.rs L5-L30](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/textlayout/sharedparley.rs#L5-L30)). The software renderer has its own `fonts` module that uses `alloc` and `core` only
([internal/renderers/software/fonts.rs L5-L13](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/renderers/software/fonts.rs#L5-L13)). I did not read how glyphs reach that module in a build without `std`.

### Without an operating system

Slint runs on a microcontroller in a bare metal environment ([api/rs/slint/mcu.md L5](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/mcu.md#L5)). Its guide gives the recipe `cargo add slint@1.19 --no-default-features --features "compat-1-2 unsafe-single-threaded libm renderer-software"`
([mcu.md L31](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/mcu.md#L31)) and explains each feature ([L37-L45](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/mcu.md#L37-L45)). Slint keeps global state in `thread_local!`, which needs std; `unsafe-single-threaded` "changes Slint to use unsafe static for storage", and the caller promises to use Slint from one thread only. `libm` provides the floating point functions, and `renderer-software` selects the CPU renderer.

"Slint requires a global memory allocator in a bare metal environment with `#![no_std]`"
([mcu.md L20](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/mcu.md#L20)). The core crate starts with `#![no_std]` and `extern crate alloc`, imports `std` only behind its feature and swaps the thread-local storage behind `unsafe-single-threaded`
([internal/core/lib.rs L13-L36](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/core/lib.rs#L13-L36)). The `slint` crate's `std` feature forwards to the core and to the software renderer
([api/rs/slint/Cargo.toml L43](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/Cargo.toml#L43)). The software renderer is `#![no_std]`, denies unsafe code and runs "on microcontrollers (MCUs) such as STM32, ESP32, and RP2040 in `no_std` environments"
([internal/renderers/software/lib.rs L9-L16](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/renderers/software/lib.rs#L9-L16), [README L4-L7](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/renderers/software/README.md#L4-L7)).

The guide says that "most MCUs don't have GPUs. Instead, software rendering is used where all rendering is done by software on the CPU" ([mcu.md L248-L250](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/mcu.md#L248-L250)). The renderer has two modes: `render()` into a whole frame buffer, or `render_by_line()` "line by line and send each line of pixels to the screen, typically via the SPI", which needs memory for one line only
([mcu.md L255-L260](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/mcu.md#L255-L260), [software/api.rs L317](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/renderers/software/api.rs#L317), [L391](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/renderers/software/api.rs#L391)). The GPU renderers and the winit and Qt backends all list `std` in their features
([api/rs/slint/Cargo.toml L184-L238](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/api/rs/slint/Cargo.toml#L184-L238)).

### What Inuit should take

- Evidence that a property system, a layout engine and a software renderer fit in `no_std`
  with `alloc`, with the feature split `std`, `libm` and `unsafe-single-threaded`.
- The flat `ItemTreeNode` array with child count, child index and parent index.
- A line-at-a-time renderer mode for machines with too little memory for a frame buffer.
- A testing backend that drives the same app headlessly in CI.

### What Inuit should keep at a distance

- The license, which rules the code out for Inuit as the rules stand. Inuit allows MIT,
  Apache-2.0, ISC and BSD. GPLv3 is not one of them; Slint offers the Royalty-free license
  to developers who "do not want to use open source components under copyleft licenses"
  ([Royalty-free L7](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md#L7)). The Royalty-free license is not one of them either: it permits the software only "as part of a Desktop, Mobile, or Web
  Application", does not permit it "within Embedded Systems", and does not permit "the distribution of Application that exposes the APIs, in part or in total, of the Software"
  ([LicenseRef-Slint-Royalty-free-2.0.md L11](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md#L11), [L31-L35](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md#L31-L35)). A renderer library would be such an API, and Space's guest may count as an embedded system, which needs the paid license. The owner would have to decide; this study only records the text.
- The size (96,902 lines of compiler and 81,116 lines of core runtime) and the internal
  crates, which "do not follow the semver convention" ([software README L14-L15](https://github.com/slint-ui/slint/blob/3be3cc586e718a0c08f1611b575356799f6f9e0b/internal/renderers/software/README.md#L14-L15)).

## Iced

### Facts

| Item | Value |
| --- | --- |
| Repository | https://github.com/iced-rs/iced |
| Revision read | `1778a675d3183f40c2e7cc2ab3234fe03cdba734`, committed 2026-12-11T20:21:31+01:00, "Update `cryoglyph` with atlas `grow` optimization". The workspace version there is `0.15.0-dev` ([Cargo.toml L170](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/Cargo.toml#L170)). The tiny-skia renderer exists only in the released 0.14.0, tag `3997291f318a8bc06fa522f5579836fb3feb94df` (2025-12-07), so some lines below cite that tag. |
| Version on crates.io | 0.14.0, published 2025-12-07 ([API](https://crates.io/api/v1/crates/iced), read 2026-12-21). crates.io gives Rust 1.88 for it. |
| License | `license = "MIT"` in the workspace manifest ([Cargo.toml L173](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/Cargo.toml#L173)) |
| Rust version | `rust-version = "1.93"` at the revision read ([Cargo.toml L178](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/Cargo.toml#L178)) |
| Size | crates.io counts 1,248 Rust code lines in 10 files for the `iced` crate (506,178 bytes); it is a facade. `wc -l` at the revision read gives 16,384 lines under `core`, 36,099 under `widget`, 8,193 under `wgpu`, 5,202 under `graphics` and 3,361 under `vello_cpu`. |

### Layout or drawing

Iced follows Elm. A `view` function returns a `Widget`, an `update` function changes the
state for each `Message`, and a `Message` enum connects the two ([src/lib.rs L29-L73](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/src/lib.rs#L29-L73)). "An `Element` is a boxed `Widget`", and the box holds a trait object
([src/lib.rs L104-L105](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/src/lib.rs#L104-L105), [core/src/widget/element.rs L16-L26](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/widget/element.rs#L16-L26)).

The state that survives from one view to the next is a `Tree` with a tag, a state, a translation, a size and children
([core/src/widget/tree.rs L11-L26](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/widget/tree.rs#L11-L26)). "If the tag of the `Widget` matches the tag of the `Tree`, then the `Widget` proceeds with the reconciliation (i.e. `Widget::diff` is called). Otherwise, the whole `Tree` is recreated"
([tree.rs L51-L68](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/widget/tree.rs#L51-L68)). A `Widget` has `size`, `tag`, `state`, `diff`, `layout`, `draw`, `operate` and `update`
([core/src/widget.rs L40-L105](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/widget.rs#L40-L105)).

A frame is prepared in `UserInterface::build`. It boxes the root, reconciles the tree with `state.diff(&mut root)` and calls `root.layout(&mut state, renderer, &layout::Limits::new(Size::ZERO, bounds))`
([runtime/src/user_interface.rs L99-L128](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/runtime/src/user_interface.rs#L99-L128)). `draw` calls `renderer.reset(viewport)` and then `root.draw(...)`, so every widget draws itself again on every frame
([user_interface.rs L557-L580](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/runtime/src/user_interface.rs#L557-L580)).

Layout is Iced's own flex, "heavily inspired by the `druid` codebase" under Apache-2.0
([core/src/layout/flex.rs L1-L18](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/layout/flex.rs#L1-L18)). It sorts children into `Static`, `CrossFluid` and `MainFluid` ([L78-L84](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/layout/flex.rs#L78-L84)), writes the result into the children's trees and keeps its bookkeeping in a `Cache { metas: Vec<Meta> }` that the container retains ([L57-L68](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/layout/flex.rs#L57-L68), [L86-L106](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/layout/flex.rs#L86-L106)). Padding, positioning and atomic sizing sit beside it
([core/src/layout.rs L117](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/layout.rs#L117), [L169](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/layout.rs#L169), [L183](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/layout.rs#L183)).

The `Renderer` trait has layers, transformations, `fill_quad`, image allocation, a scale hint and `reset`
([core/src/renderer.rs L16-L88](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/renderer.rs#L16-L88)). The backends changed between the release and the revision read. The release 0.14.0 has `iced_wgpu` on wgpu 27 as its GPU renderer and `iced_tiny_skia` on tiny-skia 0.11, presented with `softbuffer`, as its CPU renderer; both are default features ([Cargo.toml L25-L31](https://github.com/iced-rs/iced/blob/3997291f318a8bc06fa522f5579836fb3feb94df/Cargo.toml#L25-L31), [L226](https://github.com/iced-rs/iced/blob/3997291f318a8bc06fa522f5579836fb3feb94df/Cargo.toml#L226), [tiny_skia/Cargo.toml L28-L34](https://github.com/iced-rs/iced/blob/3997291f318a8bc06fa522f5579836fb3feb94df/tiny_skia/Cargo.toml#L28-L34)). At the revision read, tiny-skia is gone from the tree and `iced_vello_cpu` on `vello_cpu` 0.4 takes its place beside `iced_wgpu` on wgpu 30 ([Cargo.toml L242-L247](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/Cargo.toml#L242-L247)).

In both, the default renderer is a `fallback::Renderer<A, B>`, an enum with a `Primary` and a `Secondary` renderer
([renderer/src/lib.rs L25-L31](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/renderer/src/lib.rs#L25-L31), [fallback.rs L20-L24](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/renderer/src/fallback.rs#L20-L24)). Both renderers are default features at both revisions.

### Text

Iced lays out text with cosmic-text. At the revision read it is a fork of that crate
pinned by git revision ([Cargo.toml L206-L207](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/Cargo.toml#L206-L207)). One global `FontSystem` wraps a `cosmic_text::FontSystem` in a `static` `OnceLock<RwLock<..>>`
([graphics/src/text.rs L118-L166](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/graphics/src/text.rs#L118-L166)). It names the system fonts per platform: on macOS ".SF NS", "Times New Roman" and "Menlo"; on Windows "Segoe UI", "Times New Roman" and "Consolas"
([text.rs L137-L151](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/graphics/src/text.rs#L137-L151)). A paragraph is a `cosmic_text::Buffer` that is sized, shaped with `shape_until_scroll` and read back with `layout_runs()`
([graphics/src/text/paragraph.rs L85-L114](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/graphics/src/text/paragraph.rs#L85-L114)). The wgpu backend rasterises glyphs through `cryoglyph`'s `TextRenderer` and `TextAtlas`
([wgpu/src/text.rs L75-L91](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/wgpu/src/text.rs#L75-L91)).

### Without an operating system

Iced needs std everywhere. No file under `src`, `core`, `widget`, `renderer`, `wgpu`, `graphics`, `vello_cpu`, `runtime` or `futures` contains `no_std` (search on 2026-12-21). Three places show the need:

- Widget state is `State::Some(Box<dyn Any>)`, and `Any` comes from `std::any` ([tree.rs L4](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/widget/tree.rs#L4), [L222-L228](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/widget/tree.rs#L222-L228)).
- The text module uses `std::sync::{Arc, OnceLock, RwLock, Weak}` ([graphics/src/text.rs L17-L19](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/graphics/src/text.rs#L17-L19)).
- The default executor is a thread pool, and `tokio` and `smol` are alternatives ([Cargo.toml L54-L59](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/Cargo.toml#L54-L59)).

No part of Iced is written for a target without an operating system.

### What Inuit should take

- Reconciliation by tag: a cheap comparison decides whether to diff a widget's children or
  to rebuild its state ([tree.rs L51-L68](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/widget/tree.rs#L51-L68)).
- One renderer trait with a small set of primitives, implemented by a GPU backend and by a
  CPU backend behind one enum, so a widget draws the same way on either ([renderer.rs L16-L88](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/renderer.rs#L16-L88), [fallback.rs L20-L24](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/renderer/src/fallback.rs#L20-L24)).
- A layout `Cache` kept per container, so a repeated layout does not allocate
  ([flex.rs L57-L68](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/layout/flex.rs#L57-L68)).

### What Inuit should keep at a distance

- The element tree, which boxes every widget as a trait object on every view
  ([element.rs L16-L26](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/core/src/widget/element.rs#L16-L26)) and stores state as `Box<dyn Any>`.
- The whole crate as a dependency, since every part needs std.
- The forked and git-pinned text crates (`cosmic-text`, `cryoglyph`, `winit`), which are
  not releases ([Cargo.toml L206-L207](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/Cargo.toml#L206-L207), [L248](https://github.com/iced-rs/iced/blob/1778a675d3183f40c2e7cc2ab3234fe03cdba734/Cargo.toml#L248)).

## Makepad

### Facts

| Item | Value |
| --- | --- |
| Repository | https://github.com/makepad/makepad |
| Revision read | `15cf31c3a0f67f762acf7c382b8322554b6415d3`, committed 2026-12-02T01:27:55+01:00, "Workspace, cargo-makepad and docs" |
| Version on crates.io | `makepad` 0.1.0, published 2019-12-09, which is the only release ([API](https://crates.io/api/v1/crates/makepad), read 2026-12-21). The current code comes from git. Its crates declare `makepad-platform` 2.0.0, `makepad-draw` 2.0.0 and `makepad-widgets-core` 2.0.0 ([platform/Cargo.toml L2-L3](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/Cargo.toml#L2-L3), [draw/Cargo.toml L2-L3](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/Cargo.toml#L2-L3)). |
| License | The `LICENSE` file is "MIT License, Copyright (c) 2023 Makepad B.V." The crate manifests say `license = "MIT OR Apache-2.0"` ([draw/Cargo.toml L7](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/Cargo.toml#L7), [platform/Cargo.toml L7](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/Cargo.toml#L7)). |
| Rust version | None declared. The three manifests above and `libs/math/Cargo.toml` have no `rust-version` line. The README says "Rust toolchain (stable works for native)" ([README.md L34](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/README.md#L34)). |
| Size | crates.io gives 32,400 bytes and 3,122 code lines for the 2019 release. `wc -l` at the revision read gives 45,167 lines under `draw/src`, 126,756 under `platform/src`, 152,073 under `platform/hal/src`, 75,332 under `platform/script/src`, 15,435 under `platform/shader/src` and 147,844 under `widgets/core/src`. |

### Layout or drawing

The README calls Makepad "an AI-accelerated application and game development environment for Rust" with "a live-editable design language" ([README.md L8](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/README.md#L8)) and "a cross-platform UI runtime for native and web targets" ([L16](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/README.md#L16)).

At this revision the design language lives inside Rust through `script_mod!`. A widget is an object literal that inherits from another with `set_type_default() do`, sets properties with `key: value`, adds a per-instance value with `key := {}`, overrides a nested object with `key +: {}`, and declares per-instance shader values with `instance(0.0)`. The button is written that way in 47 lines, with `text: "Button"`, `width: Fit`, `padding: theme.mspace_1{...}` and `draw_text +: { hover: 0.0 ... instance(0.0) }`
([widgets/core/src/button.rs L14-L60](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/widgets/core/src/button.rs#L14-L60)). The language is run by `makepad-script`, described as "Makepad script (splash)" ([platform/script/Cargo.toml L2-L7](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/script/Cargo.toml#L2-L7)). Doc comments in `/** ... */` attach to the field or object that follows them ([platform/script/src/docs.rs L14-L34](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/script/src/docs.rs#L14-L34)).

A draw item is a `#[repr(C)]` struct whose `#[live]` fields are the instance data. `DrawQuad` holds `draw_vars`, `rect_pos`, `rect_size`, `draw_clip`, `depth_clip`, `draw_depth` and two pads
([draw/src/shader/draw_quad.rs L129-L150](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/shader/draw_quad.rs#L129-L150)). Its `draw` method appends one instance to the current draw list with `cx.add_aligned_instance(&mut self.draw_vars)`
([L251-L258](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/shader/draw_quad.rs#L251-L258)). A draw list can skip drawing when nothing changed: `begin_maybe(cx, will_redraw)` returns a `Redrawing` value
([draw/src/draw_list_2d.rs L15-L29](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/draw_list_2d.rs#L15-L29)).

The shader of a draw item is written in Makepad's own language, also inside `script_mod!`. It declares three uniform buffers (`draw_call`, `draw_pass`, `draw_list`), one vertex buffer, and the functions `fn vertex(self) -> vec4`, `fn pixel(self) -> vec4` and `fn fragment(self) -> vec4`
([draw_quad.rs L10-L20](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/shader/draw_quad.rs#L10-L20), [L346-L356](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/shader/draw_quad.rs#L346-L356)). `DrawColor` inherits `DrawQuad` and replaces `pixel` ([L121-L126](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/shader/draw_quad.rs#L121-L126)). The `makepad-shader` crate turns the shader into an IR, "Shared shader IR, reflection and native backend emission" ([platform/shader/src/lib.rs L1](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/shader/src/lib.rs#L1)), and emits it for five backends: Metal, WGSL, HLSL, GLSL and Rust
([platform/shader/src/shader_backend.rs L12-L19](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/shader/src/shader_backend.rs#L12-L19)). The Rust output is "Rust source from the shader IR, retained for compiler validation" ([shader_ir_rust.rs L1-L13](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/shader/src/shader_ir_rust.rs#L1-L13)).

I looked for an engine named "C2" and found no such identifier in the sources at this revision. The 2D drawing context is `Cx2d`, which draws into a `DrawList2d` and moves a "turtle" for layout ([draw/src/cx_2d.rs L1-L12](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/cx_2d.rs#L1-L12)). A widget's `begin` and `end` bracket `begin_turtle` and `end_turtle`, and `draw_walk` takes a rect from `walk_turtle`
([draw_quad.rs L227-L249](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/shader/draw_quad.rs#L227-L249)).

The platform layer is `makepad-hal`, "the command/event interface below Cx (windows, GPU resources, input, timers), its session tables, GPU ledger and a headless backend" ([platform/hal/Cargo.toml L6](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/Cargo.toml#L6)). "A backend is chosen at `hal_open`" ([platform/hal/src/backend/mod.rs L1](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/src/backend/mod.rs#L1)). Metal draws through a `CAMetalLayer` on macOS and iOS ([apple/metal/layers.rs L168](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/src/backend/apple/metal/layers.rs#L168), [metal/pipeline.rs L551](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/src/backend/apple/metal/pipeline.rs#L551)). Windows uses D3D11 ([windows/mod.rs L2](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/src/backend/windows/mod.rs#L2)). Linux and Android have Vulkan and GLES 3 through EGL, the latter for "Linux machines without a usable Vulkan device, Android devices" ([backend/mod.rs L28-L31](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/src/backend/mod.rs#L28-L31), [gl/mod.rs L1-L10](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/src/backend/gl/mod.rs#L1-L10)). The web target goes through a wasm bridge and JavaScript ([platform/src/os/web/web_gl.rs L1-L12](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/src/os/web/web_gl.rs#L1-L12)). A headless backend runs "with no OS and no GPU" ([backend/headless.rs L1-L7](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/src/backend/headless.rs#L1-L7)).

### Text

Makepad has its own text stack in `draw/src/text`. It shapes with `rustybuzz` ([shaper.rs L10-L11](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/text/shaper.rs#L10-L11)), breaks lines with its own `find_line_breaks` ([line_break.rs](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/text/line_break.rs)), lays out runs in a `Layouter` ([layouter.rs L162](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/text/layouter.rs#L162)) and rasterises glyphs with a `Rasterizer` ([layouter.rs L10](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/text/layouter.rs#L10)). Glyph outlines and signed-distance fields come from `makepad-font-core` ([text/mod.rs L24](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/text/mod.rs#L24)). The draw crate also depends on `unicode-bidi`, `unicode-script`, `unicode-segmentation` and `ttf-parser`
([draw/Cargo.toml L18-L25](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/Cargo.toml#L18-L25)).

### Without an operating system

Makepad needs std. No file under `draw/src`, `platform/src`, `platform/hal/src`, `platform/shader/src`, `platform/script/src`, `widgets/core/src` or `libs/math/src` contains `no_std` (search on 2026-12-21). Three places show the need:

- The draw list uses `std::cell::Cell`, `std::collections::HashSet` and `std::sync::{Arc, atomic::Ordering}` ([platform/src/draw_list.rs L21-L26](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/src/draw_list.rs#L21-L26)).
- The text layouter uses `std::{cell::RefCell, rc::Rc}` ([draw/src/text/layouter.rs L16-L23](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/text/layouter.rs#L16-L23)).
- The script engine uses `std::marker::PhantomData` and `std::str::from_utf8_unchecked` ([platform/script/src/docs.rs L64](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/script/src/docs.rs#L64), [L72](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/script/src/docs.rs#L72)).

Makepad has no software rasteriser. Its headless backend accepts and checks commands but "there is no raster here", and a pixel readback answers `NO_RASTER` ([headless.rs L1-L7](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/hal/src/backend/headless.rs#L1-L7)). Every drawing backend listed above is a GPU backend, except the headless one.

### What Inuit should take

- One plain `#[repr(C)]` struct per kind of draw item, appended as one instance per draw
  ([draw_quad.rs L129-L150](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/shader/draw_quad.rs#L129-L150), [L251-L258](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/shader/draw_quad.rs#L251-L258)).
- A shader language that compiles to several GPU languages and to Rust, which is a way to
  check a GPU shader and a CPU implementation against one source
  ([shader_backend.rs L12-L19](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/shader/src/shader_backend.rs#L12-L19)).
- `begin_maybe(cx, will_redraw)`, which lets a subtree keep its previous drawing
  ([draw_list_2d.rs L19-L21](https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/draw/src/draw_list_2d.rs#L19-L21)).

### What Inuit should keep at a distance

- The platform, the HAL and the script engine. They need std, threads, windows and a GPU.
- The DSL as a runtime. Makepad's language runs in a VM of about 75,000 lines, and it
  edits designs while the app runs, which a renderer that reads a finished tree does not need.
- The crate on crates.io, which was published in 2019.

## Comparison

| Crate | Role | Version | License | Needs std | Text | Smallest useful part |
| --- | --- | --- | --- | --- | --- | --- |
| Xilem | Diffs a view tree into Masonry widgets | 0.5.0 | Apache-2.0 | `xilem_core` does not; the rest does | None of its own; Masonry uses Parley | `xilem_core`, 3,851 code lines, `no_std` with `alloc` |
| Taffy | Flexbox, grid and block layout | 0.17.0 | MIT | No | None; a measure function reports leaf sizes | Flexbox and block through the low-level traits, with no dependency |
| Parley | Shaping, line breaking and alignment of styled text | 0.14.0 | Apache-2.0 OR MIT | No, with `libm` and without `system` | HarfRust shaping, `icu` line breaking, Fontique fonts | `parley` with `libm`, without `system` |
| Fontique | Font enumeration, matching and fallback | 0.14.0 | Apache-2.0 OR MIT | No, with `libm` and without `system` | Picks fonts; does not shape | `fontique` with fonts registered from memory |
| Slint | Declarative UI toolkit with its own markup | 1.19.1 | GPL-3.0-only OR Royalty-free OR commercial | No, with `unsafe-single-threaded`, `libm` and `renderer-software` | Parley with `std`; a separate `fonts` module without | The software renderer and the core, both outside Inuit's license rules |
| Iced | Elm-style UI toolkit | 0.14.0 | MIT | Yes, in every crate | cosmic-text | None that builds without std |
| Makepad | UI platform with a live design language and its own shaders | 0.1.0 on crates.io; 2.0.0 crates from git | MIT; crate manifests say MIT OR Apache-2.0 | Yes, in every crate | `rustybuzz`, own line breaking and glyph rasteriser | None that builds without std or a GPU |

Five of the seven have a part that builds without std: `xilem_core`, Taffy, Parley,
Fontique and Slint's core with its software renderer. The first four are MIT or Apache-2.0.
Slint's part is the only CPU renderer among them, and it is the one part that Inuit's
license rules exclude. Iced and Makepad need std in every crate.

## Not verified

- Nothing was built and no benchmark was run. Every "builds without std" statement comes
  from a `#![no_std]` line, a feature list or a CI file, not from a build on this machine.
- No binary size was measured for any crate. The sizes in the tables are the `.crate`
  file sizes from crates.io and line counts.
- Fontique: the repository URL given for this study does not exist, so I read the crate
  inside `linebender/parley`. I did not find a web backend in the v0.14.0 tag or in the revision
  read, and I did not look at older releases.
- Makepad: I looked for an engine named "C2" and found no such identifier, so I read
  `Cx2d` instead. I read only this
  revision, in which shaders are written inside `script_mod!`; I did not read how earlier
  revisions wrote shaders. I did not confirm whether the web backend uses WebGL, WebGPU or
  both. I did not read how the Rust output of a shader is used beyond "compiler validation".
- Slint: I read the 1.20.0 development tree, not the published 1.19.1. I did not read the
  `renderer-vello` feature or the Skia renderer's build requirements. Whether Space's guest
  is an "Embedded System" in the sense of the Royalty-free license is a question for a
  lawyer, not for this study.
- Iced: I read the architecture at the 0.15.0 development revision and the tiny-skia
  renderer only at the 0.14.0 tag. I did not check whether `cosmic-text`, `vello_cpu` or
  `cryoglyph` can build without std.
- Taffy: the README's benchmark table is for an older Taffy commit, `e747f6e`.
- Xilem: whether `anymore` and `tracing` build without std was not checked.
- Parley: the revision read is after the 0.14.0 release; I did not compare the two.

## Sources

Read on 2026-12-21 unless a date is given.

- Xilem, cloned at `1d3c28180377af3482bfabdd34382b91c20b40da`: https://github.com/linebender/xilem. Files read: `Cargo.toml`, `LICENSE`, `xilem/Cargo.toml`, `xilem/src/lib.rs`, `xilem/src/driver.rs`, `xilem_core/Cargo.toml`, `xilem_core/src/lib.rs`, `xilem_core/src/view.rs`, `xilem_masonry/src/view/button.rs`, `masonry_core/Cargo.toml`, `masonry_winit/Cargo.toml`. Release tag `v0.5.0` fetched for comparison.
- Taffy, cloned at `c74da34971bf2dceb597dedb937e7dbbf83a96dc`: https://github.com/DioxusLabs/taffy. Files read: `Cargo.toml`, `README.md`, `.github/workflows/ci.yml`, `src/lib.rs`, `src/tree/taffy_tree.rs`, `src/tree/cache.rs`, `src/util/sys.rs`, `src/compute/mod.rs`, `src/compute/flexbox.rs`.
- `slotmap` v1.1.1 `Cargo.toml` and `src/lib.rs`: https://github.com/orlp/slotmap/blob/2d56154b9b628f7d7a506f24ebc4f55a13ec8fed. `rustc-hash` 2.1.5 `Cargo.toml` and `src/lib.rs`: https://github.com/rust-lang/rustc-hash/blob/10a4c073f35fa1d18d7b9d7b4389ecd92d4a9225. `smallvec` 1.13.2 `Cargo.toml`: https://github.com/servo/rust-smallvec/blob/0089d0a15bee4792a575b9c51e9d7ace39b3957c.
- Parley and Fontique, cloned at `72c81852240145492b47a1e3e26d4717bc616920`: https://github.com/linebender/parley. Files read: `Cargo.toml`, `.github/workflows/ci.yml`, `parley/Cargo.toml`, `parley/src/lib.rs`, `parley/src/context.rs`, `parley/src/font.rs`, `parley/src/builder.rs`, `parley/src/layout/layout.rs`, `parley/src/layout/line_break.rs`, `parley/src/shape/mod.rs`, `parley_engine/Cargo.toml`, `fontique/Cargo.toml`, `fontique/src/lib.rs`, `fontique/src/backend/mod.rs`, `fontique/src/backend/coretext.rs`, `fontique/src/backend/dwrite.rs`, `fontique/src/backend/fontconfig.rs`, `fontique/src/backend/android.rs`, `fontique/src/collection/mod.rs`, `fontique/src/source.rs`, `fontique/src/source_cache.rs`. The URL https://github.com/linebender/fontique answered "repository not found".
- Slint, cloned at `3be3cc586e718a0c08f1611b575356799f6f9e0b`: https://github.com/slint-ui/slint. Files read: `Cargo.toml`, `README.md`, `LICENSE.md`, `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md`, `api/rs/slint/Cargo.toml`, `api/rs/slint/mcu.md`, `api/rs/build/lib.rs`, `internal/core/Cargo.toml`, `internal/core/lib.rs`, `internal/core/item_tree.rs`, `internal/core/item_rendering.rs`, `internal/core/layout.rs`, `internal/core/properties.rs`, `internal/core/textlayout/sharedparley.rs`, `internal/compiler/generator/rust.rs`, `internal/renderers/software/lib.rs`, `internal/renderers/software/README.md`, `internal/renderers/software/api.rs`, `internal/renderers/software/fonts.rs`, `internal/renderers/femtovg/README.md`, `internal/renderers/skia/README.md`, `internal/backends/testing/README.md`, `examples/mcu-board-support/README.md`.
- Iced, cloned at `1778a675d3183f40c2e7cc2ab3234fe03cdba734`, with tag `0.14.0` (`3997291f318a8bc06fa522f5579836fb3feb94df`) fetched for the tiny-skia renderer: https://github.com/iced-rs/iced. Files read: `Cargo.toml`, `src/lib.rs`, `core/src/widget.rs`, `core/src/widget/element.rs`, `core/src/widget/tree.rs`, `core/src/layout.rs`, `core/src/layout/flex.rs`, `core/src/layout/DRUID_LICENSE`, `core/src/renderer.rs`, `renderer/Cargo.toml`, `renderer/src/lib.rs`, `renderer/src/fallback.rs`, `runtime/src/user_interface.rs`, `graphics/Cargo.toml`, `graphics/src/text.rs`, `graphics/src/text/paragraph.rs`, `wgpu/Cargo.toml`, `wgpu/src/text.rs`; at the tag also `renderer/src/lib.rs`, `renderer/src/fallback.rs`, `tiny_skia/Cargo.toml`.
- Makepad, cloned at `15cf31c3a0f67f762acf7c382b8322554b6415d3`: https://github.com/makepad/makepad. Files read: `Cargo.toml`, `README.md`, `LICENSE`, `draw/Cargo.toml`, `draw/src/lib.rs`, `draw/src/cx_2d.rs`, `draw/src/draw_list_2d.rs`, `draw/src/shader/draw_quad.rs`, `draw/src/text/mod.rs`, `draw/src/text/layouter.rs`, `draw/src/text/shaper.rs`, `platform/Cargo.toml`, `platform/src/draw_list.rs`, `platform/src/os/web/web_gl.rs`, `platform/hal/Cargo.toml`, `platform/hal/src/backend/mod.rs`, `platform/hal/src/backend/headless.rs`, `platform/hal/src/backend/windows/mod.rs`, `platform/hal/src/backend/gl/mod.rs`, `platform/hal/src/backend/apple/metal/layers.rs`, `platform/hal/src/backend/apple/metal/pipeline.rs`, `platform/shader/Cargo.toml`, `platform/shader/src/lib.rs`, `platform/shader/src/shader_backend.rs`, `platform/shader/src/shader_ir_rust.rs`, `platform/script/Cargo.toml`, `platform/script/src/docs.rs`, `widgets/core/Cargo.toml`, `widgets/core/src/button.rs`, `libs/math/Cargo.toml`.
- crates.io API, read 2026-12-21: https://crates.io/api/v1/crates/xilem, `/xilem_core`, `/xilem_masonry`, `/taffy`, `/parley`, `/fontique`, `/slint`, `/iced`, `/makepad`, `/anymore`, `/tracing`, `/hashbrown`, `/slotmap`.
