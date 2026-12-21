# GPUI, Zed's UI framework, and the gpui-ce fork

GPUI is a GPU-accelerated UI framework for Rust, written by Zed Industries for
the Zed editor. It is kept in its own repository, `zed-industries/gpui`, and
published on crates.io as `gpui` with a set of helper crates. A community fork,
`gpui-ce`, is published beside it. This study reads both from source: how GPUI
draws, lays out text, builds its element tree, handles input, talks to each
platform and runs headless, and then what the fork changes. Two things in the
task are out of date. At the revision read, zed has no `crates/gpui` directory
and takes GPUI from a git revision of the separate repository
([zed `Cargo.toml` L504-L515](https://github.com/zed-industries/zed/blob/424843ec7fd80495be12ed3d7daaa4f4dbc4dacf/Cargo.toml#L504-L515)).
And `gpui` 0.3.0 has been on crates.io since 2026-12-09, so 0.2.2 is no longer
the latest version ([crates.io API](https://crates.io/api/v1/crates/gpui),
read 2026-12-21).

## Facts

| Item | Value |
| --- | --- |
| Repository | [`zed-industries/gpui`](https://github.com/zed-industries/gpui), a workspace of 21 crates ([`Cargo.toml` L3-L25](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/Cargo.toml#L3-L25)) |
| Revision read | `a923622dad256b17ee2b95f64d7d847f510754cd`, committed 2026-12-20T18:20:11Z. Zed was read at `424843ec7fd80495be12ed3d7daaa4f4dbc4dacf`, committed 2026-12-20T18:03:39Z. It pins GPUI at rev `ae352876787d0f3ec39592b7ba8fc6186eb4700e` |
| License | `license = "Apache-2.0"` ([`crates/gpui/Cargo.toml` L8](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/Cargo.toml#L8)). [`LICENSE-APACHE`](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/LICENSE-APACHE#L1-L3): "Copyright 2022 - 2025 Zed Industries, Inc." |
| Latest version | `gpui` 0.3.0, published 2026-12-09. `gpui-ce` 0.3.0, published 2026-10-20 ([`gpui`](https://crates.io/api/v1/crates/gpui), [`gpui-ce`](https://crates.io/api/v1/crates/gpui-ce), read 2026-12-21) |
| Versions on crates.io | `gpui`: 0.1.0 (2022, MIT, yanked), 0.2.0, 0.2.1, 0.2.2 (2025-10-22), 0.3.0. `gpui-ce`: 0.3.2 and 0.3.3 (2025-12-27, both yanked), 0.2.2 (2026-08-28), 0.3.0 |
| Rust version | No MSRV guarantee; GPUI tracks the latest stable Rust ([`README.md` L17](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/README.md#L17)). [`rust-toolchain.toml`](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/rust-toolchain.toml#L1-L2) pins 1.100.0. The published `gpui-ce` 0.3.0 declares `rust-version = "1.95"` |
| Maintainers | Owners of `gpui` on crates.io: Veykril (Lukas Wirth), maxbrunsfeld (Max Brunsfeld), mikayla-maki (Mikayla Maki), MrSubidubi (Finn Evers) and the team `zed-industries:crates-io` ([API](https://crates.io/api/v1/crates/gpui/owners)). Owner of `gpui-ce`: philocalyst (Miles Wirht) ([API](https://crates.io/api/v1/crates/gpui-ce/owners)). Both read 2026-12-21 |
| Size | `crates/gpui/src`: 120,583 lines of Rust in 120 files. All crates under `crates/`: 245,956 lines in 381 files. The three main shader files: 4,371 lines. Published `gpui` 0.3.0 archive: 5,496,906 bytes |
| Main dependencies | taffy `=0.16.1`, wgpu 31.0.1, swash 0.2.6, cosmic-text 0.19.0, resvg 0.51, accesskit 0.25.2, Zed's fork of font-kit `0.14.1-zed`, skrifa 0.50 ([`Cargo.toml` L56-L160](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/Cargo.toml#L56-L160), [`crates/gpui/Cargo.toml` L108](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/Cargo.toml#L108)) |

Sizes were measured with `find ... -name '*.rs' | xargs cat | wc -l` on a
sparse clone of each repository. Nothing was built or run.

## Drawing

A frame ends in one `Scene`. The scene holds one vector per kind of
primitive: shadows, quads, paths, underlines, monochrome, subpixel and
polychrome sprites, surfaces and native views, plus sprite animations
([`scene.rs` L79-L102](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L79-L102)).
Each vector entry is a plain `#[repr(C)]` struct that the renderer uploads as
instance data. A `Quad` holds a draw order, a border style, bounds, a content
mask, a background, a border colour, four corner radii and four border widths
([`scene.rs` L1036-L1049](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L1036-L1049)).

| Primitive | Fields | Source |
| --- | --- | --- |
| `Underline` | thickness before rounding, bounds, mask, colour, thickness, wavy flag | [`scene.rs` L1057-L1072](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L1057-L1072) |
| `Shadow` | blur radius, bounds, corner radii, mask, colour, shape bounds and radii, inset flag | [`scene.rs` L1080-L1095](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L1080-L1095) |
| `MonochromeSprite` | atlas tile, bounds, mask, colour, transformation matrix | [`scene.rs` L1114-L1125](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L1114-L1125) |
| `PolychromeSprite` | atlas tile, greyscale flag, opacity, bounds, mask, corner radii | [`scene.rs` L1198-L1210](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L1198-L1210) |
| `PaintedPath` | tiles of quadratic curves cut from a path, one `PathPaint` | [`scene.rs` L1311-L1346](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L1311-L1346) |

- A content mask is a rectangle only ([`scene.rs` L23-L31](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L23-L31)).
- **Draw order.** A paged R-tree gives every inserted primitive a draw order. A primitive that overlaps an earlier one gets a new order. One that overlaps nothing, or only primitives of a kind that may share, reuses that order. All primitives of one layer, the group between `push_layer` and `pop_layer`, share an order ([`scene.rs` L164-L203](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L164-L203), [`bounds_tree.rs` L57-L75](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene/bounds_tree.rs#L57-L75)). Within one order the renderer draws by kind, then by atlas texture, so that draws batch ([`scene.rs` L544-L564](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L544-L564)). `finish()` sorts each vector and `batches()` yields one range per kind and texture ([`scene.rs` L389-L418](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L389-L418), [L979-L999](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L979-L999)).
- **Depth.** Each quad gets its own depth from its index ([`scene.rs` L512-L521](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L512-L521)). Other kinds are drawn at the depth of the quads before them, under a depth test ([`metal_renderer.rs` L770-L783](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/metal_renderer.rs#L770-L783)). Opaque rectangles without corners or borders are drawn first in a separate pass that writes depth ([`shaders.metal` L73-L78](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L73-L78)).

**The quad shader.** On Metal every batch is one instanced draw of a triangle
strip with four vertices. The vertex shader reads the primitive struct from an
instance buffer and clips the quad to its content mask
([`shaders.metal` L80-L108](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L80-L108)).
The fragment shader computes a signed distance to a rounded rectangle with
four corner radii, draws a border of four widths over the background and
antialiases the outer edge
([L110-L212](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L110-L212)).
An unshaped quad takes a fast path that returns its colour unmodified
([L100](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L100),
[L113-L115](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L113-L115)).
A dashed border uses dashes of twice the border width and gaps of one width
([L226-L233](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L226-L233)).

| Effect | How it is drawn | Source |
| --- | --- | --- |
| Gradient | A `Background` holds a solid colour or exactly two colour stops with an angle ([`color.rs` L782-L787](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/color.rs#L782-L787)). The shader mixes the two stops in sRGB or Oklab and adds an ordered 4 by 4 dither | [`shaders.metal` L1248-L1316](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L1248-L1316) |
| Patterns | A stripe pattern and a checkerboard are the other two background kinds | [`shaders.metal` L1318-L1343](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L1318-L1343) |
| Shadow | Computed per pixel from an approximation of a blurred rounded rectangle, with a rational approximation of the error function. An inset shadow is the complement, clipped to the element | [`shaders.metal` L497-L611](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L497-L611) |
| Underline | Straight, or a sine wave whose amplitude and frequency scale with the thickness | [`shaders.metal` L637-L666](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L637-L666) |
| Monochrome sprite | One alpha byte per pixel from the atlas, multiplied by a colour. Sampling is linear and clamped to the outermost texel centres | [`shaders.metal` L699-L716](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L699-L716) |
| Polychrome sprite | RGBA from the atlas, optional greyscale and rounded corners | [`shaders.metal` L751-L776](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L751-L776) |
| Path | Tiles of quadratic curves filled by winding number in the fragment shader. The coverage estimate is adapted from Slug, under the MIT licence | [`shaders.metal` L785-L1000](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/shaders.metal#L785-L1000) |

**The sprite atlas.** An `AtlasTile` names a texture by index and kind, and a
rectangle in it
([`atlas.rs` L6-L15](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/atlas.rs#L6-L15)).
Tiles are packed with etagere
([`atlas.rs` L42-L51](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/atlas.rs#L42-L51)).
There are three texture kinds: monochrome, polychrome and subpixel
([`atlas.rs` L31-L35](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/atlas.rs#L31-L35)).
An `AtlasKey` is a glyph, an SVG or an image. Emoji glyphs and images go to
polychrome textures, subpixel glyphs to subpixel textures and everything else
to monochrome textures
([`platform.rs` L2078-L2103](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform.rs#L2078-L2103)).
`PlatformAtlas::get_or_insert_with` builds and uploads a tile the first time a
key is used
([`platform.rs` L2140-L2144](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform.rs#L2140-L2144)).
An SVG is rendered by resvg to a one-byte alpha mask at twice the requested
scale ([`svg_renderer.rs` L21-L40](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/svg_renderer.rs#L21-L40)).

**Three renderers draw the same scene.**

| Renderer | Crate | How the shaders are made | Source |
| --- | --- | --- | --- |
| Metal | `gpui_renderer_metal` | Metal Shading Language, 1,360 lines, compiled by `xcrun metal` and `xcrun metallib` at build time and embedded. `cbindgen` writes the struct bindings from the Rust structs | [`build.rs` L13-L18](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/build.rs#L13-L18) |
| wgpu | `gpui_renderer_wgpu` | WGSL, 1,584 lines, plus a storage-buffer variant, a subpixel variant and a WebGL variant. Naga validates them in tests | [`wgpu_renderer.rs` L24-L47](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/wgpu_renderer.rs#L24-L47) |
| Direct3D 11 | `gpui_renderer_d3d11` | HLSL, 1,427 lines, compiled by `fxc.exe` at build time into eight shader modules | [`build.rs` L9-L38](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_d3d11/build.rs#L9-L38) |

- **Metal.** The renderer writes all primitives of a frame into one instance buffer pool with 256-byte alignment and a 256 MB limit, then draws each batch with one instanced call ([`metal_renderer.rs` L46-L47](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/metal_renderer.rs#L46-L47), [L727-L852](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/metal_renderer.rs#L727-L852)). It never receives subpixel sprites, and the macOS window reports that subpixel rendering is unsupported ([`metal_renderer.rs` L845](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/metal_renderer.rs#L845), [`gpui_platform_macos/src/window.rs` L2107-L2109](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_macos/src/window.rs#L2107-L2109)).
- **wgpu.** The renderer creates its instance with the Vulkan and OpenGL backends, first tries a Vulkan-only instance, and keeps it when it finds a hardware GPU. Adapters are sorted by device type, then by backend, with Vulkan, Metal and Dx12 ahead of OpenGL. In a browser the instance uses WebGPU and WebGL ([`wgpu_context.rs` L483-L484](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/wgpu_context.rs#L483-L484), [L519-L566](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/wgpu_context.rs#L519-L566), [L673-L724](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/wgpu_context.rs#L673-L724), [L359-L361](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/wgpu_context.rs#L359-L361)). It uses a 32-bit float depth buffer ([`wgpu_renderer.rs` L73](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/wgpu_renderer.rs#L73)).
- **Direct3D 11.** Windows uses this renderer by default. It is the platform's `d3d11` feature ([`gpui_platform_windows/Cargo.toml` L22-L24](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_windows/Cargo.toml#L22-L24)). The task's "wgpu-based DirectX backend" does not exist: wgpu reaches Vulkan and OpenGL natively, and WebGPU and WebGL in a browser ([`gpui_renderer_wgpu/Cargo.toml` L52-L60](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/Cargo.toml#L52-L60)).

## Text and layout

**Text has two halves.** `TextSystem` in the `gpui` crate resolves fonts,
caches metrics and wraps lines. A `PlatformTextSystem`, written once per
platform, loads fonts, shapes lines and rasterises glyphs
([`text_system.rs` L311-L321](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/text_system.rs#L311-L321),
[`platform.rs` L1854-L1910](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform.rs#L1854-L1910)).

| Platform | Font loading, shaping and rasterising | Source |
| --- | --- | --- |
| macOS, iOS | Core Text shapes and rasterises. Zed's fork of font-kit loads and matches fonts | [`gpui_platform_apple/src/text_system.rs` L20-L37](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_apple/src/text_system.rs#L20-L37), [L124](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_apple/src/text_system.rs#L124) |
| Linux, FreeBSD, web | `CosmicTextSystem`: cosmic-text 0.19 loads fonts and shapes, swash 0.2.6 scales and rasterises, font-kit matches a face to a request | [`cosmic_text_system.rs` L2-L24](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/cosmic_text_system.rs#L2-L24), [L1441-L1447](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/cosmic_text_system.rs#L1441-L1447) |
| Windows | DirectWrite: a factory, a text analyser, font fallback and glyph run analysis. Gamma and contrast come from the system rendering parameters | [`direct_write.rs` L14-L23](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_windows/src/direct_write.rs#L14-L23), [L56-L66](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_windows/src/direct_write.rs#L56-L66) |

Parley and fontique are not in upstream at this revision. A search of every
file under `crates/` for either name finds nothing. They are the text stack of
`gpui-ce`, described under `## gpui-ce against upstream GPUI`.

- **Font resolution.** The requested family is tried first. If it fails, a fixed list of ten fallback families is tried in order ([`text_system.rs` L415-L427](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/text_system.rs#L415-L427), [L742-L789](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/text_system.rs#L742-L789)).
- **Shaping.** A line is shaped into a `LineLayout` of runs, one font per run, each holding glyphs in paint order ([`line_layout.rs` L22-L53](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/text_system/line_layout.rs#L22-L53)). Layouts are cached for two frames under a key of text, font size, font runs, wrap width and line clamp, so a line drawn again in the next frame is not shaped again ([`line_layout.rs` L1324-L1370](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/text_system/line_layout.rs#L1324-L1370)).
- **Wrapping.** `shape_text` splits text on newlines and wraps each line with a `LineWrapper` ([`text_system.rs` L941-L1049](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/text_system.rs#L941-L1049), [`line_wrapper.rs` L29-L38](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/text_system/line_wrapper.rs#L29-L38)).
- **Glyphs.** A glyph is rasterised on demand into the atlas at one of four subpixel positions along x and one along y ([`text_system.rs` L57-L61](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/text_system.rs#L57-L61)).

**Layout is Taffy**, version `=0.16.1` with flexbox, grid and block layout
enabled ([`Cargo.toml` L148](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/Cargo.toml#L148),
[`crates/gpui/Cargo.toml` L114-L119](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/Cargo.toml#L114-L119)).
`TaffyLayoutEngine` wraps a `TaffyTree` with rounding turned off
([`taffy.rs` L142-L153](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L142-L153),
[L219-L231](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L219-L231)).

- Layout nodes stay alive from one frame to the next under a cache keyed by the hash of the element's id path, so Taffy can skip a subtree whose styles and children did not change ([`taffy.rs` L164-L198](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L164-L198)).
- A leaf measures itself through a `Measure` closure that returns a size and the first baseline, which flex items can align on ([`taffy.rs` L28-L47](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L28-L47)).
- Layout runs in device pixels. A measured size is snapped to whole device pixels before Taffy places it ([`taffy.rs` L545-L608](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L545-L608)).

## Element tree

A view implements `Render`, which returns an element tree built from the
current state
([`element.rs` L173-L176](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L173-L176)).
Every frame builds the tree again and drops it before the next frame. Only
what an element stores in an element state survives
([`element.rs` L10-L17](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L10-L17)).

- **The `Element` trait.** `request_layout` asks Taffy for a node, `prepaint` records hitboxes once bounds are known, and `paint` writes primitives into the scene ([`element.rs` L53-L106](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L53-L106)). A wrapper moves each element through these steps in order and panics on a call out of turn ([`element.rs` L382-L593](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L382-L593)). Elements are boxed into an arena ([`element.rs` L746](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L746), [`arena.rs`](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/arena.rs)).
- **Identity.** An element may carry an `ElementId`. The window keeps a stack of the ids of the elements being drawn, and `GlobalElementId` is that path together with a hash of it ([`element.rs` L221-L285](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L221-L285), [`window.rs` L800-L827](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L800-L827)).
- **Element states.** A frame keeps a slot map of states. Each slot is keyed by the global id and the state's type, and owned by a frame record ([`window.rs` L855-L885](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L855-L885)). `with_element_state` hands an element the value it stored last frame and stores the new value ([`window.rs` L4957-L5018](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L4957-L5018)). States whose owner is gone are removed at the end of the frame ([`window.rs` L4097-L4109](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L4097-L4109)).
- **A frame.** `Window::draw` requests layout of the root, prepaints the tree and the overlays, hit-tests the mouse position, paints into a cleared scene and calls `scene.finish()`. `present` then hands the scene to the platform window ([`window.rs` L3887-L4077](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L3887-L4077), [L4201-L4300](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L4201-L4300)).
- **Cached views.** A view's prepaint and paint are recorded as a `FrameRecord` of paint operations ([`frame_records.rs` L1-L9](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window/frame_records.rs#L1-L9)). On a later frame the record is replayed when the view is not dirty and its bounds, clip, text style, rem size and opacity are unchanged ([`replay.rs` L56-L67](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window/replay.rs#L56-L67)).
- **The next frame.** `on_next_frame` queues a closure that runs after the current frame and asks the platform for another frame ([`window.rs` L2988-L2995](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L2988-L2995)). An animated sprite is moved by the scene before a present, without the tree being rebuilt ([`scene.rs` L124-L150](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L124-L150)).

## Input

The platform delivers a `PlatformInput` to the window
([`platform.rs` L1449](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform.rs#L1449)).
`Window::dispatch_event` turns it into mouse, key, touch and text-input events
([`window.rs` L6474](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L6474)).
Hitboxes inserted during prepaint decide which elements receive mouse events
([`window.rs` L6103](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L6103)).

- **The dispatch tree.** During a frame the window records a tree of nodes. Each node holds key listeners, action listeners, a key context and its parent ([`key_dispatch.rs` L62-L103](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/key_dispatch.rs#L62-L103)).
- **Keys and keybindings.** `dispatch_key` matches the typed keystrokes against the keymap, using the context stack from the root to the focused node. It returns the bindings to run, the pending keystrokes of an unfinished sequence such as `cmd-k left`, and the keystrokes to replay ([`key_dispatch.rs` L632-L675](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/key_dispatch.rs#L632-L675)). The deepest matching context wins, then the later binding. A `NoAction` or `Unbind` binding suppresses weaker bindings ([`keymap.rs` L179-L285](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/keymap.rs#L179-L285)).
- **Actions.** An action is a unit struct from `actions!` or a data type with `#[derive(Action)]` ([`action.rs` L11-L40](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/action.rs#L11-L40), [L57-L66](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/action.rs#L57-L66)). A view registers a handler with `on_action` on a focus-tracked element that carries a key context ([`key_dispatch.rs` L1-L49](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/key_dispatch.rs#L1-L49)).
- **Dispatch.** An action runs in four passes: global capture, capture from the root to the node, bubble from the node to the root, and global bubble. A bubble listener stops the propagation ([`window/dispatch.rs` L8-L38](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window/dispatch.rs#L8-L38), [L72-L74](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window/dispatch.rs#L72-L74)).

## Headless rendering

- **`TestPlatform`** is an in-memory windowing backend for tests and benchmarks. By default it uses `NoopTextSystem`, which returns fixed metrics and empty glyph rasters ([`platform/test/platform.rs` L32-L33](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform/test/platform.rs#L32-L33), [L107-L109](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform/test/platform.rs#L107-L109), [`platform.rs` L1913-L1984](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform.rs#L1913-L1984)).
- **`TestWindow`** uses a `HeadlessAtlas` unless a renderer is supplied. The atlas hands out tile ids without uploading any pixels, so painting runs to completion and nothing is drawn ([`platform/test/window.rs` L160-L165](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform/test/window.rs#L160-L165), [`platform.rs` L2322-L2328](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform.rs#L2322-L2328)). `draw` counts the frame and renders only when a renderer exists. `render_to_image` fails without one ([`platform/test/window.rs` L961-L994](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform/test/window.rs#L961-L994)).
- **`HeadlessAppContext`** builds an app on `TestPlatform` with a real platform text system and an optional renderer factory. `capture_screenshot` returns a BGRA image of a window ([`headless_app_context.rs` L1-L9](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/app/headless_app_context.rs#L1-L9), [L66-L99](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/app/headless_app_context.rs#L66-L99), [L173-L180](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/app/headless_app_context.rs#L173-L180)).
- **`PlatformHeadlessRenderer`** is the trait for a renderer that draws a scene into an offscreen target and reads the pixels back ([`platform.rs` L1711-L1738](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform.rs#L1711-L1738)). Metal, wgpu and Direct3D 11 each implement it, and `gpui_platform::current_headless_renderer` picks one per operating system ([`gpui_platform/src/gpui_platform.rs` L115-L129](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform/src/gpui_platform.rs#L115-L129)).
- **A headless application.** `gpui_platform::headless()` returns an application whose platform is the headless form of the current one ([`gpui_platform/src/gpui_platform.rs` L21-L23](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform/src/gpui_platform.rs#L21-L23), [L63-L83](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform/src/gpui_platform.rs#L63-L83)). On Linux with no display server it opens windows that lay out and handle input but draw nothing ([`gpui_platform_linux/src/linux/headless.rs` L9-L12](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_linux/src/linux/headless.rs#L9-L12)).
- **Visual tests.** On macOS, `VisualTestAppContext` combines the real platform with a deterministic test dispatcher. Its windows open off screen and screenshots come from `render_to_image` ([`visual_test_context.rs` L11-L19](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/app/visual_test_context.rs#L11-L19)). `gpui_visual_tests` renders a catalog of scenes with each platform's real text system and headless renderer, and compares them daily across commits and platforms ([`README.md`](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_visual_tests/README.md)).

Every headless path that produces pixels uses a GPU API. I found no code that
rasterises a `Scene` on the CPU.

## Phones, embedded devices and no_std

| Target | What exists | Source |
| --- | --- | --- |
| iOS | An experimental `gpui_platform_ios` crate connects UIKit to GPUI's application lifecycle and windows, and handles touch, native text input, and keyboard and safe-area changes. Its windows use `MetalRenderer::from_layer`. The headless flag is ignored | [`README.md`](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_ios/README.md), [`ios/window.rs` L287-L324](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_ios/src/ios/window.rs#L287-L324), [`ios.rs` L56-L58](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_ios/src/ios.rs#L56-L58) |
| Android | No platform crate. Android appears in a build condition that adds libc, in an `OperatingSystem::Android` value for key contexts, and in Android scroll physics | [`crates/gpui/Cargo.toml` L167](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/Cargo.toml#L167), [`keymap/context.rs` L40](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/keymap/context.rs#L40), [`gestures.rs` L185](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/gestures.rs#L185) |
| Web | `gpui_platform_web` runs one window in a browser canvas, prefers WebGPU and falls back to WebGL2. wgpu is built with its `webgl` feature for wasm | [`README.md`](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_web/README.md), [`gpui_renderer_wgpu/Cargo.toml` L60](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/Cargo.toml#L60) |

- **no_std.** No file in the workspace declares `no_std`. The scene uses `Rc` for path tiles and `std::time::Duration`, and elements use `Rc`, `Arc` and `Any` ([`scene.rs` L15-L18](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L15-L18), [L1317](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L1317), [`element.rs` L42-L47](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L42-L47)). Nothing in the core, layout or text code builds without the standard library.
- **Without a GPU.** Nothing draws without a GPU API. The only drawing without one hands out atlas tiles and produces no pixels, as described under `## Headless rendering`.

## gpui-ce against upstream GPUI

| Item | Upstream `gpui` | `gpui-ce` |
| --- | --- | --- |
| Repository | [`zed-industries/gpui`](https://github.com/zed-industries/gpui) | [`gpui-ce/gpui-ce`](https://github.com/gpui-ce/gpui-ce), created 2025-12-12 ([GitHub API](https://api.github.com/repos/gpui-ce/gpui-ce), read 2026-12-21) |
| Revision read | `a923622d`, 2026-12-20 | `7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db`, committed 2026-12-15T13:43:46-05:00 |
| License | Apache-2.0 | Apache-2.0 ([`LICENSE.md`](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/LICENSE.md), [`Cargo.toml` L37](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/Cargo.toml#L37)) |
| Maintainer | Zed Industries, with the crates.io owners listed under `## Facts` | The gpui-ce organisation. The crate's crates.io owner is philocalyst (Miles Wirht) |
| Latest version | 0.3.0, 2026-12-09 | 0.3.0, 2026-10-20, with MSRV 1.95. The repository is at 0.4.0, unreleased, with MSRV 1.100.0 ([`CHANGELOG.md` L9-L17](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/CHANGELOG.md#L9-L17), [L61](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/CHANGELOG.md#L61)) |
| Crates on crates.io | `gpui`, `gpui_platform` and one crate per platform and renderer, all 0.3.0. `gpui_renderer_metal` is not on crates.io | `gpui-ce` 0.3.0, with `gpui_ce_parley`, `gpui_ce_render`, `gpui_ce_wgpu`, `gpui_ce_platform`, `gpui_ce_macos`, `gpui_ce_linux`, `gpui_ce_windows` and `gpui_ce_web` at 0.3.0. Eleven helper crates are at 0.4.0-alpha.7, published 2026-11-22 (crates.io API, read 2026-12-21) |

- **Compatibility.** The fork's README says it is "mostly API compatible with upstream, but that is changing" ([`README.md` L11](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/README.md#L11)).
- **Text.** The fork replaced the line-by-line text system with Parley 0.12 for layout and Fontique 0.12 for font discovery, in a crate of its own ([`gpui_ce_parley/src/lib.rs` L1-L9](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/crates/gpui_ce_parley/src/lib.rs#L1-L9), [`text_system.rs` L1-L27](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/crates/gpui_ce_parley/src/text_system.rs#L1-L27)). The changelog dates this to 0.3.0 ([`CHANGELOG.md` L86](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/CHANGELOG.md#L86)). Swash 0.2.6 still rasterises glyphs, behind a `swash` feature ([`gpui_render/Cargo.toml` L15-L17](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/crates/gpui_render/Cargo.toml#L15-L17)). macOS keeps font-kit and Core Text ([`gpui_macos/Cargo.toml`](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/crates/gpui_macos/Cargo.toml)).
- **Shaders.** The fork writes its shaders once in Rust, with `wgsl-rs`, and compiles them at build time into WGSL, a downlevel WGSL for WebGL2 and GLES, HLSL, GLSL and MSL with Naga ([`gpui_render/build.rs` L1-L6](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/crates/gpui_render/build.rs#L1-L6)). Upstream keeps three hand-written shader sets.
- **Scene.** The fork adds backdrop filters with a chain of blur filters ([`gpui/src/scene.rs` L864-L878](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/crates/gpui/src/scene.rs#L864-L878)). Its changelog for 0.3.0 also lists style transitions, unified WGSL shaders with an opt-in macOS wgpu renderer, smooth corners, gradients for borders and shadows, custom dash lengths for borders, bidirectional text, inline elements and overflow fade clipping ([`CHANGELOG.md` L57-L210](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/CHANGELOG.md#L57-L210)). Upstream's scene has none of these effects: a search for backdrop, smoothing or fade in its `scene.rs` finds nothing.
- **Platforms.** The fork has crates for macOS, Linux, FreeBSD, Windows and the web. No crate under its `crates/` directory mentions iOS or Android in its manifest.
- **Policy.** The fork asks contributors not to use LLMs to write prose, requires any other LLM use to be disclosed, allows only humans as commit authors, and admits new contributors through a vouch system ([`AI_POLICY.md`](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/AI_POLICY.md), [`MAINTENANCE.md`](https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/MAINTENANCE.md)).

## What Inuit should borrow

These are suggestions from this study, not decisions.

1. **One flat list of typed primitives per frame.** GPUI's scene is a small set of plain structs that every renderer reads in the same order. A software painter and a GPU painter could consume such a list unchanged.
2. **A draw order computed from geometry.** A spatial tree gives overlapping primitives separate orders and lets the rest share one, which keeps batching possible without sorting by paint order alone.
3. **Effects that are functions of a pixel.** Rounded corners, borders, shadows and wavy underlines are each computed in a fragment shader from a short formula. The same formula can run per pixel in a CPU painter, which gives one definition of each effect for both painters.
4. **Rectangular clips only.** A content mask is one rectangle, which is cheap to apply on a CPU and enough for most screens.
5. **A boundary between shaping and wrapping.** Shaping goes through one trait with a small surface, and a two-frame cache keeps a line from being shaped twice. A renderer that must run without an operating system could put a small shaping implementation behind such a trait.
6. **Layout nodes kept between frames.** Caching layout nodes by the hash of an element's id path lets the layout engine skip unchanged subtrees.
7. **Element states keyed by id path and type.** This gives an element a place to keep state across frames without keeping the whole tree alive.
8. **A headless context with a screenshot.** `HeadlessAppContext` shows the smallest shape of what such a test needs: an app, a window of a given size, a deterministic clock, and a call that returns the pixels.

## What Inuit should avoid

1. **Depending on the standard library everywhere.** GPUI's scene, layout and text code cannot be built without it, so none of them can serve Space as it stands.
2. **Needing a GPU to draw anything.** GPUI's headless tests without a renderer draw no pixels at all. A software path has to be written, not borrowed from GPUI.
3. **Three hand-written shader sets and three renderers.** Metal, wgpu and Direct3D 11 each carry their own shader source. The fork keeps one source and translates it to each dialect, which suggests that one source is worth considering.
4. **A different text shaper on every platform.** Core Text, cosmic-text and DirectWrite produce different glyphs for the same text. GPUI's visual test catalog states that platforms' images never match, and it compares only how much they differ.
5. **Size.** `window.rs` alone is 13,463 lines and `interactivity.rs` 6,515 ([`window.rs`](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs), [`interactivity.rs`](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/interactivity.rs)). A screen described in `.crepus` needs a small part of that.

## Not verified

- Nothing was built or run, so this study has no frame counts, timings or
  screenshots.
- The published `gpui` 0.3.0 crate differs from the git revision read. Its
  manifest depends on `ttf-parser`, where the git revision depends on `skrifa`.
  I did not find which commit 0.3.0 was published from.
- Whether the wgpu headless renderer would select a software adapter, such as
  Mesa's llvmpipe, on a machine with no GPU. I read that it enumerates every
  adapter and did not read of a software filter on that path.
- Which commit `gpui-ce` 0.3.0 was published from, and whether the fork has
  taken every fix from upstream since it was created.
- The date when the `crates/gpui` directory left the zed repository. I read
  only the current revision of zed.
- The Direct3D 11 and wgpu renderers were read through their function lists and
  a few functions, not line by line. The iOS platform was read through its
  README and a search of its window code.
- The internals of Parley, Fontique, cosmic-text and swash. This study read how
  GPUI calls them, not how they work.

## Sources

All web sources were read on 2026-12-21. Line numbers refer to the revision
named in each link.

Upstream GPUI at `a923622dad256b17ee2b95f64d7d847f510754cd`, under
`https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/`:

- Root: `Cargo.toml`, `LICENSE-APACHE`, `rust-toolchain.toml`
- `crates/gpui/`: `Cargo.toml`, `README.md`
- `crates/gpui/src/`: `gpui.rs`, `arena.rs`, `atlas.rs`, `color.rs`, `element.rs`, `key_dispatch.rs`, `keymap.rs`, `keymap/context.rs`, `platform.rs`, `scene.rs`, `scene/bounds_tree.rs`, `svg_renderer.rs`, `taffy.rs`, `text_system.rs`, `text_system/line_layout.rs`, `text_system/line_wrapper.rs`, `window.rs`, `window/dispatch.rs`, `window/frame_records.rs`, `window/replay.rs`
- `crates/gpui/src/platform/`: `test/platform.rs`, `test/window.rs`, `visual_test.rs`
- `crates/gpui/src/app/`: `headless_app_context.rs`, `visual_test_context.rs`
- `crates/gpui_renderer_metal/`: `Cargo.toml`, `README.md`, `build.rs`, `src/metal_renderer.rs`, `src/shaders.metal`
- `crates/gpui_renderer_wgpu/`: `Cargo.toml`, `src/cosmic_text_system.rs`, `src/wgpu_context.rs`, `src/wgpu_renderer.rs`
- `crates/gpui_renderer_d3d11/`: `Cargo.toml`, `README.md`, `build.rs`
- `crates/gpui_platform/`: `Cargo.toml`, `src/gpui_platform.rs`
- `crates/gpui_platform_apple/src/text_system.rs`
- `crates/gpui_platform_macos/`: `Cargo.toml`, `README.md`, `src/window.rs`
- `crates/gpui_platform_ios/`: `Cargo.toml`, `README.md`, `src/ios.rs`, `src/ios/window.rs`
- `crates/gpui_platform_linux/`: `Cargo.toml`, `README.md`, `src/linux/headless.rs`
- `crates/gpui_platform_web/`: `Cargo.toml`, `README.md`
- `crates/gpui_platform_windows/`: `Cargo.toml`, `src/direct_write.rs`
- `crates/gpui_visual_tests/`: `Cargo.toml`, `README.md`
- `RELEASING.md`
- [`https://api.github.com/repos/zed-industries/gpui`](https://api.github.com/repos/zed-industries/gpui)
- [`https://crates.io/api/v1/crates/gpui`](https://crates.io/api/v1/crates/gpui) and [`https://crates.io/api/v1/crates/gpui/owners`](https://crates.io/api/v1/crates/gpui/owners)
- The published `gpui` 0.3.0 and 0.2.2 crate archives from `https://static.crates.io/crates/gpui/`, read for their manifests

Zed at `424843ec7fd80495be12ed3d7daaa4f4dbc4dacf`:

- [`Cargo.toml` L504-L515](https://github.com/zed-industries/zed/blob/424843ec7fd80495be12ed3d7daaa4f4dbc4dacf/Cargo.toml#L504-L515)
- [`tooling/xtask/src/tasks/gpui.rs`](https://github.com/zed-industries/zed/blob/424843ec7fd80495be12ed3d7daaa4f4dbc4dacf/tooling/xtask/src/tasks/gpui.rs)
- The list of files at that revision, read with `git ls-tree`

gpui-ce at `7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db`, under
`https://github.com/gpui-ce/gpui-ce/blob/7b7813b15e17ecb1ab5a83ba68b87697f5f8d3db/`:

- Root: `README.md`, `CHANGELOG.md`, `MAINTENANCE.md`, `AI_POLICY.md`, `LICENSE.md`, `Cargo.toml`
- `crates/gpui/`: `Cargo.toml`, `src/scene.rs`
- `crates/gpui_ce_parley/`: `Cargo.toml`, `src/lib.rs`, `src/text_system.rs`
- `crates/gpui_render/`: `Cargo.toml`, `build.rs`, `src/gpui_render.rs`, `src/shaders/mod.rs`
- `crates/gpui_wgpu/Cargo.toml`
- `crates/gpui_macos/`: `Cargo.toml`, `src/wgpu_renderer.rs`
- [`https://api.github.com/repos/gpui-ce/gpui-ce`](https://api.github.com/repos/gpui-ce/gpui-ce)
- [`https://crates.io/api/v1/crates/gpui-ce`](https://crates.io/api/v1/crates/gpui-ce), [`https://crates.io/api/v1/crates/gpui-ce/owners`](https://crates.io/api/v1/crates/gpui-ce/owners), and the same API for every crate named under `## Facts` and `## gpui-ce against upstream GPUI`
- The published `gpui-ce` 0.3.0 crate archive from `https://static.crates.io/crates/gpui-ce/`, read for its manifest
