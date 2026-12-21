# Halcyon: a study for Inuit

Halcyon describes itself as "A retained-mode, GPU-accelerated UI framework for building feature-rich applications in Rust"
([`Cargo.toml` L6](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L6)).
It is one crate, `halcyon-rs` with the library name `halcyon`, that draws with wgpu and opens windows with winit
([`Cargo.toml` L23-L33 and L53-L54](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L23-L54)).
An application writes a `Screen` that mounts widgets into a tree the engine owns. Each frame the engine lays out
the tree, paints it into a scene graph, batches the scene into a CPU-only draw plan and renders that plan with
wgpu ([`draw_plan_builder.rs` L4-L17](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan_builder.rs#L4-L17)).
This study read the source at the revision in the table. Nothing was built or run.

## Facts

| What | Value | Source |
| --- | --- | --- |
| Repository | `https://github.com/halcyon-framework/halcyon`, public, default branch `master`, created 2026-11-23 | [GitHub API](https://api.github.com/repos/halcyon-framework/halcyon), read 2026-12-21 |
| Revision read | `ce89aa19c56e7161278ffa96bf9804e26f010acf`, committed 2026-12-20T18:20:13+02:00, subject "docs(spec): correct local command intake qualification" | [Commit](https://github.com/halcyon-framework/halcyon/commit/ce89aa19c56e7161278ffa96bf9804e26f010acf) |
| License | MIT. The manifest says `license = "MIT"`. The license file reads "MIT License" and "Copyright (c) 2025-2026 Andrejs Gubarevs" | [`Cargo.toml` L5](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L5), [`LICENSE` L1-L3](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/LICENSE#L1-L3) |
| Latest version | Repository manifest: `0.287.2-beta`. crates.io: `0.280.0-beta`, published 2026-12-10, the newest of 8 versions, with no stable version | [`Cargo.toml` L3](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L3), [crates.io API](https://crates.io/api/v1/crates/halcyon-rs), read 2026-12-21 |
| Package | `halcyon-rs`, library `halcyon`, edition 2024, one package. The manifest has no `[workspace]` table | [`Cargo.toml` L1-L24](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L1-L24) |
| Rust version required | Not stated. The manifest has no `rust-version` field and crates.io records no `rust_version` for 0.280.0-beta. The tooling folder pins Rust 1.100.1 for its own tool | [`Cargo.toml`](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml), [`tools/application-tooling/rust-toolchain.toml`](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/tools/application-tooling/rust-toolchain.toml) |
| Status | "Halcyon is in beta". First public release 2026-11-25. In development since November 2025 | [`README.md` L55](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/README.md#L55), [L96-L98](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/README.md#L96-L98) |
| Maintainer | One person, "with extensive AI assistance. It has one human maintainer. External pull requests are not accepted at this time." | [`README.md` L114](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/README.md#L114) |
| Size | 2,076 tracked files, 55,648,973 bytes. 1,289 `.rs` files with 796,907 lines | Measured: file count and byte total from the [tree API](https://api.github.com/repos/halcyon-framework/halcyon/git/trees/ce89aa19c56e7161278ffa96bf9804e26f010acf?recursive=1); line counts from `git ls-files '*.rs' \| xargs wc -l` |
| Of which | `src/` has 677 `.rs` files and 530,750 lines, 126,531 of them in `src/tests`. `src/core` 149,734 lines, `src/widgets` 118,231, `src/three_d` 41,240, `src/renderer` 40,186 in 64 files plus 31 WGSL shaders of 2,927 lines, `src/platform` 11,243. `vendor/` 114,677 lines. `docs/specs` has 559 Markdown files with 218,687 lines | Measured with `git ls-files <dir> \| xargs wc -l` at the same revision |
| Kind | Retained widget tree. A scene graph per surface. A batched, CPU-only draw plan. GPU work through wgpu only, with WGSL shaders. I found no CPU rasterizer | [`draw_plan_builder.rs` L4-L26](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan_builder.rs#L4-L26), [`Cargo.toml` L33-L34](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L33-L34) |
| Windowing | winit 0.30.12 on native targets. A vendored derivative, `halcyon-winit` 0.30.14, on wasm32 | [`Cargo.toml` L53-L54](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L53-L54), [L64-L66](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L64-L66) |
| Text | rustybuzz shapes on every platform. Glyphs are rasterized by CoreText on macOS and iOS, DirectWrite on Windows, FreeType on other Unix systems and cosmic-text on wasm32. One glyph atlas on the GPU | [`text_shaper.rs` L1-L12](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/text_shaper.rs#L1-L12), [`platform/mod.rs` L22-L35](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/mod.rs#L22-L35) |
| Layout | Its own single-pass constraint layout, run by the widget tree. Rows and columns are `Flex` widgets | [`app.rs` L4912-L4977](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L4912-L4977), [`flex.rs` L18-L31](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/widgets/flex.rs#L18-L31) |
| Platforms tested | "Halcyon has been developed and tested primarily on macOS, with Windows 10 being the second most extensively tested platform". "Linux has received comparatively little testing so far" | [`README.md` L90-L92](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/README.md#L90-L92) |
| Other targets | WebAssembly, with 478 `target_arch = "wasm32"` lines in `src/`. iOS, with 108 `target_os = "ios"` lines. No Android code or mention in `src/`, the manifest, the README, the roadmap or the guides | Measured with `grep -rn 'target_arch = "wasm32"' src`; [`Cargo.toml` L59-L74](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L59-L74) |
| no_std | None. `grep -rn 'no_std'` over the project's own `.rs`, `.toml` and `.md` files finds nothing. The only hit is in the vendored `wgpu-hal` | Measured at the same revision |

## Design rationale

Halcyon states its reasons in three places. `PHILOSOPHY.md` says why the project exists. The guide page
`docs/guide/design-rationale.md` explains each architectural choice, and the specifications under
`docs/specs/` carry the rules that the guide refers to. The commit messages add little. Of the 644 commits
I could read, 36 have a body, and the subjects are short conventional-commit lines such as
"refactor(examples): simplify retained hello world".

**Purpose.** "Halcyon began as a framework for the author's own applications, rather than as an attempt to fill a
perceived gap in the open-source ecosystem. Its initial requirements came from demanding desktop applications,
including trading interfaces with frequently changing data, charts, large collections, complex layouts, and
sustained user interaction." ([`design-rationale.md` L43-L47](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L43-L47)).
The same page asks: "How does an interface preserve selection when a list changes? How can rapidly arriving data be
reflected without repeatedly rebuilding unaffected structure?" and answers: "These requirements shaped Halcyon's
emphasis on stable identity, retained structure, explicit state transitions, and GPU rendering."
([L55-L62](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L55-L62)).
The philosophy adds: "Rust should be a practical choice for the software people use every day. Not just the
systems running underneath it." ([`PHILOSOPHY.md` L3-L5](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/PHILOSOPHY.md#L3-L5)).

**Why retained mode.** "A control is more than what is visible at a particular instant. It can have interaction
state, focus, an active edit, animation state, cached measurements, and relationships to other elements. Halcyon
therefore models the interface as a persistent WidgetTree. Changes to application data do not inherently require
replacing widget instances." The page also names the cost: "Retained mode is not automatically faster or simpler
merely because objects persist." ([`design-rationale.md` L115-L132](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L115-L132)).

**Why GPU first.** "GPU rendering is part of Halcyon's architectural model, rather than a later optimization applied
to a fundamentally different drawing system. The intended separation is between the semantic and geometric
description of an interface and the GPU work needed to present it." The stated cost: "GPU resource lifetimes,
synchronization, backend differences, shader correctness, text rasterization, and presentation all require careful
handling." ([`design-rationale.md` L142-L163](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L142-L163)). The README adds: "No high-end GPU is required for everyday UI." ([`README.md` L12](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/README.md#L12)).

**Why a constitution.** "In a complex framework, a change can be locally correct and globally wrong." The
Constitution, `SPEC-HAL-002`, "defines the common architectural invariants that all subsystems must respect" and
says of itself: "If any SPEC or component contradicts this document, **this document wins**." ([`design-rationale.md` L172-L183](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L172-L183), [`SPEC-HAL-002` L26](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-002-Constitution-and-Architectural-Invariants.md#L26)).
It names six pillars: retained-mode ownership, explicit phase separation, identity through IDs rather than references, "Pure Data In, Explicit Actions Out", a GPU-first rendering model, and engine sovereignty ([`SPEC-HAL-002` L32-L71](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-002-Constitution-and-Architectural-Invariants.md#L32-L71)).

**Why ordered phases.** "Events, structural changes, layout, scene construction, and rendering have different
responsibilities. They also have different requirements for reading and changing state." The frame order is fixed
as intake, deferred mutations, rebuild, layout, scene build and GPU render. "The optimization question is
therefore not how to bypass a phase, but how to establish that the phase has no relevant work to perform." ([`design-rationale.md` L283-L305](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L283-L305), [`SPEC-HAL-002` L517-L537](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-002-Constitution-and-Architectural-Invariants.md#L517-L537)).

**Why IDs.** "The WidgetTree is the sole owner of widget instances. Other components identify UI objects through the
framework's identifiers rather than keeping persistent references to those objects." The reason given is that a
widget can be moved or removed while other parts still refer to its role, and that in a virtualized list
"selection must refer to the logical item, not to the currently visible row that happens to display it." ([`design-rationale.md` L254-L270](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L254-L270)).

**Why the engine owns input meaning.** "Halcyon distinguishes platform transport from the meaning of an
interaction." The Constitution puts it this way: "The operating system is **transport only** — it delivers events
and presents frames, but owns no semantics." The reason: "to avoid multiple independent owners making conflicting
decisions about the same interface." ([`design-rationale.md` L363-L377](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L363-L377), [`SPEC-HAL-002` L69-L70](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-002-Constitution-and-Architectural-Invariants.md#L69-L70)).

**Why so many specifications.** "Source code describes what a particular implementation does. It does not
necessarily explain which behavior is intentional, which assumptions other components may rely on, or which
seemingly harmless changes would invalidate those assumptions." And: "When documentation and implementation
disagree, the discrepancy must remain visible until it is resolved." ([`design-rationale.md` L207-L245](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L207-L245)).

**A principle that bears on Inuit.** The oldest design document lists "Principle 6: No Web Stack Influence" with
"No HTML/CSS/DOM terminology", "No MVVM/React patterns" and "Native desktop first". Its dependency policy forbids
"No GUI frameworks of any kind as inspiration or code reference", naming GTK, Qt, Dear ImGui, egui, Druid, Iced,
Flutter, SwiftUI and React Native, because "Their paradigms must not contaminate Halcyon's design". That document
is a draft dated 2025-11-17 ([`SPEC-HAL-000` L1-L5](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-000-Glossary-Naming-Principles.md#L1-L5), [L196-L231](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-000-Glossary-Naming-Principles.md#L196-L231), [L285-L292](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-000-Glossary-Naming-Principles.md#L285-L292)).

**Why native glyph rasterizers.** The text backend specification lists the problems of its earlier pipeline:
"Inconsistent rasterization fidelity across platforms. Glyph positions differ subtly from native APIs. Font
fallback unreliable and inconsistent. Metrics mismatch with OS-rendered text." It then asks for a text system that
"Uses native OS font and rasterization APIs" ([`SPEC-HAL-047` L39-L63](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-047-Native-Text-Backends.md#L39-L63)).
A later specification moved shaping to rustybuzz and lists the reason as bullets: "Official HarfBuzz port", "Pure Rust", "No C ABI", "No native dependencies", "WASM-safe" ([`SPEC-HAL-065` L47-L64](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-065-Complex-Text-Shaping.md#L47-L64)).

**Why retained value updates.** "The current public path cannot express the common trading-UI event", which the page shows as a change where "value changed" but "geometry and structure did not change". "Consumers therefore use layout invalidation as a repaint signal." The fix lets an update say that only paint changed, so layout is skipped ([`SPEC-HAL-354` L47-L75](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-354-Retained-Value-Updates-and-Scene-Fragments.md#L47-L75)).

### What the code does, against the rationale

| What the authors say | What the code does at this revision | Verdict |
| --- | --- | --- |
| The interface is a persistent `WidgetTree` and objects are known by IDs | `WidgetTree` holds `nodes: Vec<Option<WidgetNode>>` and `id_to_node`, and each node owns a `Box<dyn Widget>`. Two ID types are "intentionally NOT convertible" | Matches. [`widget_tree.rs` L350-L353](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L350-L353), [L632-L637](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L632-L637), [`utils/id.rs` L7-L15](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/utils/id.rs#L7-L15) |
| Every frame runs intake, deferred mutations, rebuild, layout, scene build and GPU render in that order | The loop applies "Deferred Mutation Phase" before layout, later diffs the scene and builds the draw plan, then compiles and renders | Matches in the code I read. [`run.rs` L2165-L2169](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app/run.rs#L2165-L2169), [L2641-L2649](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app/run.rs#L2641-L2649), [L2779-L2792](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app/run.rs#L2779-L2792) |
| The renderer works on a frozen scene and "never read from WidgetTree during GPU submission" | `DrawPlanBuilder` is "the ONLY consumer of SceneGraph" and "WgpuRenderer never imports or sees SceneGraph". `DrawPlan` holds "No GPU handles" | Matches as a module boundary. I did not check it at run time. [`draw_plan_builder.rs` L19-L26](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan_builder.rs#L19-L26), [`draw_plan.rs` L22-L26](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan.rs#L22-L26), [`SPEC-HAL-002` L586](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-002-Constitution-and-Architectural-Invariants.md#L586) |
| A value change that leaves geometry alone does not run layout | A widget's update reports paint, subtree paint and layout effects separately. A node repainted only when its paint is dirty or it has no cached scene | Matches. [`typed_access.rs` L225-L237](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree/typed_access.rs#L225-L237), [`app.rs` L6597-L6618](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L6597-L6618) |
| "No high-end GPU is required for everyday UI" | A wgpu adapter is still requested at startup with `force_fallback_adapter: false`. The only CPU fallback switch turns GPU rounded clipping off. Nothing draws without a GPU adapter or a software implementation of one | Not shown by the code. [`README.md` L12](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/README.md#L12), [`wgpu_renderer.rs` L1520-L1557](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L1520-L1557), [L1660-L1667](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L1660-L1667), [L2175](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L2175) |
| Native backends "perform RASTERIZATION ONLY" (later rule); the older text specification wanted "DirectWrite for shaping + raster" | rustybuzz shapes on every platform and each backend rasterizes glyph bitmaps | The later rule is what the code does. The older text is superseded. [`native_font_backend.rs` L1-L10](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend.rs#L1-L10), [`SPEC-HAL-047` L87-L90](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-047-Native-Text-Backends.md#L87-L90) |
| Documentation and implementation must not disagree silently | Three gaps are visible. The agent guide describes `src/core/agent_server.rs`, but a test asserts the agent modules are absent. The vendored `wgpu-hal` notes say the root manifest patches it, but the manifest has no `[patch]` table and the lock file takes `wgpu-hal` 31.0.1 from crates.io. All 21 guide pages are pinned to revisions older than this one | The project records such gaps itself. [`agent-and-remote-control.md` L22-L25](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/agent-and-remote-control.md#L22-L25), [`src/tests/mod.rs` L54-L60](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/tests/mod.rs#L54-L60), [`HALCYON-BACKPORT.md` L26-L28](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/vendor/wgpu-hal-30.0.2/HALCYON-BACKPORT.md#L26-L28), [`Cargo.lock` L3059-L3061](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.lock#L3059-L3061) |

## Drawing

Halcyon draws in four stages, each owned by a different module. The build module's header gives the chain: widgets
paint into `SceneBuilder`, which yields one `SceneGraph` per surface. `DrawPlanBuilder::build_multi()` turns each scene
into a `DrawPlan`, described as "CPU-only, no GPU". `WgpuRenderer::compile_multi()` and `render_multi()` then upload
buffers and record commands
([`draw_plan_builder.rs` L9-L17](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan_builder.rs#L9-L17)).

**Scene.** A `SceneGraph` is a `Vec<SceneNode>` and a clear colour
([`scene/mod.rs` L1292-L1301](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/scene/mod.rs#L1292-L1301)).
`SceneNode` is an enum with 26 variants. Among them are rectangles with and without borders, rounded rectangles, text, images, clip, layer and scroll nodes, lines, circles and ellipses, paths, shadows, gradients, an SDF rounded rectangle, a color-picker area, a radial gauge, frosted glass, luminous contours and a retained fragment
([L446-L504](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/scene/mod.rs#L446-L504)).
Clip, layer and scroll nodes hold `children: Vec<SceneNode>`, so the scene is a tree, not a flat list
([L795-L829](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/scene/mod.rs#L795-L829)).
`SceneBuilder` keeps a clip stack and a scroll stack, and its contract says: "SceneBuilder NEVER invents identity. All
`key` values come from widgets." A node with no key is "ephemeral (recreated every frame)"
([L1408-L1425](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/scene/mod.rs#L1408-L1425)).
A cached fragment is appended as an `Arc<[SceneNode]>` "without cloning its nodes"
([L1540-L1554](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/scene/mod.rs#L1540-L1554)).

**Batching.** The batcher provides "deterministic batching of scene graph primitives to minimize GPU draw calls while
maintaining correct Z-order and clip semantics". Two primitives share a batch only when their `DrawBatchKey` is equal.
The key holds the z layer, a hash of the clip stack, the pipeline, a texture id, an image generation and a shape type.
There are 14 pipeline ids, among them rect, text, line, image, shape, path, shadow, gradient and frosted glass
([`batcher.rs` L5-L34](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/batcher.rs#L5-L34),
[L248-L303](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/batcher.rs#L248-L303)).

**Draw plan and GPU.** `DrawPlan` "contains all the data needed for rendering without any GPU handles". A rect vertex is
a position in normalized device coordinates and a colour in linear RGBA
([`draw_plan.rs` L5-L6](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan.rs#L5-L6),
[L43-L54](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan.rs#L43-L54)).
At startup the renderer asks wgpu for an adapter from `Backends::PRIMARY` with `PowerPreference::HighPerformance`, no
required features and the default limits
([`wgpu_renderer.rs` L1653-L1688](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L1653-L1688)).
Rectangular clips become GPU scissors (`pass.set_scissor_rect`)
([L5570](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L5570)).
Rounded clips are evaluated in the fragment shader with an antialiasing radius
([`rect.wgsl` L14-L26](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/shaders/rect.wgsl#L14-L26))
and can be switched off through `gpu_rounded_clips_enabled`
([`wgpu_renderer.rs` L2175](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L2175)).
The pipelines either use wgpu's default multisample state or set the sample count to 1, so the smooth edges come from
the shaders and not from multisampling
([L2335](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L2335),
[L2653-L2657](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L2653-L2657)).
Colour is blended premultiplied
([`rect.wgsl` L1-L3](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/shaders/rect.wgsl#L1-L3)).
Filled vector paths are tessellated with `lyon_tessellation`
([`path/fill.rs` L3](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/path/fill.rs#L3)).
GPU resources are tagged with a `FrameEpoch` that advances "only after `queue.submit()` and `queue.present(output)`
succeed" ([`renderer/mod.rs` L109-L132](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/mod.rs#L109-L132)).

**Beyond rectangles.** Most of the extra scene variants have their own WGSL shader; `src/renderer/shaders/` holds 31
shader files. A `CustomRenderPass` lets an application draw its own WGSL into an offscreen texture that the ordinary
scene then samples. The authors call it "a bounded extension mechanism, not unrestricted access to the renderer"
([`design-rationale.md` L408-L416](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L408-L416)).
A separate [`three_d` module](https://github.com/halcyon-framework/halcyon/tree/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/three_d)
of 41,240 lines holds files named for PBR materials, direct and indirect shadows and HDR, which the rationale
describes as "physically based materials, lighting, shadows, reflections, and glass effects"
([`design-rationale.md` L80-L84](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L80-L84)).

**No CPU painter.** `should_use_cpu_fallback` returns true for adapters whose name contains SwiftShader, "software" or
llvmpipe, for the OpenGL backend and for some older Intel graphics. Its only effect is
`gpu_rounded_clips_enabled: !use_cpu_fallback`
([`wgpu_renderer.rs` L1520-L1557](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L1520-L1557)).
I found no code that fills pixels for the 2D scene on the CPU.

## Text and layout

**Text.** Shaping runs everywhere through `TextShaper`: "This module is the ONLY shaping engine in Halcyon. Native
backends (DirectWrite, CoreText, FreeType) perform rasterization only."
([`text_shaper.rs` L11-L12](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/text_shaper.rs#L11-L12)).
Each platform rasterizes glyph bitmaps behind one trait with two methods, `font_metrics` and `rasterize_glyph`. The
output is a `GlyphBitmap` in one of two formats, `Grayscale` (one byte per pixel, the default) and `SubpixelRgb`
(reserved)
([`native_font_backend.rs` L17-L71](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend.rs#L17-L71)).
The four adapters are CoreText with CoreGraphics on macOS and iOS
([`native_font_backend_coretext.rs` L1-L6](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend_coretext.rs#L1-L6)),
DirectWrite on Windows
([`native_font_backend_directwrite.rs` L1-L6](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend_directwrite.rs#L1-L6)),
FreeType on other Unix systems, with the warning "The rasterizer MUST use the exact same font bytes as the shaper"
([`native_font_backend_freetype.rs` L6-L12](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend_freetype.rs#L6-L12)),
and cosmic-text with swash on wasm32
([`native_font_backend_glyphon.rs` L16-L20](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend_glyphon.rs#L16-L20)).
The engine keeps a shape cache with room for 4,096 entries and a metrics cache with room for 64
([`backend_text_engine.rs` L27-L28](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/backend_text_engine.rs#L27-L28)).
Paragraph layout runs "Paragraph → Spans → Runs → Lines" with cluster-aware line breaking, font fallback and
alignment ([`paragraph.rs` L1-L17](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/paragraph.rs#L1-L17));
the older `LineBreaker` is marked deprecated
([`text_linebreaker.rs` L3-L9](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/text_linebreaker.rs#L3-L9)).
The Constitution requires that text layout "must not persist cross-frame" and "may be cached only via stable keys"
([`SPEC-HAL-002` L467-L474](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-002-Constitution-and-Architectural-Invariants.md#L467-L474)).
Glyphs go into one GPU atlas keyed by font, glyph, pixel size and format, with four horizontal subpixel bins
([`glyph_atlas.rs` L1-L7](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/glyph_atlas.rs#L1-L7),
[L42-L61](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/glyph_atlas.rs#L42-L61)).
A text node in the scene stores the string, a font size, a colour and an optional font binding
([`scene/mod.rs` L713-L724](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/scene/mod.rs#L713-L724)).
Glyph coverage is prepared when the renderer compiles the frame, and that result is "Preparation evidence only; it does
not certify GPU execution or presentation"
([`text_realization.rs` L40-L56](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/text_realization.rs#L40-L56)).
The text shader samples one grayscale coverage value, applies a gamma and writes premultiplied colour
([`text.wgsl` L63-L77](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/shaders/text.wgsl#L63-L77)).

**Layout.** One function lays out the whole tree: `layout_tree(tree, root, constraints, theme, text_engine, signals)`
returns a size ([`app.rs` L4912-L4925](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L4912-L4925)).
Each widget receives `Constraints` with a minimum and a maximum width and height
([`layout.rs` L98-L106](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/layout.rs#L98-L106))
and returns a `LayoutResult` with a size, a content size and two scroll fields
([L22-L32](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/layout.rs#L22-L32)).
A node whose layout is clean and whose constraints are unchanged returns its cached size
([`app.rs` L4989-L5005](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L4989-L5005)).
To satisfy the borrow checker, layout temporarily takes the widget out of the tree and puts it back afterwards
([L5012-L5046](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L5012-L5046)).
Absolute positions and paint rectangles are computed in two later passes
([L4967-L4974](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L4967-L4974)).
Rows and columns are one `Flex` widget with an axis, padding, spacing, alignment, justification and a wrap mode
([`flex.rs` L18-L31](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/widgets/flex.rs#L18-L31)).
Its header states the rule: "All children measured unbounded; grow distributes free space after measurement"
([L3-L5](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/widgets/flex.rs#L3-L5)).
A child's `FlexParams` are grow, shrink and basis, and the tree stores them on the node
([`layout.rs` L212-L218](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/layout.rs#L212-L218),
[`widget_tree.rs` L368-L369](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L368-L369)).
`Justification` is "Flexbox-style justification (main axis distribution)"
([`layout.rs` L201-L210](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/layout.rs#L201-L210)).
`FlowGrid` is "A preset wrapper around Flex for responsive grid layouts"
([`flow_grid.rs` L1-L4](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/widgets/flow_grid.rs#L1-L4)),
and `src/core/layout.rs` has no grid code. The layout vocabulary is therefore grow, shrink, basis, spacing, padding
and alignment, with no CSS grid.

## Element tree

A `WidgetNode` holds an engine ID, an optional `WidgetKey` (a `u64` or a `String`), a `Box<dyn Widget>`, links to its
parent and siblings, a rectangle relative to its parent, a z-order, flex parameters, dirty flags and cached sizes
([`widget_tree.rs` L319-L322](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L319-L322),
[L350-L390](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L350-L390)).
The tree keeps its nodes in a `Vec<Option<WidgetNode>>` with a free list and a map from `TreeWidgetId` to a node index
([L632-L637](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L632-L637)).
`TreeWidgetId` is allocated only by the tree and `WidgetInternalId` only inside widgets. The two "are intentionally NOT
convertible to prevent accidental leakage"
([`utils/id.rs` L7-L15](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/utils/id.rs#L7-L15)).

`Widget` is one trait with 104 `fn` items
([`widget/mod.rs` L3479-L4454](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget/mod.rs#L3479-L4454)).
Three have no default: `layout`, `paint` and `id`
([L3573](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget/mod.rs#L3573),
[L3603](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget/mod.rs#L3603),
[L3666](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget/mod.rs#L3666)).
`paint` takes `&self`, a paint context, the final rectangle and the children, so a widget cannot change itself while it
paints. Widgets draw through the `PaintSink` trait, whose methods include `push_rect`, `push_rounded_rect`,
`push_border_rect`, `push_text_with_backgrounds`, `push_image`, `push_path`, `begin_clip` with `end_clip` and
`begin_scroll` with `end_scroll`
([`paint.rs` L2689-L3037](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/paint.rs#L2689-L3037)).
`paint_tree` returns a `SceneGraph` and a list of overlay hit regions
([`app.rs` L5180-L5195](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L5180-L5195)).

An application implements `Screen`
([`app/screen.rs` L32](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app/screen.rs#L32)).
In `mount` it builds widgets and hands them to the tree with `cx.mount(...)`. The counter example builds a
`Flex::column()` with padding and spacing and mounts a label, a button and a second label
([`examples/hello_world.rs` L26-L39](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/examples/hello_world.rs#L26-L39)).
The guide states the ownership rule: "`mount` installs one Flex root. `WidgetTree` owns the title and paragraph
after installation"
([`text-and-typography.md` L107-L109](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/text-and-typography.md#L107-L109)).

Painting is retained. `RetainedSceneCache` keeps one scene entry per `TreeWidgetId`
([`app.rs` L5590-L5599](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L5590-L5599)).
When a frame is built, a node whose composition is unchanged returns its cached scene. Otherwise it is repainted only
if its own paint is dirty or nothing is cached
([L6597-L6618](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L6597-L6618)).
Scenes are compared by key only: "This module is key-based only - no geometry or content comparison", and "Nodes with
`key == None` are ignored by diff (ephemeral)"
([`scene_diff/mod.rs` L5-L17](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/scene_diff/mod.rs#L5-L17)).

## Input

Raw platform events enter `InputFusion`, which "Converts raw platform input events into fused, high-level events" and
handles multi-click detection with a 200 ms window, drag recognition, scroll normalization and shortcut matching
([`input_fusion.rs` L1-L4](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/input_fusion.rs#L1-L4),
[L27-L28](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/input_fusion.rs#L27-L28)).
A fused event goes first to `Screen::handle_input`, "Called on modals (top-first) and base screen before global
shortcuts" ([`app/screen.rs` L176-L184](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app/screen.rs#L176-L184)).
The `EventRouter` then routes it. Its entry points are `route_pointer_event`, `route_key_event` and
`route_input_event`; dispatch runs a capture phase and then the target and bubble phases, and `update_hover` tracks the
pointer ([`event_router.rs` L802](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/event_router.rs#L802),
[L991](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/event_router.rs#L991),
[L1232-L1281](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/event_router.rs#L1232-L1281),
[L4790](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/event_router.rs#L4790),
[L5182](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/event_router.rs#L5182)).
A widget receives the event through `Widget::handle_event(cx, event, phase) -> bool`, and a true return stops
propagation ([`widget/mod.rs` L3656-L3662](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget/mod.rs#L3656-L3662)).
Hit testing belongs to the widget tree (`hit_test` and `hit_test_projected`)
([`widget_tree.rs` L4961](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L4961),
[L5039](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L5039)),
and the compositor is forbidden to hit-test
([`compositor/mod.rs` L25](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/compositor/mod.rs#L25)).
After routing, `Screen::flush_pending_actions` runs "after widget tree routing, before build_scene"
([`app/screen.rs` L185-L195](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app/screen.rs#L185-L195)),
and the "Deferred Mutation Phase" applies the intents "before layout runs"
([`run.rs` L2165-L2169](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app/run.rs#L2165-L2169)).

For tests, `interaction_fuzz.rs` is an "in-process interaction command driver". Its commands cover pointer moves,
presses, releases, wheel scrolling, keyboard navigation and text entry, and it can serialize a replay artifact
([`interaction_fuzz.rs` L1](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/interaction_fuzz.rs#L1),
[L126-L401](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/interaction_fuzz.rs#L126-L401),
[L1327-L1329](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/interaction_fuzz.rs#L1327-L1329)).
It drives the engine's input path. It does not render.

## Headless rendering

Halcyon can create a renderer without a window, but I found no way to draw a whole screen to an image.

- `WgpuRenderer::new_headless()` is documented as: "Create a headless WgpuRenderer without a window or surface. Returns `None` if no GPU adapter is available (e.g. headless CI). The renderer can compile draw plans but cannot present to a surface." It asks for an adapter with no compatible surface and returns `None` when that fails ([`wgpu_renderer.rs` L1716-L1735](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L1716-L1735)).
- `register_headless_render_target` "Provides compile-phase metadata only. Cannot be used for rendering." The registry refuses to present such a target: "Headless targets have no surface and cannot be acquired for presentation." ([`wgpu_renderer.rs` L2246-L2256](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L2246-L2256), [`render_target.rs` L60-L61](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/render_target.rs#L60-L61)).
- Pixel readback exists only behind the `test-harness` feature ([`Cargo.toml` L28](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L28)). `registered_image_pixel_for_test_harness` samples one registered image through the production image pipeline and returns a single `[u8; 4]` pixel ([`wgpu_renderer.rs` L5239-L5250](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L5239-L5250)).
- The 3D viewport has its own offscreen path. Its error type names "headless 3D readback" and limits readback to "four-byte RGBA/BGRA formats" ([`three_d/raster.rs` L49-L77](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/three_d/raster.rs#L49-L77)).
- The native proofs open real windows: "Each mode uses canonical App::run." The same file says: "The normal test suite builds it without opening OS windows." ([`tests/app_frame_realization_native.rs` L1-L10](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/tests/app_frame_realization_native.rs#L1-L10)).

I found no public call that renders a whole interface frame into pixels, no code that writes an image file and no command that prints the element tree. A search of `src/` for `.png`, `screenshot`, `write_png` and `encode_png` found one comment and one unrelated string. A search for `tree_dump`, `dump_tree` and `element tree` found nothing outside tests. Halcyon therefore has no counterpart to Rune's `--snap`, `--tree` and `--script` commands (`rune.md` in this folder, section "Headless"). Scripted input exists only as the in-process command driver described under Input.

## Phones, embedded devices and no_std

Nothing in Halcyon runs without an operating system, and nothing draws without a GPU or a software implementation of one.

- **No `no_std`.** The project's own source has no `no_std` attribute (measured). The tree module imports `HashMap`, `HashSet`, `Rc`, `Arc`, `OnceLock` and atomics ([`widget_tree.rs` L20-L28](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L20-L28)), nodes own `Box<dyn Widget>` ([L350-L353](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree.rs#L350-L353)), and the crate depends on `crossbeam-channel` and `web-time` ([`Cargo.toml` L47-L50](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L47-L50)).
- **Windowing is not optional.** `winit` is a plain dependency on every target that is not wasm32 ([`Cargo.toml` L53-L54](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L53-L54)). The three features are `test-harness`, `trace-listview` and `render-audit`; none of them switches off the GPU or the window ([L26-L30](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L26-L30)).
- **A GPU adapter is required.** The renderer requests one with `force_fallback_adapter: false` and has no other drawing path ([`wgpu_renderer.rs` L1660-L1688](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L1660-L1688)). The code knows the names SwiftShader and llvmpipe only to switch rounded clipping off for them ([L1533-L1541](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L1533-L1541)).
- **iOS.** An iOS build gets Objective-C dependencies ([`Cargo.toml` L59-L62](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L59-L62)), a native choice picker ([`platform/mod.rs` L7-L8](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/mod.rs#L7-L8)) and 108 `target_os = "ios"` lines in `src/` (measured). The authors call this experimental: "early experiments have also explored its use in mobile applications, including iOS" ([`design-rationale.md` L95-L97](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L95-L97)). The FAQ says "Physical iPhone host-picker and interactive UIKit acceptance remain open" ([`faq.md` L320-L321](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/faq.md#L320-L321)).
- **Android and embedded devices.** I found no mention of Android in `src/`, the manifest, the README, the roadmap or the guides (measured). The word "embedded" in the guides refers to embedded editors and example names, not to devices ([`runtime-and-frame-lifecycle.md` L192](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/runtime-and-frame-lifecycle.md#L192)).

## What Inuit should borrow

These are suggestions for Inuit's design, not decisions.

1. **A CPU-only draw plan as the renderer's only input.** Halcyon's build step is the sole reader of the scene, and its output has no GPU handles ([`draw_plan_builder.rs` L19-L26](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan_builder.rs#L19-L26), [`draw_plan.rs` L22-L26](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan.rs#L22-L26)). Inuit could put a plan of this kind between its scene and both of its painters, so that the Metal or Vulkan backend and the software rasterizer read the same data.
2. **Keys on scene nodes, a key-only diff and immutable fragments.** A widget hands its scene back as an `Arc<[SceneNode]>` until its own paint is dirty ([`scene/mod.rs` L1540-L1554](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/scene/mod.rs#L1540-L1554), [`app.rs` L6597-L6618](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L6597-L6618)). A `.crepus` list with a key on each item could keep the draw data of unchanged rows in the same way.
3. **Three kinds of invalidation.** An update reports paint, subtree paint and layout separately ([`typed_access.rs` L225-L237](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget_tree/typed_access.rs#L225-L237)). Inuit needs the same split, so that a text change inside a fixed box does not run layout.
4. **Deterministic batch keys.** Batches are decided by z layer, clip hash, pipeline and texture ([`batcher.rs` L26-L34](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/batcher.rs#L26-L34)). A software rasterizer that walks the same batches in the same order has a better chance of matching the GPU picture.
5. **One small rasterization trait with a plain bitmap result.** Shaping is pure Rust, and every rasterizer returns an R8 bitmap keyed by font, glyph, size and format ([`native_font_backend.rs` L17-L71](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend.rs#L17-L71), [`glyph_atlas.rs` L1-L7](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/glyph_atlas.rs#L1-L7)). Inuit could write a Rust rasterizer for that interface and share one atlas format between its painters.
6. **Refusals instead of approximations.** The build step returns typed errors for what it cannot draw, such as a clip shape it does not support ([`draw_plan_builder.rs` L40-L92](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/draw_plan_builder.rs#L40-L92)). Rune's CPU painter does the same (`rune.md`, section "Drawing").
7. **A stated cost for each choice.** Halcyon's rationale pairs every choice with a "Cost or obligation" ([`design-rationale.md` L493-L500](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L493-L500)) and keeps a register of known disagreements between documents and code ([L242-L249](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L242-L249)). Inuit's `docs/design/` could do the same.

## What Inuit should avoid

1. **A GPU-only renderer.** Halcyon's headless renderer returns `None` without an adapter ([`wgpu_renderer.rs` L1727-L1735](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L1727-L1735)), and its only "CPU fallback" changes clipping ([L2175](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/renderer/wgpu_renderer.rs#L2175)). Space has no GPU, so Inuit's software path cannot be an afterthought.
2. **Operating-system glyph rasterizers.** Three of Halcyon's four rasterizers call into the operating system ([`native_font_backend_coretext.rs` L14-L26](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend_coretext.rs#L14-L26), [`native_font_backend_directwrite.rs` L14-L16](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend_directwrite.rs#L14-L16), [`native_font_backend_freetype.rs` L20](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/platform/native_font_backend_freetype.rs#L20)). None of them exists in a freestanding guest. The Windows crate `dwrote` 0.11.5 is MPL-2.0 ([crates.io](https://crates.io/api/v1/crates/dwrote), read 2026-12-21), which is not on Inuit's list of licenses.
3. **Size.** `src/` holds 404,219 lines of Rust outside its tests, and the renderer alone is 40,186 lines plus shaders (measured).
4. **A widget trait that carries the whole framework.** `Widget` has 104 functions ([`widget/mod.rs` L3479-L4454](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/widget/mod.rs#L3479-L4454)), layout has to take each widget out of the tree before it can call it ([`app.rs` L5012-L5046](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/core/app.rs#L5012-L5046)), and the authors describe their placeholder-and-replace construction as "a historical solution to a real ordering problem" ([`design-rationale.md` L570-L573](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/design-rationale.md#L570-L573)). Inuit receives its tree as data, so it may not need per-node objects with behaviour.
5. **A layout vocabulary written against CSS.** Halcyon's oldest principle is "No HTML/CSS/DOM terminology" ([`SPEC-HAL-000` L223-L226](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/specs/SPEC-HAL-000-Glossary-Naming-Principles.md#L223-L226)), and its layout has grow, shrink and basis but no grid. A `.crepus` file names gap, inset and hstack (`rune.md`, section "How `.crepus` would target it"), so these words would need a translation layer.
6. **Windowing and GPU libraries in the core crate.** wgpu, winit, serde, chrono, pulldown-cmark and tracing are dependencies of the one crate ([`Cargo.toml` L32-L54](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/Cargo.toml#L32-L54)). Inuit's core must build with `alloc` only, so its scene and layout cannot sit in a crate that depends on them.
7. **Agent tooling inside the library.** Halcyon once shipped an agent WebSocket server in the crate and has removed it. A test now asserts that it stays out ([`agent-and-remote-control.md` L22-L25](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/docs/guide/agent-and-remote-control.md#L22-L25), [`src/tests/mod.rs` L54-L60](https://github.com/halcyon-framework/halcyon/blob/ce89aa19c56e7161278ffa96bf9804e26f010acf/src/tests/mod.rs#L54-L60)). Inuit's rule forbids network access at run time, so any tool that drives it for tests belongs outside the library.

## Not verified

- I did not build or run Halcyon, as the brief forbids. Every statement about behaviour comes from reading the source.
- I measured no frame time, memory use or picture. The README's "No high-end GPU is required for everyday UI" is untested here.
- I did not confirm at run time that the renderer never reads the widget tree while the GPU submits.
- I did not determine whether a software WebGPU or Vulkan implementation can run Halcyon on any platform. The code only names SwiftShader and llvmpipe.
- I did not build for iOS or a browser, and I found no Android target.
- I could read 644 commits, from 2026-10-25 to 2026-12-20. Earlier commits appear only as subjects in `HISTORY.md`, and I did not read their messages.
- The published crate 0.280.0-beta differs from the repository's 0.287.2-beta. I did not compare them.
- The guide pages are pinned to revisions older than the one I read. I used them only for quoted intent, not for facts about the code.
- I did not read every specification. I read the purpose and motivation sections of SPEC-HAL-000, 002, 047, 065 and 354, parts of SPEC-HAL-001, and the whole design rationale.
- Line counts come from `wc -l` and include comments and tests.
- I did not find when the vendored `wgpu-hal` stopped being used. The lock file takes wgpu-hal 31.0.1 from crates.io and the manifest has no `[patch]` table.

## Sources

All web sources were read on 2026-12-21.

- Repository: `https://github.com/halcyon-framework/halcyon` at `ce89aa19c56e7161278ffa96bf9804e26f010acf`. Cloned with `git clone --depth 1 --filter=blob:none --sparse` into `/tmp/inuit-research-halcyon`, then `git sparse-checkout set src docs vendor examples tests tools assets .github` and `git fetch --deepen=600`. The directory was deleted after the study.
- GitHub API: `https://api.github.com/repos/halcyon-framework/halcyon`, with `/branches`, `/tags`, `/releases` and `/git/trees/ce89aa19c56e7161278ffa96bf9804e26f010acf?recursive=1`.
- crates.io API: `https://crates.io/api/v1/crates/halcyon-rs`, and the same path for `wgpu`, `winit`, `rustybuzz`, `ttf-parser`, `cosmic-text`, `lyon_tessellation`, `core-text`, `dwrote` and `freetype-rs`.
- Root files at that revision: `README.md`, `PHILOSOPHY.md`, `LICENSE`, `Cargo.toml`, `Cargo.lock`, `PROJECT-ENTRY.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `HISTORY.md`, `HISTORY-MAP.tsv`.
- Guides: `docs/guide/design-rationale.md`, `overview.md`, `rendering-and-compositor.md`, `text-and-typography.md`, `layout-scrolling-and-geometry.md`, `runtime-and-frame-lifecycle.md`, `input-events-focus-and-actions.md`, `agent-and-remote-control.md`, `faq.md`, `getting-started.md`.
- Specifications and vendored notes: `docs/specs/SPEC-HAL-000`, `001`, `002`, `047`, `065`, `354`, `docs/THIRD-PARTY-NOTICES.md`, `vendor/winit-0.30.12/HALCYON-PATCH.md`, `vendor/wgpu-hal-30.0.2/HALCYON-BACKPORT.md`.
- Source: `src/lib.rs`; under `src/core`: `app.rs`, `app/run.rs`, `app/screen.rs`, `widget/mod.rs`, `widget_tree.rs`, `widget_tree/typed_access.rs`, `scene/mod.rs`, `scene_diff/mod.rs`, `paint.rs`, `layout.rs`, `paragraph.rs`, `text_shaper.rs`, `text_linebreaker.rs`, `input_fusion.rs`, `interaction_fuzz.rs`, `event_router.rs`; under `src/platform`: `mod.rs`, `native_font_backend.rs`, `backend_text_engine.rs` and the four font backends; under `src/renderer`: `mod.rs`, `draw_plan.rs`, `draw_plan_builder.rs`, `batcher.rs`, `wgpu_renderer.rs`, `render_target.rs`, `glyph_atlas.rs`, `text_realization.rs`, `custom_render_pass.rs`, `pixel_coverage.rs`, `path/fill.rs`, `shaders/rect.wgsl`, `shaders/text.wgsl`, `shaders/text_macos.wgsl`; also `src/compositor/mod.rs`, `src/three_d/raster.rs`, `src/widgets/flex.rs`, `src/widgets/flow_grid.rs`, `src/utils/id.rs`, `src/tests/mod.rs`, `tests/app_frame_realization_native.rs`, `examples/hello_world.rs`, `tools/application-tooling/rust-toolchain.toml`.
- In this repository: `docs/research/rune.md`, `docs/research/README.md`, `README.md`, `AGENTS.md`, `.amp/in/research/brief.md`.
