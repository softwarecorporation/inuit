# Supporting crates for drawing: wgpu, Vello, WebRender, tiny-skia and AccessKit

Five crates that a renderer can be built from were read at a fixed revision each: wgpu, the safe graphics abstraction; Vello, a 2D GPU vector renderer with a CPU sibling; WebRender, the renderer of Firefox; tiny-skia, a CPU rasterizer; and
AccessKit, the accessibility tree. Each section says what was read, how the crate draws, how it handles text, what builds without an operating system, and what it suggests for Inuit. Nothing was built or run. Every claim has a link with the
line numbers of the revision in the facts table; crates.io and the GitHub API were read on 2026-12-21.

## wgpu

### Facts

| Item | Value |
| --- | --- |
| Repository | <https://github.com/gfx-rs/wgpu> |
| Revision read | `cf742e1dc3c66830644fee5e7ce2b97712ecc64a`, committed 2026-12-18T23:14:20Z (`git log -1 --format=%cI`) |
| Version on crates.io | `wgpu` 31.0.1, published 2026-12-05 ([crates.io](https://crates.io/api/v1/crates/wgpu)); the changelog dates v31.0.1 to 2026-12-04 ([CHANGELOG.md L5](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/CHANGELOG.md#L5)); the workspace manifest at the revision still reads `31.0.0` ([Cargo.toml L80](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/Cargo.toml#L80)) |
| License | `license = "MIT OR Apache-2.0"` ([Cargo.toml L77](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/Cargo.toml#L77)); the repository holds `LICENSE.APACHE` and `LICENSE.MIT` |
| Rust version required | `wgpu`: `rust-version = "1.87.0"` ([wgpu/Cargo.toml L17](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/Cargo.toml#L17)). The README gives 1.87 for `wgpu-core`, `wgpu-hal`, `naga`, `naga-types` and `wgpu-types`, and 1.95 for the rest of the workspace ([README.md L109-L111](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/README.md#L109-L111)); the policy keeps `wgpu` at or below Servo's MSRV and the repository at `stable - 3` ([README.md L98-L123](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/README.md#L98-L123)) |
| Size, measured with `wc -l` on `src/` | `wgpu` 43,290 lines; `wgpu-core` 54,700; `wgpu-hal` 60,427; `wgpu-types` 17,724; `naga` 127,181 |

### Drawing

Backends. `Backend` has six values: `Noop`, `Vulkan`, `Metal`, `Dx12`, `Gl` and `BrowserWebGpu` ([wgpu-types/src/backend.rs
L25-L72](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/backend.rs#L25-L72)). The default features are `std`, `dx12`, `metal`, `gles`, `vulkan`, `wgsl` and `webgpu`; `angle`, `vulkan-portability`
(MoltenVK), `webgl` and `noop` are optional ([wgpu/Cargo.toml L36-L98](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/Cargo.toml#L36-L98)). Vulkan is first class on Windows and Linux/Android, Metal on
macOS/iOS, DX12 on Windows; OpenGL is "Downlevel/Best Effort"; WebGPU runs on wasm ([README.md L68-L79](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/README.md#L68-L79)). Shaders are written in WGSL, or
SPIR-V, GLSL or naga IR, and `naga` translates them to the native language: the `metal` feature turns on `naga/msl-out` and the `vulkan` feature `naga/spv-out` ([wgpu-hal/Cargo.toml
L72-L92](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-hal/Cargo.toml#L72-L92)).

Layers. Three crates sit on top of each other. `wgpu` is the safe, idiomatic API. `wgpu-core` adds validation and resource tracking. `wgpu-hal` is "a cross-platform unsafe graphics abstraction" with traits that are "not generally
object-safe": one selects `vulkan::Api` or `metal::Api` and calls it with static dispatch ([wgpu-hal/src/lib.rs L1-L41](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-hal/src/lib.rs#L1-L41)). `wgpu-hal`
has four real backends, `dx12`, `gles`, `metal` and `vulkan`, and a `noop` backend that "performs no rendering or computation" ([wgpu-hal/src/lib.rs
L250-L277](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-hal/src/lib.rs#L250-L277), [backend.rs
L26-L41](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/backend.rs#L26-L41)). The browser WebGPU backend is not in `wgpu-hal`; it lives in `wgpu` itself ([wgpu/src/backend/webgpu.rs
L1-L12](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/backend/webgpu.rs#L1-L12)). On native targets `wgpu` depends on `wgpu-core` and `wgpu-hal` without an option ([wgpu/Cargo.toml
L225-L232](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/Cargo.toml#L225-L232)). Many wgpu handles have an unsafe `as_hal` method that returns the backend object, for example `Adapter::as_hal`
([wgpu/src/api/adapter.rs L137-L143](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/adapter.rs#L137-L143)).

Recording a frame. A `CommandEncoder` "can record `RenderPass`es, `ComputePass`es, and transfer operations"; `finish` turns it into a `CommandBuffer` that is submitted to a queue ([command_encoder.rs
L14-L25](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/command_encoder.rs#L14-L25),
[L59-L75](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/command_encoder.rs#L59-L75)). A `RenderPass` is "a list of render commands in a `CommandEncoder`": the `set_*` methods set render state and
the `draw_*` methods record draws ([render_pass.rs L9-L26](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/render_pass.rs#L9-L26)). A `BindGroup` is "the set of resources bound to the bindings
described by a `BindGroupLayout`" and is bound with `set_bind_group` ([bind_group.rs L3-L10](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/bind_group.rs#L3-L10)). A `RenderPipeline` "represents a
graphics pipeline and its stages, bindings, vertex buffers and targets" ([render_pipeline.rs L5-L8](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/render_pipeline.rs#L5-L8)). The triangle example
shows the whole frame: surface texture, view, encoder, render pass with a clear, `set_pipeline`, `draw(0..3, 0..1)`, `queue.submit`, `queue.present` ([hello_triangle/mod.rs
L286-L317](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/examples/features/src/hello_triangle/mod.rs#L286-L317)).

Learning the backend and adapter. `Instance::enumerate_adapters(backends)` lists adapters and `Instance::request_adapter(options)` picks one ([instance.rs
L146-L176](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/instance.rs#L146-L176)). `Adapter::get_info()` returns `AdapterInfo` with `name`, `vendor`, `device`, `device_type`, `driver`,
`driver_info`, `backend` and queue families ([adapter.rs L174-L182](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/adapter.rs#L174-L182), [wgpu-types/src/adapter.rs
L176-L256](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/adapter.rs#L176-L256)). `DeviceType::Cpu` marks "Cpu / Software Rendering" ([adapter.rs
L135-L150](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/adapter.rs#L135-L150)). The adapter also reports `features()`, `limits()` and `get_downlevel_capabilities()` ([wgpu/src/api/adapter.rs
L164-L182](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/api/adapter.rs#L164-L182)). The environment variables `WGPU_BACKEND`, `WGPU_ADAPTER_NAME` and `WGPU_POWER_PREF` restrict the choice
([backend.rs L180-L184](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/backend.rs#L180-L184), [adapter.rs
L122-L125](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/adapter.rs#L122-L125)).

What backends lack. `DownlevelFlags` names 28 features that an adapter may lack ([wgpu-types/src/limits.rs L1137-L1319](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/limits.rs#L1137-L1319)).
WebGL2 and GLES 3.0 have no compute shaders (L1152-L1155). WebGL2, GLES 3.0 and Metal on Apple1 and Apple2 GPUs have no indirect dispatch (L1158-L1163). WebGL2 and GLES cannot read a depth/stencil texture while it is attached (L1175-L1179)
and cannot copy between depth textures and buffers (L1204-L1207). WebGL buffer bindings must be 16 bytes long (L1213-L1216). Vulkan lacks unrestricted pointer parameters (L1303-L1317). The GLES module documents more differences, such as
combined texture-sampler bindings ([gles/mod.rs L8-L26](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-hal/src/gles/mod.rs#L8-L26)).

### Text

None. `wgpu/src/api/` holds 31 files and none mentions a glyph: `rg -il glyph wgpu/src` finds no file. Layers above wgpu handle text: Vello encodes glyph outlines as paths, and WebRender rasterizes glyphs into a texture cache.

### Without an operating system

All four crates declare `#![no_std]`: [wgpu/src/lib.rs L41](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu/src/lib.rs#L41), [wgpu-core/src/lib.rs
L9](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-core/src/lib.rs#L9), [wgpu-hal/src/lib.rs L205](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-hal/src/lib.rs#L205) and
[wgpu-types/src/lib.rs L15](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/lib.rs#L15). That does not make them work without an operating system. `wgpu-hal` says: "Each of these backends needs
`std` in some fashion; usually `std::thread` functions", and links `std` whenever `dx12`, `gles` with std, `metal` or `vulkan` is enabled ([wgpu-hal/src/lib.rs
L245-L248](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-hal/src/lib.rs#L245-L248)). The `metal` and `vulkan` features force `wgpu-sync/std` ([wgpu-hal/Cargo.toml
L76](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-hal/Cargo.toml#L76), [L93](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-hal/Cargo.toml#L93)). `wgpu-core` links
`std` with its `std` feature, and that feature only adds `wgpu-sync/std` ([wgpu-core/src/lib.rs L65-L66](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-core/src/lib.rs#L65-L66), [wgpu-core/Cargo.toml
L117](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-core/Cargo.toml#L117)). The backends load drivers with `libloading`, `ash`, `objc2` and the `windows` crate. Only `wgpu-types` is written for `alloc`
alone: it declares `#![no_std]`, `extern crate alloc` and `extern crate std` only with the `std` feature ([wgpu-types/src/lib.rs
L15-L20](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/lib.rs#L15-L20)). This was not compiled.

### What Inuit should take

- The vocabulary of `wgpu-types`: `Backend`, `DeviceType`, `AdapterInfo`, `Limits` and the flags for what an adapter lacks. Inuit's GPU layer needs the same questions answered: which backend, which device, what is missing.
- The three-layer split. Inuit's scene could stay free of any GPU API, a core could validate and track resources, and a small unsafe layer could speak Metal and Vulkan with static dispatch.
- The escape hatch. A renderer can use wgpu for most targets and reach the native API through `as_hal` where wgpu falls short.
- The recording model, encoder then pass then submit, is close to Metal's, and Vello's `Recording` shows that a flat list of commands can be executed on wgpu by an engine.

### What Inuit should keep at a distance

- wgpu cannot run in Space. Inuit's core, scene and software path must build without it, and wgpu belongs behind an optional feature.
- Its size: about 300,000 lines with `naga`. For Rover on macOS, Metal alone may be enough; wgpu adds Vulkan, DX12, GL and WebGPU. That is a choice for the design document.
- The `noop` backend is not a software renderer: "Render passes and compute passes are not executed" ([backend.rs L26-L41](https://github.com/gfx-rs/wgpu/blob/cf742e1dc3c66830644fee5e7ce2b97712ecc64a/wgpu-types/src/backend.rs#L26-L41)).
  Inuit still needs its own CPU painter.

## Vello

### Facts

| Item | Value |
| --- | --- |
| Repository | <https://github.com/linebender/vello> |
| Revision read | `b14c41d4efb5aa1127c8509366185559cbd08720`, committed 2026-12-21T08:45:25Z |
| Version on crates.io | `vello` 0.12.1, published 2026-12-07 ([crates.io](https://crates.io/api/v1/crates/vello)); `vello_cpu` 0.5.0, `vello_common` 0.5.0, `vello_gpu` 0.5.0, `glifo` 0.6.0 and `vello_encoding` 0.12.1, all published 2026-12-07 ([vello_cpu](https://crates.io/api/v1/crates/vello_cpu), [vello_common](https://crates.io/api/v1/crates/vello_common), [vello_gpu](https://crates.io/api/v1/crates/vello_gpu), [glifo](https://crates.io/api/v1/crates/glifo), [vello_encoding](https://crates.io/api/v1/crates/vello_encoding)) |
| License | `license = "Apache-2.0 OR MIT"` ([Cargo.toml L54](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/Cargo.toml#L54)) |
| Rust version required | `rust-version = "1.89"` ([Cargo.toml L53](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/Cargo.toml#L53)) |
| Size, measured with `wc -l` on `src/` | `vello_cpu` 15,319 lines; `vello_common` 17,248; `vello_gpu` 26,600; `glifo` 7,505; `vello` (in `research/vello_research`) 5,466; `vello_encoding` 4,995; `vello_shaders` 4,388 |

### Drawing

Vello holds three renderers ([README.md L14-L44](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/README.md#L14-L44)). The crate published as `vello` is the compute renderer: "a compute-centric 2D graphics
rendering engine written in Rust, using `wgpu`", and "it needs a GPU with support for compute shaders" ([research/vello_research/src/lib.rs
L4-L21](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/lib.rs#L4-L21)). `vello_cpu` is a CPU renderer built for SIMD and several threads. `vello_gpu` prepares paths on the CPU
and rasterizes on the GPU "using vertex and fragment rendering rather than requiring compute shaders" ([ARCHITECTURE.md L21-L48](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/ARCHITECTURE.md#L21-L48)).

Encoding a scene in the compute renderer. A `Scene` becomes an `Encoding` with seven streams: `path_tags`, `path_data` (coordinates as `u32`), `draw_tags`, `draw_data`, `transforms`, `styles` and late-bound `resources`. At least one
transform and one style must be encoded before any path or draw ([research/vello_encoding/src/encoding.rs
L19-L53](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/encoding.rs#L19-L53)). A draw tag is a colour, a linear, radial or sweep gradient, an image, a blurred rounded rectangle
or the start of a clip ([research/vello_encoding/src/lib.rs L55-L58](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/lib.rs#L55-L58)). Tiles are 16 by 16 pixels ([config.rs
L12-L13](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/config.rs#L12-L13)) and a `BinHeader` holds an element count and a chunk offset ([binning.rs
L6-L12](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/binning.rs#L6-L12)). The word "strip" does not occur in `vello_encoding` at this revision (`rg -i strip
research/vello_encoding/src` finds nothing); strips belong to the other two renderers, below.

Bump allocation. The GPU allocates its own intermediate buffers. `BumpAllocators` are "counters for tracking dynamic allocation on the GPU" for binning, the tile command list, tiles, segment counts, segments, blend and lines, kept in sync
with `shader/shared/bump.wgsl` ([config.rs L21-L37](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/config.rs#L21-L37)). The render clears the bump buffer at the start of a frame
([render.rs L134](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/render.rs#L134),
[L309-L314](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/render.rs#L309-L314)), and a separate indirect count buffer feeds the dispatch sizes because WebGPU forbids reading
the bump buffer as an indirect count while it is writable ([config.rs L106-L110](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/config.rs#L106-L110)). The phrase "bump hardware
instancing" was not found in the repository; the vision document speaks of encoding a path once and instancing it with different transforms ([research/doc/vision.md
L38](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/doc/vision.md#L38)).

GPU commands. The scene resolves into a `Recording`, "a list of `Command`s for an engine to execute in order": uploads, downloads, clears, frees, `Dispatch` and `DispatchIndirect` ([recording.rs
L23-L87](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/recording.rs#L23-L87)). The compute shaders run in this order: pathtag reduce and scans, bounding boxes, flatten, draw
reduce and leaf, clip reduce and leaf, binning, tile allocation, backdrop, path counting, coarse rasterization and path tiling ([shaders.rs
L20-L38](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/shaders.rs#L20-L38)). Anti-aliasing is area, 8-sample or 16-sample multisampling ([lib.rs
L236-L252](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/lib.rs#L236-L252)). `WgpuEngine` executes the recording with wgpu compute pipelines ([wgpu_engine.rs
L1-L44](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/wgpu_engine.rs#L1-L44)). The renderer asks only for the features `CLEAR_TEXTURE` and `PIPELINE_CACHE` when the adapter has
them, and for the default limits ([util.rs L162-L181](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/util.rs#L162-L181)).

CPU fallback. `RendererOptions::use_cpu` "run[s] all stages up to fine rasterization on the CPU"; it is "not a recommended configuration as it is expected to have poor performance, but it can be useful for debugging" ([lib.rs
L373-L382](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/lib.rs#L373-L382)). It still takes a wgpu `Device`, and the engine then runs the CPU kernel in place of a shader when
one exists ([lib.rs L434-L435](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/lib.rs#L434-L435), [wgpu_engine.rs
L262-L266](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/wgpu_engine.rs#L262-L266)). The CPU kernels in `vello_shaders::cpu` "are used for testing and debugging; they do not
provide a complete standalone CPU renderer" ([ARCHITECTURE.md L63-L65](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/ARCHITECTURE.md#L63-L65)). The standalone CPU renderer is `vello_cpu`.

Sparse strips. `vello_cpu` and `vello_gpu` share a pipeline in `vello_common`: paths are flattened, binned into tiles and represented as "sparse horizontal strips"; coverage is kept where a path has an edge and compactly where a region is
fully covered ([ARCHITECTURE.md L21-L37](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/ARCHITECTURE.md#L21-L37)). A `Strip` is an x, a y and a packed alpha index with one flag ([vello_common/src/strip.rs
L15-L28](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_common/src/strip.rs#L15-L28)). `vello_cpu` has two pipelines, `u8` for speed and `f32` for quality, and a `RenderMode` that selects one
([vello_cpu/src/lib.rs L81-L90](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_cpu/src/lib.rs#L81-L90)).

### Text

- The compute renderer draws glyphs as paths. `Scene::draw_glyphs(font)` returns a `DrawGlyphs` builder ([scene.rs
  L458-L502](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/scene.rs#L458-L502)). Glyph outlines are read with `skrifa` and fed to a `PathEncoder` that implements `OutlinePen`
  ([path.rs L818](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/path.rs#L818)). Each glyph is cached as a small `Encoding`, with an optional hinting instance ([glyph_cache.rs
  L17-L68](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/glyph_cache.rs#L17-L68)), and appended to the scene's streams ([encoding.rs
  L94](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_encoding/src/encoding.rs#L94)).
- `vello_cpu` rasterizes glyphs into atlas pages that are CPU pixmaps, so no GPU upload is needed ([vello_cpu/src/text.rs
  L4-L12](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_cpu/src/text.rs#L4-L12)).
- Both strip renderers share `glifo`, which "provides APIs for efficiently rendering text" ([glifo/Cargo.toml L4](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/glifo/Cargo.toml#L4)).
- None of the three shapes text. Vello receives positioned glyphs.

### Without an operating system

`vello_cpu`, `vello_common` and `glifo` declare `#![no_std]` and `extern crate alloc`: [vello_cpu/src/lib.rs L154-L163](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_cpu/src/lib.rs#L154-L163),
[vello_common/src/lib.rs L53-L61](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_common/src/lib.rs#L53-L61) and [glifo/src/lib.rs
L35-L46](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/glifo/src/lib.rs#L35-L46). Without the `std` feature they need `libm` for floating-point functions: "vello_common requires either the `std` or the
`libm` feature" ([vello_common/src/encode.rs L44-L55](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_common/src/encode.rs#L44-L55)). In `vello_cpu` the `png` and `multithreading` features imply
`std`, and the `text` feature does not ([vello_cpu/Cargo.toml L35-L59](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_cpu/Cargo.toml#L35-L59)). The dependencies of `vello_common` are `bytemuck`,
`peniko`, `fearless_simd`, `smallvec`, `thiserror`, `etagere`, `guillotiere`, `hashbrown` and the optional `libm` ([vello_common/Cargo.toml
L19-L45](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_common/Cargo.toml#L19-L45)). The compute renderer uses `std` throughout, for example `HashMap` and threads ([wgpu_engine.rs
L4-L7](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_research/src/wgpu_engine.rs#L4-L7)). `vello_gpu` declares `#![no_std]` but its default `wgpu` feature brings wgpu, and its `text`
feature forces `glifo/std` ([vello_gpu/src/lib.rs L99-L109](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_gpu/src/lib.rs#L99-L109), [vello_gpu/Cargo.toml
L52-L75](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_gpu/Cargo.toml#L52-L75)). Nothing was compiled for a target without an operating system.

### What Inuit should take

- The coarse and fine split of `vello_cpu`: work in tiles, keep coverage only around edges, and fill the interior in one go. This is the same shape as a CPU painter that mirrors a GPU quad shader.
- The `Encoding` with tag and data streams: a scene as flat arrays of plain numbers that a GPU can read without pointers.
- Two CPU pipelines, one for speed and one for quality, chosen by a mode.
- A CPU kernel for every GPU stage, so that tests can compare the two outputs.
- `glifo` as a glyph layer that builds without `std`.

### What Inuit should keep at a distance

- The compute renderer needs compute shaders, which GLES and WebGL2 lack, and it cannot run in Space.
- `vello_cpu` says of itself that it is "still under active development": complex filter graphs are not supported and will panic, and filters are not supported in multithreaded mode ([vello_cpu/src/lib.rs
  L97-L115](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_cpu/src/lib.rs#L97-L115)).
- Inuit's rules say it "does not wrap a platform UI toolkit or another framework's renderer" (`AGENTS.md`). Whether `vello_cpu` as a software path would break that rule is a decision for the owner.

## WebRender

### Facts

| Item | Value |
| --- | --- |
| Repository | `gfx/wr` in <https://github.com/mozilla-firefox/firefox>. The crate's manifest names `https://github.com/servo/webrender` ([webrender/Cargo.toml L6](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/Cargo.toml#L6)), and the tree's README says the GitHub repository "should be considered a downstream mirror" ([gfx/wr/README.md L7-L16](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/README.md#L7-L16)) |
| Revision read | `9916acd6c27344b937bb7311902f6718f640a97d`, committed 2026-12-20T18:46:26Z, the head of `main` when read ([GitHub API](https://api.github.com/repos/mozilla-firefox/firefox/commits/HEAD)). The last commit that touched `gfx/wr` was `760279518b57c3b4e14ec45b15690e5dc9ec6da0`, on 2026-12-18 |
| Version on crates.io | `webrender` 0.70.1, published 2026-10-29 ([crates.io](https://crates.io/api/v1/crates/webrender)); `webrender_api` 0.70.0 and `wr_glyph_rasterizer` 0.70.1. The manifest in the tree reads `version = "0.62.0"` ([webrender/Cargo.toml L3](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/Cargo.toml#L3)) |
| License | `license = "MPL-2.0"` ([webrender/Cargo.toml L5](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/Cargo.toml#L5)). MPL-2.0 is a weak copyleft licence. It is not among the four that `AGENTS.md` allows |
| Rust version required | None declared: there is no `rust-version` in the manifest and crates.io reports none. The edition is 2018 ([webrender/Cargo.toml L9](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/Cargo.toml#L9)) |
| Size | The 43 files of `webrender/src` that were read hold 58,065 lines; `webrender_api/src` 10,012 lines in 7 files. The packed crate on crates.io is 875,076 bytes ([crates.io](https://crates.io/api/v1/crates/webrender/0.70.1)) |

### Drawing

Threads. Work is split over three threads. The scene builder thread turns display lists into a `BuiltScene` and runs when the display list changes. The render backend thread turns a scene plus the current scroll and animation state into a
`Frame` on every frame. The render thread is "the only thread that touches the GPU" ([webrender/src/lib.rs
L28-L44](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/lib.rs#L28-L44)).

The display list. A `DisplayListBuilder` ([display_list.rs L1111](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender_api/src/display_list.rs#L1111)) is finalized into a
`BuiltDisplayList` whose payload is serialized bytes: `items_data` and a `spatial_tree`, plus a descriptor and an interning delta ([display_list.rs
L157-L165](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender_api/src/display_list.rs#L157-L165),
[L227-L234](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender_api/src/display_list.rs#L227-L234)). A `DisplayItem` is a rectangle, text, a line, a border, a box shadow, a linear,
radial or conic gradient, an image, a YUV image or a backdrop filter; a clip (rectangle, rounded rectangle, border, image mask, path or a clip chain); an iframe; a pushed or popped stacking context ([display_item.rs
L145-L182](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender_api/src/display_item.rs#L145-L182)). A stacking context carries a spatial id, a clip chain id, a transform style, a blend
mode, filters and a raster space ([display_list.rs L2760-L2772](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender_api/src/display_list.rs#L2760-L2772)).

The scene and the clip tree. A `SceneBuilder` "converts a serialized display list into a form that WebRender can use to later build a frame" and keeps a stack of flattened stacking contexts ([scene_building.rs
L384-L411](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/scene_building.rs#L384-L411)). A `BuiltScene` holds the primitive store, the clip store, the clip tree, the picture
graph, the tile cache configuration, surfaces and primitive instances ([scene.rs L338-L367](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/scene.rs#L338-L367)). A `ClipTree` is
"built during scene building and used during frame-building to apply clips to primitives"; a `ClipTreeBuilder` makes it ([clip.rs
L224-L229](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/clip.rs#L224-L229),
[L462-L465](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/clip.rs#L462-L465)). A clip item is a border, a rectangle, a rounded rectangle, an image, a path or a stroke ([clip.rs
L2100-L2129](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/clip.rs#L2100-L2129)). The clip tree is separate from the `SpatialTree`, which holds the transforms and scroll
offsets ([CLIPPING_AND_POSITIONING.md L21-L37](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/doc/CLIPPING_AND_POSITIONING.md#L21-L37)).

The frame. `FrameBuilder::build` updates the spatial tree, builds a transform palette, culls layers, finishes the render task graph and batches the draws ([frame_builder.rs
L757-L870](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/frame_builder.rs#L757-L870)). The crate's overview lists the stages: picture graph passes, visibility (cull, resolve
clip chains, snap rects, update picture-cache tile dependencies), prepare (build each primitive's pattern, request render tasks, emit draw commands into command buffers; most primitives go through the quad path), the render task graph
(tasks assigned to passes and render targets), batching, and compositing ([lib.rs L46-L70](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/lib.rs#L46-L70)).

The render task graph. A `RenderTaskGraph` is "the immutable representation of the render task graph", built once per frame by a `RenderTaskGraphBuilder` ([render_task_graph.rs
L243-L276](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/render_task_graph.rs#L243-L276)). A `RenderPass` "can have several render targets if there wasn't enough space in one
target" ([L1013-L1019](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/render_task_graph.rs#L1013-L1019)). A `RenderTarget` is built on the render backend thread and shipped to
the `Renderer`, which turns its tasks into draw commands ([render_target.rs L146-L152](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/render_target.rs#L146-L152)).

Picture caching and the tile cache. With picture caching the scene is cut into slices, typically content, UI and a background UI slice, each made of fixed-size tiles. A tile can hold rasterized content or be a clear tile with a solid colour
drawn during the composite. Each tile tracks the primitives, clips, image keys, opacity bindings and transforms that affect it in a quadtree, and the invalidated leaves give a dirty rectangle. More than eight slices are merged into one
([picture.rs L22-L70](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/picture.rs#L22-L70)). That document names tiles of 2048 by 512 pixels, while the constant
`TILE_SIZE_DEFAULT` in the code is 1024 by 512 ([tile_cache/mod.rs L78-L83](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/tile_cache/mod.rs#L78-L83)). A `TileCacheInstance`
"represents a cache of tiles that make up a picture primitive" ([tile_cache/mod.rs L806-L807](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/tile_cache/mod.rs#L806-L807)), built
from a `TileCacheSliceBuilder` into a `TileCacheConfig` ([tile_cache/slice_builder.rs
L124-L132](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/tile_cache/slice_builder.rs#L124-L132),
[L399-L407](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/tile_cache/slice_builder.rs#L399-L407)).

The GPU abstraction. A `Device` owns a `Box<dyn GpuBackend>` ([device/mod.rs L496-L497](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/device/mod.rs#L496-L497)).
`GpuBackendConfig` has one variant, `Gl`, with a `gleam` GL context ([device/mod.rs L39-L57](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/device/mod.rs#L39-L57)), and its only
implementation is `GlDevice` ([device/gl.rs L2334](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/device/gl.rs#L2334)). The README says: "It currently uses the OpenGL API
internally" ([gfx/wr/README.md L5](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/README.md#L5)). Shaders are GLSL, optimized at build time with `glslopt` ([webrender/Cargo.toml
L26-L29](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/Cargo.toml#L26-L29)).

Software fallback. "Software WebRender" is WebRender on SWGL, "a relatively simple single threaded software rasterizer" ([swgl/README.md
L3-L9](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/swgl/README.md#L3-L9)). SWGL is written in C++: it is built with the `cc` crate and `clang-cl`, and its shaders are GLSL transpiled to
C++ at build time by `glsl-to-cxx` ([swgl/Cargo.toml L7-L15](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/swgl/Cargo.toml#L7-L15), [device/gl.rs
L3151-L3159](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/device/gl.rs#L3151-L3159)). It is enabled by the feature `sw_compositor = ["swgl"]` ([webrender/Cargo.toml
L22](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/Cargo.toml#L22)). The renderer detects it when the GL renderer name starts with "Software" and then uses unoptimized shaders and
immediate uploads ([renderer/init.rs L559](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/renderer/init.rs#L559), [device/gl.rs
L1037-L1043](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/device/gl.rs#L1037-L1043),
[L1090-L1091](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/device/gl.rs#L1090-L1091)). A `reject_software_rasterizer` option refuses llvmpipe and softpipe ([renderer/init.rs
L221-L223](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/renderer/init.rs#L221-L223),
[L419-L422](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/renderer/init.rs#L419-L422)).

### Text

- The client shapes text. `push_text` takes an array of `GlyphInstance`, each an index and a point, with a font instance key and a colour ([display_list.rs
  L1852-L1860](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender_api/src/display_list.rs#L1852-L1860), [font.rs
  L426-L429](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender_api/src/font.rs#L426-L429)). A font instance has a render mode: mono, alpha or subpixel ([font.rs
  L116-L119](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender_api/src/font.rs#L116-L119)).
- Glyphs are rasterized in `wr_glyph_rasterizer` with the platform font library: FreeType on Linux and Android ([unix/font.rs
  L10-L14](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/wr_glyph_rasterizer/src/platform/unix/font.rs#L10-L14)), Core Text and Core Graphics on macOS and iOS ([macos/font.rs
  L18-L21](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/wr_glyph_rasterizer/src/platform/macos/font.rs#L18-L21)) and DirectWrite on Windows ([windows/font.rs
  L80-L84](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/wr_glyph_rasterizer/src/platform/windows/font.rs#L80-L84)). The work goes to a rayon pool or to a dedicated thread ([rasterizer.rs
  L130-L141](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/wr_glyph_rasterizer/src/rasterizer.rs#L130-L141)).
- The glyph cache maps each font instance to a key cache whose entries are `Cached`, `Blank` or `Pending`; a glyph evicted from the texture cache is dropped from the key cache ([glyph_cache.rs
  L23-L80](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/glyph_cache.rs#L23-L80)).
- The texture cache is "a general-purpose manager for images in GPU memory", which includes rasterized glyphs. Each budget type has its own memory budget, among them `SharedAlpha8Glyphs` and `SharedColor8Glyphs`, and entries are evicted
  when a budget is exceeded ([texture_cache.rs L255-L273](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/texture_cache.rs#L255-L273),
  [L544-L561](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/texture_cache.rs#L544-L561)). Shared textures are fixed-size texture arrays packed with a shelf allocator
  ([texture_cache.rs L303-L310](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/texture_cache.rs#L303-L310)).
- A document in the tree explains the blend: a text colour is masked by a single-channel alpha texture and composited over the destination ([text-rendering.md
  L16-L26](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/doc/text-rendering.md#L16-L26)).

### Without an operating system

Nothing in WebRender builds without an operating system. A search for `no_std` in the 61 Rust files that were read finds nothing, and 46 of them use `std::` directly. Threads are created with `std::thread` ([rasterizer.rs
L1926-L1929](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/wr_glyph_rasterizer/src/rasterizer.rs#L1926-L1929)), the scene builder imports `std::time::Duration` ([scene_builder_thread.rs
L34](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/scene_builder_thread.rs#L34)), and frame capture writes files ([renderer/mod.rs
L4444-L4500](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/renderer/mod.rs#L4444-L4500)). The glyph rasterizer binds FreeType, Core Text and DirectWrite, which are
operating-system libraries. The profile in the workspace manifest sets `panic = "abort"` ([gfx/wr/Cargo.toml L15-L20](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/Cargo.toml#L15-L20)).

### What Inuit should take

- The split between a scene and a frame: the scene is what the display list says, the frame is the scene at one scroll offset and one moment. Inuit's layout output could play the scene's part.
- Picture caching: tiles with dependency lists for primitives, clips and transforms, and a dirty rectangle per tile, so that only what changed is drawn again.
- A texture cache with a budget per kind of content, and a glyph cache whose entries are cached, blank or pending.
- A clip tree kept apart from the transform tree, with a short list of clip kinds.
- A display list as serialized bytes, so that the tree can cross a process boundary unchanged.

### What Inuit should keep at a distance

- The licence. MPL-2.0 is not on Inuit's list. Inuit could take ideas but not code, unless the owner changes the rule in `AGENTS.md`.
- It needs `std`, threads and OpenGL, and its software path is C++. It cannot serve Space.
- Its size: picture caching, filters and blend modes exist for web pages. A screen written in `.crepus` needs a small part of it.
- It does not shape text; a client must hand it shaped glyph runs.

## tiny-skia

### Facts

| Item | Value |
| --- | --- |
| Repository | <https://github.com/linebender/tiny-skia>, as the manifest says ([Cargo.toml L10](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/Cargo.toml#L10)). `https://github.com/RazrFalcon/tiny-skia` redirects to it with HTTP 301 |
| Revision read | `3f723f61b2553fef01a515086a013369c5e2661b`, committed 2026-12-13T09:22:23-08:00 |
| Version on crates.io | `tiny-skia` 0.12.0, published 2026-02-02 ([crates.io](https://crates.io/api/v1/crates/tiny-skia)) |
| License | `license = "BSD-3-Clause"` ([Cargo.toml L12](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/Cargo.toml#L12)). The `LICENSE` file is a three-clause BSD licence with "Copyright (c) 2011 Google Inc." and "Copyright (c) 2020 Yevhenii Reizner" ([LICENSE L1-L2](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/LICENSE#L1-L2)) |
| Rust version required | None declared. The manifest has no `rust-version` and the README says "MSRV: stable" ([README.md L19](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/README.md#L19)) |
| Size | 22,613 lines of Rust in `src/` and `path/src/`, measured with `wc -l`. The README claims "around 14 KLOC" and "around 200KiB added to your binary" ([README.md L41-L42](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/README.md#L41-L42)) |

### Drawing

The API. tiny-skia is "a tiny Skia subset ported to Rust" with "a set of low-level drawing APIs"; the user manages the transform, the clipping mask and the style ([src/lib.rs
L5-L12](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/lib.rs#L5-L12)). A `Pixmap` owns premultiplied RGBA pixels, four bytes each ([src/pixmap.rs
L24-L30](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/pixmap.rs#L24-L30)). It fills rectangles and paths, strokes paths, draws pixmaps and applies masks ([src/painter.rs
L185-L518](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/painter.rs#L185-L518)). Paths are quadratic and cubic Bézier curves built with a `PathBuilder`, stroked and dashed by the `tiny-skia-path`
crate ([path/src/lib.rs L7-L13](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/path/src/lib.rs#L7-L13)). Conic segments are not part of the path type; the builder converts a conic to quads only for its
own use ([path/src/path_builder.rs L180-L182](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/path/src/path_builder.rs#L180-L182)).

Anti-aliasing. A `Paint` is anti-aliased by default ([src/painter.rs L44-L47](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/painter.rs#L44-L47)). A filled path is anti-aliased by supersampling:
the scan converter samples 4 by 4 per pixel (`SUPERSAMPLE_SHIFT = 2`) and sums the coverage of each run into `AlphaRuns` ([src/scan/path_aa.rs
L20-L25](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/scan/path_aa.rs#L20-L25), [src/alpha_runs.rs
L17-L24](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/alpha_runs.rs#L17-L24)). Analytic anti-aliasing of Skia is not ported; a comment marks it as a TODO, and a path too large for the
supersampled fixed-point coordinates falls back to a non-anti-aliased fill ([src/scan/path_aa.rs L47-L73](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/scan/path_aa.rs#L47-L73)). A stroke of
sub-pixel width takes a separate hairline path that computes coverage in fixed point ([src/painter.rs L449-L465](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/painter.rs#L449-L465),
[src/scan/hairline_aa.rs L39-L55](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/scan/hairline_aa.rs#L39-L55)); wider strokes are converted to an outline and filled ([src/painter.rs
L544-L569](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/painter.rs#L544-L569)).

Two pipelines. Every stage of the pixel pipeline has a high-precision version and some have a low-precision version; if all stages of a pipeline have a low-precision version, that pipeline is used ([src/pipeline/mod.rs
L7-L45](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/pipeline/mod.rs#L7-L45)). "The `u16` one is usually way faster, but less precise"; a flag forces the high-quality `f32` pipeline
([src/painter.rs L58-L74](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/painter.rs#L58-L74)). The stages include 29 blend modes and texture, gradient and mask sampling ([src/pipeline/mod.rs
L66-L120](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/pipeline/mod.rs#L66-L120)).

What it has and lacks. A paint is a solid colour, a linear, radial or sweep gradient or a pattern ([src/lib.rs L61-L62](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/lib.rs#L61-L62)). The README
lists as out of scope: GPU rendering, text rendering, PDF, other image formats, conic segments, path effects other than dashing, any resource caching and ICC profiles ([README.md
L86-L100](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/README.md#L86-L100)). Clipping uses "just a simple 8bit alpha mask", which the code calls slower than Skia's ([src/mask.rs
L33-L39](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/mask.rs#L33-L39)). A pixmap wider or taller than 8191 pixels is drawn in tiles ([src/painter.rs
L612-L626](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/painter.rs#L612-L626)).

Speed. The README says tiny-skia is "20-100% slower than Skia on x86-64 and about 100-300% slower on ARM" ([README.md L44-L47](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/README.md#L44-L47)). The
benchmark notes name Skia v90 and Rust 1.62, so the numbers are old ([benches/README.md L5-L17](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/benches/README.md#L5-L17)). Nothing was measured here.

### Text

None. "The main missing feature is text rendering" ([README.md L14-L15](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/README.md#L14-L15)), and text is "maybe someday" in the out-of-scope list. A
caller can fill a glyph outline as a path with `fill_path` or supply a mask, but must rasterize and position glyphs elsewhere.

### Without an operating system

The crate is `#![no_std]` without a condition ([src/lib.rs L12](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/lib.rs#L12)), uses `extern crate alloc`, and links `std` only with the `std` feature
([src/lib.rs L19-L33](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/lib.rs#L19-L33)). It refuses to compile without either `std` or `no-std-float`, and `no-std-float` pulls `libm` into
`tiny-skia-path` ([Cargo.toml L43-L55](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/Cargo.toml#L43-L55), [path/Cargo.toml
L20-L26](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/path/Cargo.toml#L20-L26)). Its dependencies are `arrayvec`, `bytemuck`, `cfg-if`, `log` and `tiny-skia-path` ([Cargo.toml
L25-L31](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/Cargo.toml#L25-L31)). The only uses of `std::` are the PNG load and save functions, which exist only with the `png-format` feature, and that
feature requires `std` ([src/pixmap.rs L165-L181](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/pixmap.rs#L165-L181), [Cargo.toml
L55](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/Cargo.toml#L55)). This was not compiled for Space's target.

### What Inuit should take

- A CPU rasterizer that builds with `alloc` alone under BSD-3-Clause: a candidate for path stroking and dashing, gradients and blend modes in Inuit's software path.
- Supersampling with run-length coverage, and a separate fast path for sub-pixel strokes.
- The split between a fast integer pipeline and a slower float pipeline.
- Stated limits: 32767 as the largest coordinate of an anti-aliased fill and 8191 as the largest pixmap dimension ([src/scan/path_aa.rs L60-L68](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/scan/path_aa.rs#L60-L68), [src/painter.rs L620-L626](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/src/painter.rs#L620-L626)).

### What Inuit should keep at a distance

- No text, no conic segments and no analytic anti-aliasing, so its edges are not of Skia's quality. The README calls it "more of a research project" ([README.md
  L17](https://github.com/linebender/tiny-skia/blob/3f723f61b2553fef01a515086a013369c5e2661b/README.md#L17)).
- It draws on the CPU only; Inuit's GPU path stays its own.
- Its `simd` feature changes the instructions the binary needs; Inuit would have to choose a level per target.

## AccessKit

### Facts

| Item | Value |
| --- | --- |
| Repository | <https://github.com/AccessKit/accesskit> |
| Revision read | `0e67cb55053f23bbb561715461c8a3b5dda86f83`, committed 2026-12-20T13:27:03+01:00 |
| Version on crates.io | `accesskit` 0.25.2, published 2026-10-25 ([crates.io](https://crates.io/api/v1/crates/accesskit)). In the tree: `accesskit_consumer` 0.39.3, `accesskit_macos` 0.27.3, `accesskit_unix` 0.24.2, `accesskit_windows` 0.35.3, `accesskit_android` 0.10.0, `accesskit_ios` 0.3.0 and `accesskit_winit` 0.34.3 (the manifests under `adapters/`) |
| License | `license = "MIT OR Apache-2.0"` ([Cargo.toml L25](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/Cargo.toml#L25)). `accesskit_winit` declares `license = "Apache-2.0"` alone ([adapters/winit/Cargo.toml L5](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/winit/Cargo.toml#L5)). Parts are derived from Chromium under its BSD-style licence ([accesskit/src/lib.rs L6-L9](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L6-L9)) |
| Rust version required | `rust-version = "1.89"` in the tree ([Cargo.toml L27](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/Cargo.toml#L27)); crates.io reports 1.87 for 0.25.2 |
| Size, measured with `wc -l` on `src/` | `accesskit` 4,568 lines; `accesskit_consumer` 10,416; `adapters/macos` 2,732; `adapters/unix` 2,768; `adapters/windows` 4,627 |

### Drawing

AccessKit draws nothing. It describes a user interface as a tree of nodes that a screen reader presents in sound or braille. "Each node has an integer ID, a role (for example button, label or text input), and a variety of optional
attributes" ([README.md L13-L16](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/README.md#L13-L16)).

The node tree. A `Node` holds a `Role`, two sets of actions, flags and properties ([accesskit/src/lib.rs L1096-L1113](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L1096-L1113)). A
`NodeId` is a `u64` that is stable within its tree, and a `TreeId` is a UUID ([accesskit/src/lib.rs L703-L749](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L703-L749)). Actions
include click, focus, blur, expand, collapse, custom action, increment, decrement, scrolling and text selection ([accesskit/src/lib.rs
L289-L328](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L289-L328)).

How the tree is updated. A `TreeUpdate` holds new or changed nodes, an optional tree description, a tree id and the focused node. "Each node in this list will overwrite any existing node with the same ID", so unchanged fields must be set
again. A child is added or removed by sending its parent with a new children list ([accesskit/src/lib.rs L3196-L3262](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L3196-L3262),
[ARCHITECTURE.md L97-L107](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/ARCHITECTURE.md#L97-L107)). The adapter, not the renderer, keeps the whole tree. `accesskit_consumer::Tree` holds a current and
a next `TreeState`, applies an update and reports changes through `node_added`, `node_updated`, `focus_moved` and `node_removed` ([accesskit_consumer/src/tree.rs
L67-L76](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit_consumer/src/tree.rs#L67-L76),
[L580-L660](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit_consumer/src/tree.rs#L580-L660)).

How a renderer provides a tree. The renderer implements `ActivationHandler`, whose `request_initial_tree` must deliver a full tree when the platform first asks, and `ActionHandler`, which receives an `ActionRequest` naming a tree, a node,
an action and optional data ([accesskit/src/lib.rs L3327-L3377](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L3327-L3377)). After that it pushes changes with
`Adapter::update_if_active(|| TreeUpdate)`, which does nothing until the platform has activated accessibility ([adapters/macos/src/adapter.rs
L106-L145](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/macos/src/adapter.rs#L106-L145), [adapters/unix/src/adapter.rs
L191-L215](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/unix/src/adapter.rs#L191-L215)). If the first answer is `None`, the adapter shows a placeholder tree until the real one arrives
([adapters/macos/src/adapter.rs L174-L200](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/macos/src/adapter.rs#L174-L200)). At this revision no public type is called a context: `rg
with_action_handler` finds nothing; a `Context` is private to each adapter.

Adapters. macOS speaks NSAccessibility through `objc2-app-kit`, and its adapter must be created on the main thread ([adapters/macos/Cargo.toml
L21-L28](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/macos/Cargo.toml#L21-L28), [adapters/macos/src/adapter.rs
L81-L104](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/macos/src/adapter.rs#L81-L104)). iOS uses UIAccessibility through `objc2-ui-kit` ([adapters/ios/Cargo.toml
L22-L34](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/ios/Cargo.toml#L22-L34)). Android calls the Java API through the `jni` crate ([adapters/android/Cargo.toml
L21](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/android/Cargo.toml#L21)). Linux speaks AT-SPI over D-Bus with `zbus` 5.19 ([adapters/unix/Cargo.toml
L25](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/unix/Cargo.toml#L25)). Windows uses UI Automation with `windows-core` 0.62 ([adapters/windows/Cargo.toml
L24](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/windows/Cargo.toml#L24)). A winit adapter picks the platform adapter for a winit window ([adapters/winit/Cargo.toml
L15-L30](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/adapters/winit/Cargo.toml#L15-L30)). There is no web adapter. The README lists "web (for applications that render their own UI elements to a
canvas)" under planned adapters ([README.md L45-L47](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/README.md#L45-L47)), and the `adapters/` directory holds only android, atspi-common, ios, macos, unix,
windows and winit.

### Text

Text is described, not drawn. A node can have a text role and properties such as a label, a value and character lengths; the crate's tests set a label and character lengths on a node ([accesskit/src/lib.rs
L3396-L3465](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L3396-L3465)). A text selection action carries its range as `ActionData::SetTextSelection` ([accesskit/src/lib.rs
L3309-L3325](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L3309-L3325)). The README says the adapters support single-line and multi-line text input but "don't yet support rich
text or hypertext" ([README.md L35](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/README.md#L35)). A renderer therefore passes plain strings and ranges, never glyphs.

### Without an operating system

The core is `#![cfg_attr(not(any(feature = "pyo3", feature = "schemars")), no_std)]` with `extern crate alloc`: it builds without `std` unless one of those two features is on ([accesskit/src/lib.rs
L11-L13](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/src/lib.rs#L11-L13)). Its only required dependency is `uuid` without default features; `serde`, `enumn`, `pyo3` and `schemars` are
optional ([accesskit/Cargo.toml L17-L29](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit/Cargo.toml#L17-L29)). `accesskit_consumer` is `#![no_std]` and depends on `accesskit` and `hashbrown`
([accesskit_consumer/src/lib.rs L6-L16](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit_consumer/src/lib.rs#L6-L16), [accesskit_consumer/Cargo.toml
L14-L16](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/accesskit_consumer/Cargo.toml#L14-L16)). Every adapter needs its operating system. So Inuit could build and update the node tree and the consumer
tree in Space, where no platform would read it. Nothing was compiled.

### What Inuit should take

- Plain data for accessibility: a node with a role, actions and properties, a stable `u64` id, and updates that replace a whole node. Inuit's element tree could produce a `TreeUpdate` with little more than its own ids.
- Roles and actions declared on the node that draws, as `rune.md` describes for Rune, so that a `.crepus` screen is accessible without extra code.
- The push model, in which the platform adapter keeps the tree and the renderer sends changes. It fits a retained tree.
- `accesskit_consumer::Tree` as a test aid: apply updates and check which events follow. The headless `--tree` command could print the same tree.

### What Inuit should keep at a distance

- The adapters are bound to an operating system. They belong behind an optional feature, and Space gets none.
- The architecture document says the schema is "sparsely documented" and asks for checks with a real screen reader ([ARCHITECTURE.md
  L144-L155](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/ARCHITECTURE.md#L144-L155)).
- The tree requires Rust 1.89 while the published crate says 1.87; Inuit's toolchain must satisfy the one it uses.
- `accesskit_winit` is Apache-2.0 only. Both licences are permissive; record each in `THIRD_PARTY.md`.

## Comparison

| Crate | Role | Version | License | GPU or CPU | Needs std | Text | Smallest useful part |
| --- | --- | --- | --- | --- | --- | --- | --- |
| wgpu | Safe graphics abstraction over Metal, Vulkan, DX12, GL and WebGPU | 31.0.1 | MIT OR Apache-2.0 | GPU | Yes, every backend: "Each of these backends needs `std`" | None | `wgpu-types`: `Backend`, `AdapterInfo`, `Limits`, `DownlevelFlags`, written for `alloc` |
| Vello | 2D vector renderers: one for GPU compute, one for the CPU, one for GPU without compute | 0.12.1; `vello_cpu`, `vello_gpu` 0.5.0 | Apache-2.0 OR MIT | GPU or CPU | `vello` yes; `vello_cpu`, `vello_common` and `glifo` no, with `libm` | Glyph outlines as paths on the GPU; a glyph atlas on the CPU; no shaping | `vello_cpu` without default features, with `libm` and without text, PNG or threads |
| WebRender | Renderer of Firefox: display list to frame to OpenGL | 0.70.1 on crates.io; 0.62.0 in the tree | MPL-2.0 | GPU; software through SWGL, which is C++ | Yes: threads, files and system font libraries | Shaped glyph runs from the client; glyphs rasterized by FreeType, Core Text or DirectWrite into a texture cache | None that builds without `std` |
| tiny-skia | CPU rasterizer, a subset of Skia | 0.12.0 | BSD-3-Clause | CPU | No: `no_std` with the `no-std-float` feature | None | `tiny-skia-path`: paths, stroking and dashing; then the rasterizer |
| AccessKit | Accessibility tree and platform adapters | 0.25.2 | MIT OR Apache-2.0; `accesskit_winit` Apache-2.0 | Neither | Core and consumer no; adapters yes | Roles and properties for text, no glyphs | `accesskit` for the node types and `accesskit_consumer` for the tree |

## Not verified

- Nothing was compiled. Every statement about building without an operating system comes from reading `no_std` attributes, features and uses of `std::`.
- WebRender: crates.io has 0.70.1 while the tree says 0.62.0. Which commit the published crate was made from was not found.
- WebRender: the clipping document describes clip chains, while the code has a clip tree; the picture document names 2048 by 512 tiles, while the constant is 1024 by 512. Neither difference was resolved.
- Vello: the task named "encoding strips" and "bump hardware instancing". There is no strip type in `vello_encoding` at this revision and no such phrase in the repository; the origin of the term was not found.
- Vello: whether `vello_cpu` compiles for the x86_64 guest, in particular its SIMD code without `std`, was not tested.
- wgpu: the published 31.0.1 was not compared with the tree.
- tiny-skia: its speed was not measured, and the README numbers come from a benchmark setup that names Rust 1.62.
- AccessKit: a search of crates.io for "accesskit" showed no web adapter from the project; the search returned 30 results and the third-party `egui-web-accesskit` was not read.
- No adapter was run with a screen reader.

## Sources

Files were read at the revisions in the facts tables, through a shallow sparse clone for wgpu, Vello, tiny-skia and AccessKit and through `raw.githubusercontent.com` for WebRender. The line links in the text point at each file.

- wgpu: <https://github.com/gfx-rs/wgpu> at `cf742e1dc3c66830644fee5e7ce2b97712ecc64a`; crates.io API for [`wgpu`](https://crates.io/api/v1/crates/wgpu).
- Vello: <https://github.com/linebender/vello> at `b14c41d4efb5aa1127c8509366185559cbd08720`; crates.io API for [`vello`](https://crates.io/api/v1/crates/vello), [`vello_cpu`](https://crates.io/api/v1/crates/vello_cpu),
  [`vello_common`](https://crates.io/api/v1/crates/vello_common), [`vello_gpu`](https://crates.io/api/v1/crates/vello_gpu), [`glifo`](https://crates.io/api/v1/crates/glifo) and
  [`vello_encoding`](https://crates.io/api/v1/crates/vello_encoding).
- WebRender: `gfx/wr` in <https://github.com/mozilla-firefox/firefox> at `9916acd6c27344b937bb7311902f6718f640a97d`, found through the [commits API](https://api.github.com/repos/mozilla-firefox/firefox/commits/HEAD) and the contents API for
  directory listings; `gfx/docs/RenderingOverview.md` in the same repository; the [servo/webrender mirror](https://github.com/servo/webrender/blob/e1c924ebad9ffdfe8c8c606aba77eb3f888c396a/README.md) at
  `e1c924ebad9ffdfe8c8c606aba77eb3f888c396a`; crates.io API for [`webrender`](https://crates.io/api/v1/crates/webrender), [`webrender` 0.70.1](https://crates.io/api/v1/crates/webrender/0.70.1),
  [`webrender_api`](https://crates.io/api/v1/crates/webrender_api), [`wr_glyph_rasterizer`](https://crates.io/api/v1/crates/wr_glyph_rasterizer) and [`swgl`](https://crates.io/api/v1/crates/swgl).
- tiny-skia: <https://github.com/linebender/tiny-skia> at `3f723f61b2553fef01a515086a013369c5e2661b`; crates.io API for [`tiny-skia`](https://crates.io/api/v1/crates/tiny-skia).
- AccessKit: <https://github.com/AccessKit/accesskit> at `0e67cb55053f23bbb561715461c8a3b5dda86f83`; crates.io API for [`accesskit`](https://crates.io/api/v1/crates/accesskit) and the [search for
  "accesskit"](https://crates.io/api/v1/crates?q=accesskit&per_page=30).
