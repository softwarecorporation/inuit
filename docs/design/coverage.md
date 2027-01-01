# Inuit screen coverage

**Both references support [Direct3D](#B3), which Inuit lacks.** [GPUI `a923622`](https://github.com/zed-industries/gpui/tree/a923622dad256b17ee2b95f64d7d847f510754cd) also establishes [custom elements](#D14) and [OpenGL or GLES](#B4). [Rune `2e1b499`](https://github.com/anomalyco/rune/tree/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac) [reuses painted tiles during scroll](#D18). Inuit reuses visible bands only in its opt-in software cache. A partial match or an unanswered question cannot establish parity.

**Speed and memory remain open.** The [320-row trace](../benchmarks/renderers.md#repeat-the-320-row-trace) includes the shared input and Inuit's Metal program. The reference programs remain external. GPUI **0.2.2** differs from the source revision above and [text weight differs](../benchmarks/renderers.md#where-the-pictures-differ). For [T3](#T3), reproduce the reference builds and compare pixels and events before timing. On the same device alternate release runs, report cold, unchanged, edited and scrolled frames separately (median and p95 CPU, GPU and display latency), and record peak and settled process memory, GPU allocations and binary sizes. A smaller draw record alone cannot establish a smaller working set.

| Renderer or study subject | Supported | Partial | Missing | Unknown |
|---|---:|---:|---:|---:|
| Inuit | 101 | 40 | 1 | 0 |
| [Rune](../research/rune.md?plain=1#L1) | 42 | 61 | 5 | 34 |
| [Masonry](../research/masonry.md?plain=1#L3) | 15 | 10 | 2 | 115 |
| [GPUI](../research/gpui.md?plain=1#L3) | 33 | 55 | 9 | 45 |
| [gpui-ce](../research/gpui.md?plain=1#L208) | 5 | 4 | 0 | 133 |
| [Fabric](../research/fabric.md?plain=1#L3) | 8 | 6 | 5 | 123 |
| [Halcyon](../research/halcyon.md?plain=1#L5) | 16 | 9 | 5 | 112 |
| [Native UI](../research/vercel-native.md?plain=1#L3) | 18 | 27 | 3 | 94 |
| [Vercel ui](../research/vercel-ui.md?plain=1#L3) | 1 | 4 | 9 | 128 |
| [Clay](../research/clay.md?plain=1#L3) | 2 | 9 | 6 | 125 |
| [Ghostty](../research/ghostty.md?plain=1#L3) | 7 | 2 | 3 | 130 |
| [Slint](../research/supporting-crates-toolkits.md?plain=1#L280) | 14 | 7 | 0 | 121 |
| [Iced](../research/supporting-crates-toolkits.md?plain=1#L357) | 8 | 1 | 1 | 132 |
| [Makepad](../research/supporting-crates-toolkits.md?plain=1#L431) | 14 | 0 | 3 | 125 |
| [Xilem](../research/supporting-crates-toolkits.md?plain=1#L5) | 0 | 2 | 0 | 140 |
| [Skia](../research/skia.md?plain=1#L3) | 16 | 2 | 8 | 116 |
| [Impeller](../research/impeller.md?plain=1#L4) | 9 | 7 | 10 | 116 |
| [Rive Renderer](../research/rive-renderer.md?plain=1#L3) | 9 | 2 | 6 | 125 |
| [WebRender](../research/webrender.md?plain=1#L3) | 15 | 1 | 4 | 122 |
| [Vello compute](../research/supporting-crates-drawing.md?plain=1#L92) | 4 | 1 | 2 | 135 |
| [Vello strips](../research/vello-sparse-strips.md?plain=1#L3) | 9 | 3 | 6 | 124 |
| [tiny-skia](../research/supporting-crates-drawing.md?plain=1#L302) | 4 | 2 | 6 | 130 |
| [Slug](../research/slug.md?plain=1#L3) | 7 | 1 | 4 | 130 |
| [wgpu](../research/supporting-crates-drawing.md?plain=1#L7) | 4 | 0 | 3 | 135 |
| [AccessKit](../research/supporting-crates-drawing.md?plain=1#L376) | 3 | 0 | 1 | 138 |
| [Taffy](../research/supporting-crates-toolkits.md?plain=1#L64) | 3 | 1 | 3 | 135 |
| [Parley](../research/supporting-crates-toolkits.md?plain=1#L146) | 4 | 1 | 1 | 136 |
| [Fontique](../research/supporting-crates-toolkits.md?plain=1#L216) | 0 | 1 | 2 | 139 |
| [HarfBuzz](../research/text-input.md?plain=1#L36) | 1 | 0 | 0 | 141 |
| [HarfRust](../research/supporting-crates-toolkits.md?plain=1#L180) | 1 | 0 | 0 | 141 |
| [Core Text](../research/text-input.md?plain=1#L58) | 3 | 0 | 0 | 139 |
| [DirectWrite](../research/windows-graphics.md?plain=1#L176) | 2 | 1 | 0 | 139 |
| [FreeType](../research/ghostty.md?plain=1#L21) | 1 | 0 | 0 | 141 |
| [cosmic-text](../research/gpui.md?plain=1#L120) | 2 | 0 | 0 | 140 |
| [Swash](../research/gpui.md?plain=1#L120) | 1 | 0 | 0 | 141 |
| [rustybuzz](../research/halcyon.md?plain=1#L28) | 1 | 0 | 0 | 141 |
| [Yoga](../research/fabric.md?plain=1#L48) | 1 | 1 | 0 | 140 |
| [Core Animation](../research/core-animation.md?plain=1#L3) | 8 | 2 | 4 | 128 |
| [Scenic / Flatland](../research/fuchsia-flatland.md?plain=1#L3) | 6 | 1 | 5 | 130 |
| [Chromium cc / Viz](../research/chromium-viz.md?plain=1#L3) | 9 | 3 | 3 | 127 |
| [Smithay](../research/linux-drm-compositors.md?plain=1#L5) | 2 | 0 | 3 | 137 |
| [wlroots](../research/linux-drm-compositors.md?plain=1#L5) | 1 | 0 | 3 | 138 |
| [DRM / KMS](../research/linux-drm-compositors.md?plain=1#L75) | 2 | 0 | 3 | 137 |
| [Wayland](../research/presentation.md?plain=1#L49) | 3 | 0 | 0 | 139 |
| [X11](../research/presentation.md?plain=1#L66) | 1 | 2 | 0 | 139 |
| [Android / SurfaceFlinger](../research/android-graphics.md?plain=1#L12) | 5 | 4 | 0 | 133 |
| [Windows / DXGI](../research/windows-graphics.md?plain=1#L16) | 9 | 1 | 0 | 132 |
| [Embedded GPU stack](../research/embedded-gpus.md?plain=1#L17) | 2 | 2 | 0 | 138 |
| [LVGL](../research/embedded-gpus.md?plain=1#L169) | 2 | 6 | 0 | 134 |
| [embedded-graphics](../research/guest-memory.md?plain=1#L44) | 2 | 2 | 0 | 138 |
| [U8g2](../research/guest-memory.md?plain=1#L50) | 1 | 1 | 0 | 140 |
| [Crepuscularity](../research/rune.md?plain=1#L247) | 5 | 3 | 0 | 134 |
| [FemtoVG](../research/supporting-crates-toolkits.md?plain=1#L310) | 4 | 0 | 0 | 138 |
| [SWGL](../research/webrender.md?plain=1#L195) | 2 | 0 | 0 | 140 |
| [TextKit](../research/fabric.md?plain=1#L68) | 1 | 0 | 0 | 141 |
| [Android TextLayout](../research/fabric.md?plain=1#L69) | 1 | 0 | 0 | 141 |
| [Fantom](../research/fabric.md?plain=1#L142) | 1 | 2 | 0 | 139 |
| [DirectComposition](../research/windows-graphics.md?plain=1#L150) | 0 | 2 | 0 | 140 |

Each column covers 142 capabilities. [Build order](#build-order) follows the tables.

**Read across one capability, not down the totals as a ranking.** The [studies](../research/README.md?plain=1#L7) ask different questions. A font library and a window system have little overlap. Each group starts with all its rows. Further tables repeat Inuit beside more references and omit rows where every other cell would be **?**. Count each row ID once per column.

### What the pinned sources establish

**Scroll reuse is a separate gap from damage repaint.** Rune checks that every visible tile is resident before skipping paint. Its [scroll test](#D18) preserves the cache signature at (−12, −250) pixels and changes it at (−12, −250.5). Compare those positions against full redraws and count repainted tiles. GPUI's [layout cache](#L9) and [Metal clear](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/metal_renderer.rs#L1320-L1331) do not settle whether other paths reuse painted tiles or repair damage. Both cells stay unknown.

| Boundary | What the evidence permits |
|---|---|
| GPUI scene | [Grayscale](#D11) is a filter. [Sprite transforms](#D13) do not transform groups. The [primitive list](#D15) has no user shader or depth-tested object. [Opaque quad depth](#D19) can reject fragments, but GPUI still submits the quads. A sprite's [own corners](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L1201-L1210) do not round the rectangular [descendant mask](#L8). |
| GPUI timing | [Springs](#N3) and [timed animations](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/animation.rs#L477-L492) use the executor clock during layout. [Presented](#W12) means submitted. The [profiler](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L4121-L4137) times the draw call, not scanout. |
| Rune graphics | [Perspective on a card](#D16) establishes a projected plane only. [Occlusion](#D19) skips covered draws. The [backend exports](#B4) select Vulkan on Linux and Android, where the [adapter rejects a GL-only mask](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-gpu/src/vulkan/exports/mod.rs#L105-L120). A [GL selection constant](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-gpu/src/backend.rs#L109-L124) supplies no GL painter. |
| Input and accessibility | GPUI can [intercept keys](#I5); Rune tests recording and rejecting chords. Rune's [secure editor](#I11) maps `hé🙂` to three bullets, whereas Inuit's example counts UTF-16 units. An [inert parent](#I12) and an individually disabled link do not prove inherited disabled state. Neither framework's row keys alone prove [same-name replacement safety](#A5). |
| Native hosts | GPUI creates its own panel and Rune accepts an Apple layer. Neither [W2](#W2) example demonstrates attaching to an existing AppKit panel. GPUI uses [Apple system fonts](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_apple/src/text_system.rs#L440-L448). For [W15](#W15), GPUI sets the deployment target only; Rune selects the language at runtime. Rune's [rotation test](#W16) checks the viewport, not tap coordinates. [Reattaching a new window](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/platform/embed/android.rs#L355-L374) does not test [replacing the screen on the same window](#W14). |

For the format rows, P credits only the linked behavior. For example, the [GPUI text area](#F11) handles Enter, [Rune's link builder](#F15) accepts content and both [host native children](#F17). None demonstrates reading those Crepus tags. Keep exact fixtures, guest ABI calls, template evaluation, React input and Inauguration comparisons unknown without evidence at those boundaries. A platform missing from a renderer does not turn every untested fixture for that platform into a separate failure.

### Phone and layout coverage

**Through `44ee508`.** Templates [accept quoted bindings](#F46), and a loop can [call `line.is_empty()`](#F47). [Line spacing](#F48), [ellipsis](#F49), [gaps](#L13) and [column scroll limits](#L14) now affect the picture. [Android landscape](#W16) has emulator evidence only. Replacing a screen on the same view has a [separate test](#W14).

The [host](#L10) and [guest](../../crates/inuit-abi/src/lib.rs#L804-L832) handle a 10,000-glyph label. The guest test checks 10,001 records, export, cached rendering and a short buffer. Separate tests compare [nested scratch use](#L12) and [paragraph wrapping at three widths](#L11). [Scene export](#W17) reports warnings. [Field editing](#T4), [colours](#T5) and [scratch storage](#T6) already have Inauguration implementations at this revision.

On main, [placeholder colour](#F50) and [disabled ancestors](#I12) reach the screen. The guest [rejects infinite dimensions before parsing](#W18), and [`inuit_key`](#I13) handles [shortcuts, capture and editing](../../crates/inuit-abi/tests/keys.rs#L108-L185). The [Inauguration sources](../../inaug/) include [shrink](../../inaug/layout/shrink.in) and [springs](../../inaug/animation/spring.in). [Layout can still call Rust](../../crates/inuit-layout/src/lib.rs#L453-L465). A passing fallback test does not prove that the Inauguration implementation ran.

**A list position cannot identify a control.** [A5](#A5): [Loop paths include positions](#F19). A [reader action](phones.md#what-a-screen-reader-reads) follows a unique item key across a reorder and retires on replacement. If keys are missing or ambiguous, a data change retires the action. [L15](#L15) has a separate regression case: at 108 points the sibling shrinks while the label keeps its width unless clamped. [Crepus defaults to shrink](../../crates/inuit-core/src/lower.rs#L1857-L1861); bare View IR opts in. The exact GPUI and Rune row remains unknown.

### Reproduce the comparison

From the repository root run `python3 scripts/check_coverage.py`. Add `--gpui /path/to/gpui --rune /path/to/rune` with clean checkouts at the linked commits to check revision IDs and upstream source ranges. The script checks totals, repeated Inuit cells, local cell files and line bounds, and that each partial or missing Inuit row appears once in the [priority list](#build-order). It does not judge what the cited code does.

The following Linux run passed 41 tests at `8502411`, including [shadow edges](../../crates/inuit-soft/tests/edges.rs#L180-L204), [guest scene replay](#D5), [weighted shrink](#F44) and [narrow text](#L15). This ran host tests, including the ABI tests, without a guest boot, an Inauguration compiler, upstream builds or GPU/device trials.

```sh
cargo test --locked -p inuit-layout --test shrink -p inuit --test paths \
  --test audit_immediate_rows --test loop_paragraph --test about_licence \
  -p inuit-soft --test edges -p inuit-abi --test scene
```

### Reading the matrix

| Mark | Evidence required |
|---|---|
| S | The named operation exists at the stated boundary. Source or a test shows how. Only the tests listed above ran for this audit. |
| P | A useful subset, analogous construct in another grammar, limited backend, or incomplete platform validation. Parentheses in row labels describe **Inuit** only. |
| M | The implementation rejects or omits the operation, or the study explicitly puts it outside this layer. A proposal earns no credit. |
| ? | The linked study does not establish the result, including when it describes only a dependency, not how this subject uses it. An omitted continuation cell has this same meaning. |

The links on **S**, **P** and **M** open source or study passages. Read negative evidence against the closed lists of [scene operations](../../crates/inuit-scene/src/lib.rs#L39-L58), [node kinds](../../crates/inuit-core/src/tree.rs#L27-L49), [platform modules](../../crates/inuit-gpu/src/lib.rs#L13-L32) and [file inputs](../../crates/inuit/src/main.rs#L103-L113). The [earlier audit](audit-before-the-move.md?plain=1#L5) concerns faults within those operations. S does not promise a fault-free implementation.

The [waveform](../../crates/inuit-abi/tests/guest/d14/probe.rs) uses [public registration](inauguration.md#custom-path-controls) for a measured path control with button semantics and host-independent replay ([D14](#D14)). [Desktop GLES](linux-display.md#desktop-gles) is opt-in on x86-64 GNU/Linux. The [Mesa tests](linux-display.md#offline-gles-check) do not establish support on a GLES-only board ([B4](#B4)).

* [D7](#D7) covers both decoders: see also [Rune JPEG](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-image/src/decode/jpeg.rs#L197) and [GPUI default features](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/Cargo.toml#L23-L29). [D12](#D12) distinguishes inherited alpha from blending a flattened group once. Rune's shape canvas does not establish the full [D14](#D14) element contract.
* [I8](#I8): GPUI's [example editor](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/input.rs#L70-L113) uses grapheme boundaries. Rune can backspace one combining mark while preserving emoji sequences. [N3](#N3): Rune passes both sample and target times; this alone cannot establish that motion advances to the target. [W12](#W12) credits the [feedback API](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-present/src/frame.rs#L127-L136), without claiming every platform confirms scanout.
* [B5](#B5): GPUI can consider CPU adapters through wgpu but [still needs a graphics API](../research/gpui.md?plain=1#L195). A Rust builder in F1–F50 earns at most P for analogous behavior. A [manual React port](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/REACT.md#L1-L12) establishes neither a JSX reader nor its absence. Keep [R1](#R1)–[R5](#R5) unknown for both until a source input boundary is verified.

Columns cover the [comparison subjects](comparison.md?plain=1#L8), separate forks, and additional drawing, text, layout and display systems the studies examine. Related platform APIs share a column. Incidental mentions, dependencies listed only for licensing, and users of a library are not independent comparisons. The studies pin different revisions. For example, use the [Iced source study](../research/supporting-crates-toolkits.md?plain=1#L389) for its processor fallback and distinguish [Vello compute from strips](../research/vello-sparse-strips.md?plain=1#L3).

**What reaches a person.** [Fabric](../research/fabric.md?plain=1#L24) mounts views. [Clay](../research/clay.md?plain=1#L37) emits commands. Neither earns a processor painter for that. [Masonry](../research/masonry.md?plain=1#L63) has one in tests. [Rune](../research/rune.md?plain=1#L64) has one for windows but refuses blur there. For W9, `no_std` with an allocator or just one freestanding stage earns at most P. The target is [a guest supplied with storage and no allocator](architecture.md?plain=1#L208).

**Where the format stops.** The [pins](../../Cargo.toml#L15-L18) are Core 0.6.1 and Native 0.7.0. F1–F50 cover the constructs visible at the [parser boundary](../../crates/inuit-crepus/src/inuit.rs#L70-L96) and the [style reader](../../crates/inuit-core/src/lower.rs#L1909-L2112). R1–R5 describe the input contract to test. No complete upstream utility catalog, React importer specification or JSX picture suite was established in this checkout. An unlisted class, dynamic class expression, directive, event modifier or React API has unknown compatibility. The [public `lower` helper](../../crates/inuit-crepus/src/lib.rs#L50-L62) evaluates a Native template with context. The [screen command](../../crates/inuit/src/main.rs#L104-L113) instead keeps expressions for the core. Results from one path do not prove the other.

* F13 covers `span text p label caption h1 h2 h3 h4 h5 h6 strong b em i u s small mark code q abbr cite sub sup kbd a`. On hosts an [anchor inside a paragraph](../../examples/inline/links.inui) shares the paragraph's layout. [Link tests](../../crates/inuit/tests/links.rs) cover taps on each wrapped line, adjacent anchors, keyboard focus and screen reader activation. The host emits an event and leaves navigation to the program. The [reader](../../crates/inuit-core/src/lower.rs#L720-L732) also knows the IR kinds `stack` and `listItem`. Unknown kinds fail by name.
* For F9, compare [`src`, `bind:src` and `:src`](../../crates/inuit-crepus/src/inuit.rs#L173-L188) with [fill, contain and cover](../../crates/inuit-scene/src/lib.rs#L73-L99). [F11](#F11) wraps at the [inner width of the field](../../crates/inuit-layout/src/lib.rs#L677-L683). Before `0e4e5cd`, [F12](#F12) set the secure flag but the field drew clear text. [I11](#I11) now draws [one bullet per UTF-16 unit and maps the caret and selection into the bullets](../../crates/inuit-core/src/lower.rs#L999-L1024). This covers display only. F25's [change line](../../crates/inuit/src/fields.rs#L440-L441) reports the value, key and path.
* F20–F31 distinguish [missing values](../../crates/inuit-core/src/lower.rs#L1355-L1360), [indexed paths](../../crates/inuit-core/src/lower.rs#L1515-L1546), [scoped methods](../../crates/inuit-core/src/lower.rs#L1376-L1411) and [refused calls](../../crates/inuit-core/src/lower.rs#L1412). [Form and semantic metadata](abi.md#reading-accessibility-records-on-a-phone-or-in-a-guest) reaches readers through View IR. Native 0.7 supplies `ariaLabel`, `htmlFor`, `required` and form attributes. `role` and `invalid` are Inuit IR extensions.
* F32–F45 and F48–F50 describe resolved classes. The [style reader](../../crates/inuit-core/src/lower.rs#L1909-L2112) reads line limits and spacing. [Button content](../../crates/inuit-core/src/lower.rs#L1040-L1042) keeps its own gap. A [rounded fill](../../crates/inuit-scene/src/lib.rs#L184-L212) does not round its children’s clip.
* Parsing [Crepus JSX](logic.md?plain=1#L19) does not mount React. [Fabric](../research/fabric.md?plain=1#L99) receives React operations, not source files. Its [props and children](../research/fabric.md?plain=1#L78) do not establish every JSX spelling. [Native UI](../research/vercel-native.md?plain=1#L141) has its own XML-like grammar. A [WebView](../research/vercel-native.md?plain=1#L10) or a [DOM adapter](../research/vercel-ui.md?plain=1#L14) is not a React renderer input.
* [Phone trials](phones.md?plain=1#L326) cover Catalyst and a software Android emulator. [Android font selection](../../crates/inuit-android/src/capi.rs#L132-L166) complements the iOS link in W13. B2 measures drawing, W5–W7 measure display. [Guest export parity](../../crates/inuit-abi/tests/scene.rs#L137) does not prove [Space compositor integration](architecture.md?plain=1#L452-L458).

## Drawing

**Box borders ([D2](#D2)).** [Pixel tests](../../crates/inuit/tests/borders.rs) check that `border-dashed` leaves the fill visible in gaps and keeps its phase when clipped. [Guest tests](../../crates/inuit-abi/tests/selection_qemu.rs) compare square, rounded and rotated borders with the host. This covers box borders, not dashed vector paths.

**Paths and strokes ([D3](#D3)).** [Templates](../../crates/inuit/tests/image_href.rs) select nonzero or even-odd fills and centered strokes with round caps and joins at 1×, 1.5× and 2×. [Scene export and replay](../../crates/inuit-abi/tests/scene.rs) preserve the mask. The [guest test](../../crates/inuit-abi/tests/inauguration-path-guest.rs) compares mask bytes, limits and rendered output with the Rust reference.

**Gradients and shadows ([D4](#D4), [D5](#D5)).** The [parity scene](../../crates/inuit-gpu/tests/parity.rs#L316-L360) stacks eight translucent draws at 1× and 2×. It compares linear and radial fills, hard and blurred shadows, solid fills, rounded borders, images and masks. The [software test](../../crates/inuit-soft/tests/edges.rs#L161-L169) checks a fractional rounded box with translucent radial stops. At pixel (32, 28), alpha falls just below 16.5 and must round to 16 before blending.

**Colour glyphs ([D21](#D21)).** The [host atlas](../../crates/inuit-text/src/atlas.rs#L230-L240) caches COLR layers, CBDT PNG or BGRA, plain or gzip SVG and `sbix` PNG or JPEG on first use. [Four test fonts](../../crates/inuit/tests/colour.rs) compare the colours, baseline and advance on software and Metal. [Android's Noto Color Emoji](../../crates/inuit/tests/android_emoji.rs) uses COLR v1 with transformed outlines and radial gradients. The atlas also reads linear gradients and [bounded SourceIn groups over solid backdrops](../../crates/inuit-text/tests/colour.rs). Nested glyph clips, sweep gradients, other composites, palettes beyond zero, SVG outside [Inuit's subset](../screens.md#pictures), TIFF and PDF strikes are not supported.

The macOS host [tries Apple Color Emoji once](../../crates/inuit/src/lib.rs#L3777-L3793), when it first measures a character in the candidate symbol ranges that no supplied face covers. Even a symbol missing from Apple’s font can trigger that read. [Screens covered by the supplied fonts skip it](../../crates/inuit/src/lib.rs#L3777-L3793). In the Mac measurement, the four system fallbacks still totalled 26.7 MB. The first frame with 🌊 took 28.8 ms, including the 192 MB font read. Partial marks for other renderers establish colour glyph drawing, not support for every table format.

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="D1"></a>D1 · Solid fill, including rounded boxes | [S](../../crates/inuit-soft/src/lib.rs#L616-L653) | [S](../research/rune.md?plain=1#L58) | [S](../research/masonry.md?plain=1#L24) | [S](../research/gpui.md?plain=1#L41) | ? | ? | [S](../research/halcyon.md?plain=1#L126) | [S](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="D2"></a>D2 · Border on a filled box | [S](../../crates/inuit-scene/src/lib.rs#L202) | [S](../research/rune.md?plain=1#L58) | [S](../research/masonry.md?plain=1#L24) | [S](../research/gpui.md?plain=1#L41) | ? | ? | [S](../research/halcyon.md?plain=1#L126) | [S](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="D3"></a>D3 · Author-defined vector paths and strokes | [S](inauguration.md#path-masks) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-vector/src/item.rs#L123-L213) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/path.rs#L127-L146) | ? | ? | [P](../research/halcyon.md?plain=1#L162) | [S](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="D4"></a>D4 · Gradient paint | [S](../../crates/inuit-gpu/tests/parity.rs#L204) | [S](../research/rune.md?plain=1#L58) | ? | [S](../research/gpui.md?plain=1#L72) | ? | ? | [S](../research/halcyon.md?plain=1#L139) | ? | ? |
| <a id="D5"></a>D5 · Shadows | [S](../../crates/inuit-abi/tests/scene.rs#L478) | [S](../research/rune.md?plain=1#L58) | [S](../research/masonry.md?plain=1#L24) | [S](../research/gpui.md?plain=1#L74) | ? | ? | [S](../research/halcyon.md?plain=1#L139) | [S](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="D6"></a>D6 · Bitmap pictures | [S](../../crates/inuit-scene/src/lib.rs#L214) | [S](../research/rune.md?plain=1#L58) | ? | [S](../research/gpui.md?plain=1#L77) | ? | ? | [S](../research/halcyon.md?plain=1#L126) | [S](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="D7"></a>D7 · PNG and JPEG decoding (Adam7, packed and 16-bit PNG) | [S](../../crates/inuit-image/src/png.rs#L31-L37) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-image/src/decode/png.rs#L234-L250) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/assets/image_adapter.rs#L99-L138) | ? | ? | ? | ? | ? |
| <a id="D8"></a>D8 · Glyph rasterization | [S](../../crates/inuit-text/src/lib.rs#L806) | [S](../research/rune.md?plain=1#L76) | [S](../research/masonry.md?plain=1#L112) | [S](../research/gpui.md?plain=1#L119) | ? | ? | [S](../research/halcyon.md?plain=1#L28) | [S](../research/vercel-native.md?plain=1#L84) | ? |
| <a id="D9"></a>D9 · Script shaping (HarfRust on hosts; Space needs caller-owned shaping memory for joined Arabic) | [P](../../crates/inuit-text/src/shaping.rs#L86) | [S](../research/rune.md?plain=1#L76) | [S](../research/masonry.md?plain=1#L87) | [S](../research/gpui.md?plain=1#L119) | [S](../research/gpui.md?plain=1#L208) | ? | [S](../research/halcyon.md?plain=1#L28) | [M](../research/vercel-native.md?plain=1#L86) | [M](../research/vercel-ui.md?plain=1#L54) |
| <a id="D10"></a>D10 · Fallback faces before wrapping on a host | [S](../../crates/inuit/tests/fonts.rs#L75) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-text/src/core_text_tests.rs#L236-L267) | [P](../research/masonry.md?plain=1#L87) | [P](../research/gpui.md?plain=1#L121) | ? | ? | ? | ? | ? |
| <a id="D21"></a>D21 · Colour glyphs (COLR v0, CBDT, SVG, `sbix`) | [P](../../crates/inuit-text/tests/colour.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/render/image_tests.rs#L65-L92) | ? | [P](../research/gpui.md?plain=1#L87-L90) | ? | ? | ? | ? | ? |
| <a id="D11"></a>D11 · Image filters such as blur | [P](../../crates/inuit-soft/tests/blur.rs) | [P](../research/rune.md?plain=1#L67) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/img.rs#L39-L51) | [S](../research/gpui.md?plain=1#L210) | ? | ? | [S](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="D12"></a>D12 · Group opacity | [S](../../crates/inuit-soft/tests/groups.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/render/spatial_node_tests.rs#L801-L835) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L4814-L4825) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="D13"></a>D13 · Group transform beyond layout translation | [S](../../crates/inuit/tests/transforms.rs) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/web_image_tests.rs#L120-L155) | [S](../research/masonry.md?plain=1#L31) | [M](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L702-L714) | ? | ? | ? | [S](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="D14"></a>D14 · Custom drawable element type | [S](../../crates/inuit-scene/src/control.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el.rs#L529-L545) | [S](../research/masonry.md?plain=1#L24) | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L53-L122) | ? | ? | [S](../research/halcyon.md?plain=1#L258) | ? | ? |
| <a id="D15"></a>D15 · User shader per element | [P](architecture.md#bounded-effects) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el/shader.rs#L510-L529) | ? | [M](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L660-L685) | ? | ? | [P](../research/halcyon.md?plain=1#L168) | ? | ? |
| <a id="D16"></a>D16 · 3D object geometry and depth | [S](architecture.md#perspective-inside-one-box) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/paint/build/perspective_3d_tests.rs#L133-L171) | ? | [M](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L660-L685) | ? | ? | [P](../research/halcyon.md?plain=1#L171) | ? | ? |
| <a id="D17"></a>D17 · Damage repaint (processor and retained Metal texture) | [P](../../crates/inuit-gpu/src/metal.rs#L242-L263) | [S](../research/rune.md?plain=1#L71) | [M](../research/masonry.md?plain=1#L70) | ? | ? | ? | ? | ? | ? |
| <a id="D18"></a>D18 · Reuse painted tiles while scrolling | [P](../../crates/inuit-soft/tests/scroll.rs) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/render/layers/tiles_tests.rs#L393-L514) | ? | ? | ? | ? | ? | ? | ? |
| <a id="D19"></a>D19 · Cull fully occluded draws (opaque covers, conservative at edges) | [P](../../crates/inuit-scene/tests/hidden.rs#L117-L123) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/render/upload/occlude_tests.rs#L92-L134) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/src/metal_renderer.rs#L887-L919) | ? | ? | ? | ? | ? |
| <a id="D20"></a>D20 · SVG pictures (shapes, groups, transforms and gradients) | [P](../../crates/inuit-image/src/svg/mod.rs#L105) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-image/src/svg.rs#L321-L350) | [S](../research/masonry.md?plain=1#L81) | [P](../research/gpui.md?plain=1#L94) | ? | ? | ? | ? | ? |

| Capability | Inuit | Clay | Ghostty | Slint | Iced | Makepad | Xilem |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [D1](#D1) · Solid fill, including rounded boxes | [S](../../crates/inuit-soft/src/lib.rs#L616-L653) | [P](../research/clay.md?plain=1#L40) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L309) | [P](../research/supporting-crates-toolkits.md?plain=1#L389) | ? | ? |
| [D2](#D2) · Border on a filled box | [S](../../crates/inuit-scene/src/lib.rs#L202) | [P](../research/clay.md?plain=1#L40) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L309) | ? | ? | ? |
| [D3](#D3) · Author-defined vector paths and strokes | [S](inauguration.md#path-masks) | ? | ? | [P](../research/supporting-crates-toolkits.md?plain=1#L309) | ? | ? | ? |
| [D5](#D5) · Shadows | [S](../../crates/inuit-abi/tests/scene.rs#L478) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L309) | ? | ? | ? |
| [D6](#D6) · Bitmap pictures | [S](../../crates/inuit-scene/src/lib.rs#L214) | [P](../research/clay.md?plain=1#L40) | [S](../research/ghostty.md?plain=1#L56) | [S](../research/supporting-crates-toolkits.md?plain=1#L309) | [S](../research/supporting-crates-toolkits.md?plain=1#L389) | ? | ? |
| [D8](#D8) · Glyph rasterization | [S](../../crates/inuit-text/src/lib.rs#L806) | ? | [S](../research/ghostty.md?plain=1#L105) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L400) | [S](../research/supporting-crates-toolkits.md?plain=1#L467) | ? |
| [D21](#D21) · Colour glyphs (COLR v0, CBDT, SVG, `sbix`) | [P](../../crates/inuit-text/tests/colour.rs) | ? | [P](../research/ghostty.md?plain=1#L112-L113) | ? | ? | ? | ? |
| [D9](#D9) · Script shaping (HarfRust on hosts; Space needs caller-owned shaping memory for joined Arabic) | [P](../../crates/inuit-text/src/shaping.rs#L86) | [M](../research/clay.md?plain=1#L33) | [S](../research/ghostty.md?plain=1#L136) | [S](../research/supporting-crates-toolkits.md?plain=1#L318) | [S](../research/supporting-crates-toolkits.md?plain=1#L400) | [S](../research/supporting-crates-toolkits.md?plain=1#L467) | [P](../research/supporting-crates-toolkits.md?plain=1#L31) |
| [D13](#D13) · Group transform beyond layout translation | [S](../../crates/inuit/tests/transforms.rs) | ? | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L389) | ? | ? |
| [D14](#D14) · Custom drawable element type | [S](../../crates/inuit-scene/src/control.rs) | [P](../research/clay.md?plain=1#L40) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L378) | [S](../research/supporting-crates-toolkits.md?plain=1#L448) | ? |
| [D15](#D15) · User shader per element | [P](architecture.md#bounded-effects) | ? | [M](../research/ghostty.md?plain=1#L60) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L456) | ? |

| Capability | Inuit | Skia | Impeller | Rive Renderer | WebRender | Vello compute | Vello strips | tiny-skia | Slug |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [D2](#D2) · Border on a filled box | [S](../../crates/inuit-scene/src/lib.rs#L202) | ? | ? | ? | [S](../research/supporting-crates-drawing.md?plain=1#L209) | ? | ? | ? | ? |
| [D3](#D3) · Author-defined vector paths and strokes | [S](inauguration.md#path-masks) | [S](../research/skia.md?plain=1#L113) | [S](../research/impeller.md?plain=1#L94) | [S](../research/rive-renderer.md?plain=1#L45) | ? | [S](../research/vello-sparse-strips.md?plain=1#L83) | [S](../research/vello-sparse-strips.md?plain=1#L83) | [S](../research/supporting-crates-drawing.md?plain=1#L317) | ? |
| [D4](#D4) · Gradient paint | [S](../../crates/inuit-gpu/tests/parity.rs#L204) | ? | [S](../research/impeller.md?plain=1#L49) | [S](../research/rive-renderer.md?plain=1#L132) | [S](../research/supporting-crates-drawing.md?plain=1#L209) | [S](../research/supporting-crates-drawing.md?plain=1#L114) | [S](../research/vello-sparse-strips.md?plain=1#L77) | [S](../research/supporting-crates-drawing.md?plain=1#L338) | ? |
| [D5](#D5) · Shadows | [S](../../crates/inuit-abi/tests/scene.rs#L478) | ? | ? | ? | [S](../research/supporting-crates-drawing.md?plain=1#L209) | ? | ? | ? | [P](../research/slug.md?plain=1#L115) |
| [D6](#D6) · Bitmap pictures | [S](../../crates/inuit-scene/src/lib.rs#L214) | [S](../research/skia.md?plain=1#L3) | ? | [S](../research/rive-renderer.md?plain=1#L129) | [S](../research/supporting-crates-drawing.md?plain=1#L209) | [S](../research/supporting-crates-drawing.md?plain=1#L114) | [S](../research/vello-sparse-strips.md?plain=1#L77) | [S](../research/supporting-crates-drawing.md?plain=1#L317) | ? |
| [D7](#D7) · PNG and JPEG decoding (Adam7, packed and 16-bit PNG) | [S](../../crates/inuit-image/src/png.rs#L31-L37) | [S](../research/skia.md?plain=1#L52) | ? | ? | ? | ? | ? | ? | ? |
| [D8](#D8) · Glyph rasterization | [S](../../crates/inuit-text/src/lib.rs#L806) | [S](../research/skia.md?plain=1#L164) | [S](../research/impeller.md?plain=1#L172) | [S](../research/rive-renderer.md?plain=1#L159) | [S](../research/supporting-crates-drawing.md?plain=1#L265) | [S](../research/supporting-crates-drawing.md?plain=1#L149) | [S](../research/vello-sparse-strips.md?plain=1#L105) | [M](../research/supporting-crates-drawing.md?plain=1#L339) | [S](../research/slug.md?plain=1#L38) |
| [D21](#D21) · Colour glyphs (COLR v0, CBDT, SVG, `sbix`) | [P](../../crates/inuit-text/tests/colour.rs) | ? | [P](../research/impeller.md?plain=1#L172-L175) | [P](../research/rive-renderer.md?plain=1#L161-L162) | ? | ? | ? | ? | ? |
| [D9](#D9) · Script shaping (HarfRust on hosts; Space needs caller-owned shaping memory for joined Arabic) | [P](../../crates/inuit-text/src/shaping.rs#L86) | [S](../research/skia.md?plain=1#L164) | [M](../research/impeller.md?plain=1#L165) | [M](../research/rive-renderer.md?plain=1#L165) | [M](../research/supporting-crates-drawing.md?plain=1#L261) | [M](../research/supporting-crates-drawing.md?plain=1#L157) | [M](../research/vello-sparse-strips.md?plain=1#L20) | [M](../research/supporting-crates-drawing.md?plain=1#L339) | [S](../research/slug.md?plain=1#L98) |
| [D11](#D11) · Image filters such as blur | [P](../../crates/inuit-soft/tests/blur.rs) | [S](../research/skia.md?plain=1#L109) | [S](../research/impeller.md?plain=1#L126) | ? | [S](../research/supporting-crates-drawing.md?plain=1#L209) | [P](../research/supporting-crates-drawing.md?plain=1#L114) | [P](../research/vello-sparse-strips.md?plain=1#L152) | ? | ? |
| [D12](#D12) · Group opacity | [S](../../crates/inuit-soft/tests/groups.rs) | [S](../research/skia.md?plain=1#L101) | [S](../research/impeller.md?plain=1#L126) | ? | ? | ? | [S](../research/vello-sparse-strips.md?plain=1#L77) | ? | ? |
| [D13](#D13) · Group transform beyond layout translation | [S](../../crates/inuit/tests/transforms.rs) | [S](../research/skia.md?plain=1#L90) | [S](../research/impeller.md?plain=1#L190) | [S](../research/rive-renderer.md?plain=1#L171) | [S](../research/supporting-crates-drawing.md?plain=1#L220) | ? | ? | ? | ? |
| [D17](#D17) · Damage repaint (processor and retained Metal texture) | [P](../../crates/inuit-gpu/src/metal.rs#L242-L263) | ? | ? | ? | [S](../research/webrender.md?plain=1#L134) | ? | ? | ? | ? |
| [D18](#D18) · Reuse painted tiles while scrolling | [P](../../crates/inuit-soft/tests/scroll.rs) | ? | ? | ? | [S](../research/webrender.md?plain=1#L85) | ? | ? | ? | ? |
| [D19](#D19) · Cull fully occluded draws (opaque covers, conservative at edges) | [P](../../crates/inuit-scene/tests/hidden.rs#L117-L123) | ? | ? | ? | ? | ? | [S](../research/vello-sparse-strips.md?plain=1#L61) | ? | ? |

| Capability | Inuit | wgpu | AccessKit | Taffy | Parley | Fontique | HarfBuzz | HarfRust |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [D8](#D8) · Glyph rasterization | [S](../../crates/inuit-text/src/lib.rs#L806) | [M](../research/supporting-crates-drawing.md?plain=1#L63) | ? | ? | [M](../research/supporting-crates-toolkits.md?plain=1#L161) | ? | ? | ? |
| [D9](#D9) · Script shaping (HarfRust on hosts; Space needs caller-owned shaping memory for joined Arabic) | [P](../../crates/inuit-text/src/shaping.rs#L86) | ? | ? | [M](../research/supporting-crates-toolkits.md?plain=1#L107) | [S](../research/supporting-crates-toolkits.md?plain=1#L161) | [M](../research/supporting-crates-toolkits.md?plain=1#L253) | [S](../research/text-input.md?plain=1#L36) | [S](../research/supporting-crates-toolkits.md?plain=1#L180) |
| [D10](#D10) · Fallback faces before wrapping on a host | [S](../../crates/inuit/tests/fonts.rs#L75) | ? | ? | ? | ? | [P](../research/supporting-crates-toolkits.md?plain=1#L231) | ? | ? |

| Capability | Inuit | Core Text | DirectWrite | FreeType | cosmic-text | Swash | rustybuzz | Yoga |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [D8](#D8) · Glyph rasterization | [S](../../crates/inuit-text/src/lib.rs#L806) | [S](../research/ghostty.md?plain=1#L105) | [S](../research/windows-graphics.md?plain=1#L178) | [S](../research/supporting-crates-drawing.md?plain=1#L265) | ? | [S](../research/gpui.md?plain=1#L120) | ? | ? |
| [D9](#D9) · Script shaping (HarfRust on hosts; Space needs caller-owned shaping memory for joined Arabic) | [P](../../crates/inuit-text/src/shaping.rs#L86) | [S](../research/text-input.md?plain=1#L58) | [S](../research/windows-graphics.md?plain=1#L178) | ? | [S](../research/gpui.md?plain=1#L120) | ? | [S](../research/halcyon.md?plain=1#L28) | ? |
| [D10](#D10) · Fallback faces before wrapping on a host | [S](../../crates/inuit/tests/fonts.rs#L75) | ? | [P](../research/gpui.md?plain=1#L121) | ? | ? | ? | ? | ? |

| Capability | Inuit | Core Animation | Scenic / Flatland | Chromium cc / Viz | Smithay | wlroots | DRM / KMS | Wayland |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [D6](#D6) · Bitmap pictures | [S](../../crates/inuit-scene/src/lib.rs#L214) | [S](../research/core-animation.md?plain=1#L40) | [S](../research/fuchsia-flatland.md?plain=1#L35) | ? | ? | ? | ? | ? |
| [D8](#D8) · Glyph rasterization | [S](../../crates/inuit-text/src/lib.rs#L806) | [S](../research/core-animation.md?plain=1#L124) | ? | ? | ? | ? | ? | ? |
| [D9](#D9) · Script shaping (HarfRust on hosts; Space needs caller-owned shaping memory for joined Arabic) | [P](../../crates/inuit-text/src/shaping.rs#L86) | ? | [M](../research/fuchsia-flatland.md?plain=1#L100) | [M](../research/chromium-viz.md?plain=1#L113) | [M](../research/linux-drm-compositors.md?plain=1#L133) | [M](../research/linux-drm-compositors.md?plain=1#L133) | [M](../research/linux-drm-compositors.md?plain=1#L133) | ? |
| [D12](#D12) · Group opacity | [S](../../crates/inuit-soft/tests/groups.rs) | ? | [M](../research/fuchsia-flatland.md?plain=1#L38) | ? | ? | ? | ? | ? |
| [D13](#D13) · Group transform beyond layout translation | [S](../../crates/inuit/tests/transforms.rs) | ? | [S](../research/fuchsia-flatland.md?plain=1#L37) | [S](../research/chromium-viz.md?plain=1#L43) | ? | ? | ? | ? |
| [D16](#D16) · 3D object geometry and depth | [S](architecture.md#perspective-inside-one-box) | ? | [M](../research/fuchsia-flatland.md?plain=1#L39) | ? | ? | ? | ? | ? |
| [D17](#D17) · Damage repaint (processor and retained Metal texture) | [P](../../crates/inuit-gpu/src/metal.rs#L242-L263) | [S](../research/core-animation.md?plain=1#L51) | ? | [S](../research/chromium-viz.md?plain=1#L77) | ? | ? | ? | ? |
| [D18](#D18) · Reuse painted tiles while scrolling | [P](../../crates/inuit-soft/tests/scroll.rs) | ? | ? | [S](../research/chromium-viz.md?plain=1#L83) | ? | ? | ? | ? |
| [D19](#D19) · Cull fully occluded draws (opaque covers, conservative at edges) | [P](../../crates/inuit-scene/tests/hidden.rs#L117-L123) | ? | ? | [S](../research/chromium-viz.md?plain=1#L70) | ? | ? | ? | ? |

| Capability | Inuit | X11 | Android / SurfaceFlinger | Windows / DXGI | Embedded GPU stack | LVGL | embedded-graphics | U8g2 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [D1](#D1) · Solid fill, including rounded boxes | [S](../../crates/inuit-soft/src/lib.rs#L616-L653) | ? | ? | ? | ? | [P](../research/embedded-gpus.md?plain=1#L171) | ? | ? |
| [D6](#D6) · Bitmap pictures | [S](../../crates/inuit-scene/src/lib.rs#L214) | ? | ? | ? | ? | ? | [S](../research/guest-memory.md?plain=1#L44) | ? |
| [D8](#D8) · Glyph rasterization | [S](../../crates/inuit-text/src/lib.rs#L806) | ? | ? | [S](../research/windows-graphics.md?plain=1#L178) | ? | [P](../research/embedded-gpus.md?plain=1#L213) | ? | ? |
| [D9](#D9) · Script shaping (HarfRust on hosts; Space needs caller-owned shaping memory for joined Arabic) | [P](../../crates/inuit-text/src/shaping.rs#L86) | ? | [S](../research/android-graphics.md?plain=1#L269) | [S](../research/windows-graphics.md?plain=1#L178) | ? | ? | ? | ? |
| [D10](#D10) · Fallback faces before wrapping on a host | [S](../../crates/inuit/tests/fonts.rs#L75) | ? | [P](../research/android-graphics.md?plain=1#L269) | ? | ? | ? | ? | ? |
| [D17](#D17) · Damage repaint (processor and retained Metal texture) | [P](../../crates/inuit-gpu/src/metal.rs#L242-L263) | ? | ? | ? | ? | [S](../research/embedded-gpus.md?plain=1#L171) | ? | ? |

## Layout

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="L1"></a>L1 · Flex layout (grow, wrapped rows and weighted shrink on non-wrapping stacks) | [S](../../crates/inuit-layout/tests/layout.rs#L633-L756) | [S](../research/rune.md?plain=1#L82) | [P](../research/masonry.md?plain=1#L143) | [S](../research/gpui.md?plain=1#L132) | ? | [P](../research/fabric.md?plain=1#L48) | [S](../research/halcyon.md?plain=1#L230) | [P](../research/vercel-native.md?plain=1#L115) | ? |
| <a id="L2"></a>L2 · Grid tracks and spanning cells | [S](../../crates/inuit/tests/grid.rs) | [S](../research/rune.md?plain=1#L82) | ? | [S](../research/gpui.md?plain=1#L132) | ? | ? | [M](../research/halcyon.md?plain=1#L239) | [P](../research/vercel-native.md?plain=1#L115) | ? |
| <a id="L3"></a>L3 · Wrap lines to available width | [S](../../crates/inuit-text/src/lib.rs#L765) | [S](../research/rune.md?plain=1#L76) | [S](../research/masonry.md?plain=1#L103) | [S](../research/gpui.md?plain=1#L112) | [S](../research/gpui.md?plain=1#L208) | [S](../research/fabric.md?plain=1#L68) | [S](../research/halcyon.md?plain=1#L201) | [S](../research/vercel-native.md?plain=1#L107) | [M](../research/vercel-ui.md?plain=1#L54) |
| <a id="L4"></a>L4 · Bidirectional paragraph layout (hosts; visual selection runs) | [P](../../crates/inuit-text/src/shaping.rs#L135-L153) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-text-types/src/positioned/tests.rs#L872-L905) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_windows/src/direct_write.rs#L1739-L1764) | [S](../research/gpui.md?plain=1#L210) | ? | ? | ? | ? |
| <a id="L5"></a>L5 · Vertical scrolling and viewport clipping | [S](../../crates/inuit/tests/live.rs#L382-L437) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/web_image_tests.rs#L84-L117) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/scrollable.rs#L12-L42) | ? | [P](../research/fabric.md?plain=1#L130) | [P](../research/halcyon.md?plain=1#L126) | [P](../research/vercel-native.md?plain=1#L115) | ? |
| <a id="L6"></a>L6 · Reveal a keyed row | [S](../../crates/inuit/src/pointer.rs#L283) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/scroll_children.rs#L77-L84) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/uniform_list.rs#L149-L162) | ? | ? | ? | ? | ? |
| <a id="L7"></a>L7 · Intersect nested rectangular clips | [S](../../crates/inuit-layout/src/lib.rs#L989) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-render-fx/src/layers/encode/cull.rs#L103-L122) | [S](../research/masonry.md?plain=1#L31) | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L4759-L4772) | ? | ? | [S](../research/halcyon.md?plain=1#L150) | [P](../research/vercel-native.md?plain=1#L47) | ? |
| <a id="L8"></a>L8 · Rounded ancestor clips for descendants | [S](architecture.md#rounded-ancestor-clips) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/render/cpu_boot/cache_tests.rs#L554-L580) | ? | [M](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/scene.rs#L28-L39) | ? | ? | [P](../research/halcyon.md?plain=1#L152) | ? | ? |
| <a id="L9"></a>L9 · Retain subtree measurements | [S](../../crates/inuit-layout/src/lib.rs#L202) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-layout/src/store/commit_tests.rs#L419-L495) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/randomized_element_tree.rs#L4294-L4320) | ? | [S](../research/fabric.md?plain=1#L52) | ? | ? | ? |
| <a id="L10"></a>L10 · Draw a screen with 10,000 glyphs in one bound label | [S](../../crates/inuit-host/src/tests.rs#L65-L80) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="L11"></a>L11 · Loop-bound `"{line}"` wraps like a literal at 320, 412 and 600 pt | [S](../../crates/inuit/tests/loop_paragraph.rs) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="L12"></a>L12 · About licences two stacks deep fit the root arena at equal node count | [S](../../crates/inuit/tests/about_licence.rs) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="L13"></a>L13 · Keep the declared gap between children in rows and columns | [S](../../crates/inuit-layout/tests/gap.rs#L22-L27) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-layout/src/flex/mod.rs#L581-L592) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L1009-L1014) | ? | ? | ? | ? | ? |
| <a id="L14"></a>L14 · Constrain a scroll box to the remaining height in a column | [S](../../crates/inuit-layout/tests/layout.rs#L129) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="L15"></a>L15 · Shrink row children before moving a word to the next line | [S](../../crates/inuit-layout/tests/shrink.rs#L44-L53) | ? | ? | ? | ? | ? | ? | ? | ? |

| Capability | Inuit | Clay | Ghostty | Slint | Iced | Makepad | Xilem |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [L1](#L1) · Flex layout (grow, wrapped rows and weighted shrink on non-wrapping stacks) | [S](../../crates/inuit-layout/tests/layout.rs#L633-L756) | [P](../research/clay.md?plain=1#L73) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L305) | [S](../research/supporting-crates-toolkits.md?plain=1#L385) | ? | ? |
| [L2](#L2) · Grid tracks and spanning cells | [S](../../crates/inuit/tests/grid.rs) | [M](../research/clay.md?plain=1#L80) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L305) | ? | ? | ? |
| [L3](#L3) · Wrap lines to available width | [S](../../crates/inuit-text/src/lib.rs#L765) | [P](../research/clay.md?plain=1#L111) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L400) | [S](../research/supporting-crates-toolkits.md?plain=1#L467) | ? |
| [L5](#L5) · Vertical scrolling and viewport clipping | [S](../../crates/inuit/tests/live.rs#L382-L437) | [S](../research/clay.md?plain=1#L121) | ? | ? | ? | ? | ? |
| [L7](#L7) · Intersect nested rectangular clips | [S](../../crates/inuit-layout/src/lib.rs#L989) | [P](../research/clay.md?plain=1#L40) | ? | ? | ? | ? | ? |

| Capability | Inuit | Skia | Impeller | Rive Renderer | WebRender | Vello compute | Vello strips | tiny-skia | Slug |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [L3](#L3) · Wrap lines to available width | [S](../../crates/inuit-text/src/lib.rs#L765) | [S](../research/skia.md?plain=1#L181) | [M](../research/impeller.md?plain=1#L165) | [M](../research/rive-renderer.md?plain=1#L165) | ? | ? | [M](../research/vello-sparse-strips.md?plain=1#L20) | ? | ? |
| [L4](#L4) · Bidirectional paragraph layout (hosts; visual selection runs) | [P](../../crates/inuit-text/src/shaping.rs#L135-L153) | [P](../research/skia.md?plain=1#L177) | ? | ? | ? | ? | ? | ? | [S](../research/slug.md?plain=1#L98) |
| [L5](#L5) · Vertical scrolling and viewport clipping | [S](../../crates/inuit/tests/live.rs#L382-L437) | ? | ? | ? | [S](../research/supporting-crates-drawing.md?plain=1#L220) | ? | ? | ? | ? |
| [L7](#L7) · Intersect nested rectangular clips | [S](../../crates/inuit-layout/src/lib.rs#L989) | [S](../research/skia.md?plain=1#L90) | ? | ? | [S](../research/supporting-crates-drawing.md?plain=1#L209) | ? | [S](../research/vello-sparse-strips.md?plain=1#L46) | [P](../research/supporting-crates-drawing.md?plain=1#L340) | ? |
| [L8](#L8) · Rounded ancestor clips for descendants | [S](architecture.md#rounded-ancestor-clips) | [S](../research/clipping.md?plain=1#L40) | ? | ? | [S](../research/supporting-crates-drawing.md?plain=1#L209) | ? | [S](../research/vello-sparse-strips.md?plain=1#L46) | ? | ? |

| Capability | Inuit | wgpu | AccessKit | Taffy | Parley | Fontique | HarfBuzz | HarfRust |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [L1](#L1) · Flex layout (grow, wrapped rows and weighted shrink on non-wrapping stacks) | [S](../../crates/inuit-layout/tests/layout.rs#L633-L756) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L79) | ? | ? | ? | ? |
| [L2](#L2) · Grid tracks and spanning cells | [S](../../crates/inuit/tests/grid.rs) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L79) | ? | ? | ? | ? |
| [L3](#L3) · Wrap lines to available width | [S](../../crates/inuit-text/src/lib.rs#L765) | ? | ? | [M](../research/supporting-crates-toolkits.md?plain=1#L107) | [S](../research/supporting-crates-toolkits.md?plain=1#L161) | [M](../research/supporting-crates-toolkits.md?plain=1#L253) | ? | ? |
| [L4](#L4) · Bidirectional paragraph layout (hosts; visual selection runs) | [P](../../crates/inuit-text/src/shaping.rs#L135-L153) | ? | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L161) | ? | ? | ? |
| [L9](#L9) · Retain subtree measurements | [S](../../crates/inuit-layout/src/lib.rs#L202) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L90) | ? | ? | ? | ? |

| Capability | Inuit | Core Text | DirectWrite | FreeType | cosmic-text | Swash | rustybuzz | Yoga |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [L1](#L1) · Flex layout (grow, wrapped rows and weighted shrink on non-wrapping stacks) | [S](../../crates/inuit-layout/tests/layout.rs#L633-L756) | ? | ? | ? | ? | ? | ? | [P](../research/fabric.md?plain=1#L48) |
| [L3](#L3) · Wrap lines to available width | [S](../../crates/inuit-text/src/lib.rs#L765) | [S](../research/text-input.md?plain=1#L58) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L400) | ? | ? | ? |
| [L9](#L9) · Retain subtree measurements | [S](../../crates/inuit-layout/src/lib.rs#L202) | ? | ? | ? | ? | ? | ? | [S](../research/fabric.md?plain=1#L52) |

| Capability | Inuit | Core Animation | Scenic / Flatland | Chromium cc / Viz | Smithay | wlroots | DRM / KMS | Wayland |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [L1](#L1) · Flex layout (grow, wrapped rows and weighted shrink on non-wrapping stacks) | [S](../../crates/inuit-layout/tests/layout.rs#L633-L756) | [M](../research/core-animation.md?plain=1#L129) | ? | ? | ? | ? | ? | ? |
| [L2](#L2) · Grid tracks and spanning cells | [S](../../crates/inuit/tests/grid.rs) | [M](../research/core-animation.md?plain=1#L129) | ? | ? | ? | ? | ? | ? |
| [L3](#L3) · Wrap lines to available width | [S](../../crates/inuit-text/src/lib.rs#L765) | ? | [M](../research/fuchsia-flatland.md?plain=1#L100) | [M](../research/chromium-viz.md?plain=1#L113) | [M](../research/linux-drm-compositors.md?plain=1#L133) | [M](../research/linux-drm-compositors.md?plain=1#L133) | [M](../research/linux-drm-compositors.md?plain=1#L133) | ? |
| [L5](#L5) · Vertical scrolling and viewport clipping | [S](../../crates/inuit/tests/live.rs#L382-L437) | ? | ? | [S](../research/chromium-viz.md?plain=1#L134) | ? | ? | ? | ? |
| [L7](#L7) · Intersect nested rectangular clips | [S](../../crates/inuit-layout/src/lib.rs#L989) | ? | [S](../research/fuchsia-flatland.md?plain=1#L37) | ? | ? | ? | ? | ? |

| Capability | Inuit | Crepuscularity | FemtoVG | SWGL | TextKit | Android TextLayout | Fantom | DirectComposition |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [L3](#L3) · Wrap lines to available width | [S](../../crates/inuit-text/src/lib.rs#L765) | ? | ? | ? | [S](../research/fabric.md?plain=1#L68) | [S](../research/fabric.md?plain=1#L69) | [P](../research/fabric.md?plain=1#L70) | ? |

## Input and focus

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="I1"></a>I1 · Hit test in paint order | [S](../../crates/inuit-layout/src/lib.rs#L148) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/matched_in_place.rs#L207-L235) | [S](../research/masonry.md?plain=1#L226) | [S](../research/gpui.md?plain=1#L165) | ? | [S](../research/fabric.md?plain=1#L138) | [S](../research/halcyon.md?plain=1#L305) | [S](../research/vercel-native.md?plain=1#L192) | ? |
| <a id="I2"></a>I2 · Pointer press and cancellation on exit or keyed row replacement | [S](../../crates/inuit/src/pointer.rs#L144-L173) | [P](../research/rune.md?plain=1#L104) | [P](../research/masonry.md?plain=1#L226) | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/gestures.rs#L2285-L2305) | ? | ? | [P](../research/halcyon.md?plain=1#L315) | ? | [P](../research/vercel-ui.md?plain=1#L105) |
| <a id="I3"></a>I3 · Touch tap and scroll input | [S](../../crates/inuit-android/src/screen.rs#L94) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/scroll_children.rs#L269-L300) | ? | [P](../research/gpui.md?plain=1#L163) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L229) | ? |
| <a id="I4"></a>I4 · Keyboard shortcuts | [S](../../crates/inuit/tests/keyboard.rs#L73) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/edit.rs#L63-L80) | ? | [S](../research/gpui.md?plain=1#L169) | ? | ? | [S](../research/halcyon.md?plain=1#L291) | ? | ? |
| <a id="I5"></a>I5 · Capture the next chord | [S](../../crates/inuit/tests/keyboard.rs#L46) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-headless/src/shortcut_tests.rs#L205-L229) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/app.rs#L3026-L3040) | ? | ? | ? | ? | ? |
| <a id="I6"></a>I6 · Keyboard focus traversal and reveal | [S](../../crates/inuit/tests/keyboard.rs#L190) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/rich_blocks.rs#L203-L218) | [S](../research/masonry.md?plain=1#L235) | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window/focus.rs#L224-L245) | ? | ? | ? | ? | [S](../research/vercel-ui.md?plain=1#L100) |
| <a id="I7"></a>I7 · Edit text and selection | [S](../../crates/inuit/tests/typing.rs#L27) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/edit.rs#L653-L689) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/input.rs#L352-L381) | ? | ? | [P](../research/halcyon.md?plain=1#L315) | ? | ? |
| <a id="I8"></a>I8 · Move, select and delete by extended grapheme, including [guest byte offsets](../../crates/inuit-abi/tests/guest/qemu/graphemes.c) | [S](../../crates/inuit-core/src/edit.rs#L48) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-edit/src/replace.rs#L5-L42) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/input.rs#L263-L279) | ? | ? | ? | ? | ? |
| <a id="I9"></a>I9 · Input method composition (marks accepted, incomplete range queries) | [P](../../crates/inuit-window/src/window.rs#L203) | [P](../research/rune.md?plain=1#L104) | [P](../research/masonry.md?plain=1#L252) | [P](../research/gpui.md?plain=1#L163) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L229) | ? |
| <a id="I10"></a>I10 · Scripted input replay | [S](../../crates/inuit/src/main.rs#L197) | [S](../research/rune.md?plain=1#L113) | [S](../research/masonry.md?plain=1#L262) | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/app/test_app.rs#L399-L458) | ? | ? | [S](../research/halcyon.md?plain=1#L315) | ? | [P](../research/vercel-ui.md?plain=1#L124) |
| <a id="I11"></a>I11 · Password field with bullets and a caret among them (`a😀b` draws `••••`) | [S](../../crates/inuit-core/src/lower.rs#L1488-L1506) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/secure_text.rs#L7-L28) | ? | ? | ? | ? | ? | ? | ? |
| <a id="I12"></a>I12 · Block activation of a control inside a disabled box | [S](../../crates/inuit/tests/live.rs#L681-L699) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/selection/link_rect_tests.rs#L566-L616) | ? | ? | ? | ? | ? | ? | ? |
| <a id="I13"></a>I13 · Guest key events and focused field edits through `inuit_key` | [S](../../crates/inuit-abi/src/keys.rs#L66-L93) | ? | ? | ? | ? | ? | ? | ? | ? |

| Capability | Inuit | Clay | Ghostty | Slint | Iced | Makepad | Xilem |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [I1](#I1) · Hit test in paint order | [S](../../crates/inuit-layout/src/lib.rs#L148) | [S](../research/clay.md?plain=1#L156) | ? | ? | ? | ? | ? |
| [I4](#I4) · Keyboard shortcuts | [S](../../crates/inuit/tests/keyboard.rs#L73) | [M](../research/clay.md?plain=1#L156) | [S](../research/ghostty.md?plain=1#L154) | ? | ? | ? | ? |
| [I6](#I6) · Keyboard focus traversal and reveal | [S](../../crates/inuit/tests/keyboard.rs#L190) | [M](../research/clay.md?plain=1#L156) | ? | ? | ? | ? | ? |
| [I7](#I7) · Edit text and selection | [S](../../crates/inuit/tests/typing.rs#L27) | [M](../research/clay.md?plain=1#L156) | ? | [P](../research/supporting-crates-toolkits.md?plain=1#L309) | ? | ? | ? |

| Capability | Inuit | Skia | Impeller | Rive Renderer | WebRender | Vello compute | Vello strips | tiny-skia | Slug |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [I1](#I1) · Hit test in paint order | [S](../../crates/inuit-layout/src/lib.rs#L148) | [M](../research/skia.md?plain=1#L198) | [M](../research/impeller.md?plain=1#L199) | ? | [S](../research/webrender.md?plain=1#L163) | ? | [M](../research/vello-sparse-strips.md?plain=1#L115) | ? | [M](../research/slug.md?plain=1#L129) |
| [I2](#I2) · Pointer press and cancellation on exit or keyed row replacement | [S](../../crates/inuit/src/pointer.rs#L144-L173) | [M](../research/skia.md?plain=1#L198) | [M](../research/impeller.md?plain=1#L199) | [M](../research/rive-renderer.md?plain=1#L181) | ? | ? | [M](../research/vello-sparse-strips.md?plain=1#L119) | ? | ? |
| [I4](#I4) · Keyboard shortcuts | [S](../../crates/inuit/tests/keyboard.rs#L73) | [M](../research/skia.md?plain=1#L198) | [M](../research/impeller.md?plain=1#L199) | ? | ? | ? | [M](../research/vello-sparse-strips.md?plain=1#L119) | ? | ? |
| [I6](#I6) · Keyboard focus traversal and reveal | [S](../../crates/inuit/tests/keyboard.rs#L190) | [M](../research/skia.md?plain=1#L198) | [M](../research/impeller.md?plain=1#L199) | ? | ? | ? | ? | ? | ? |
| [I7](#I7) · Edit text and selection | [S](../../crates/inuit/tests/typing.rs#L27) | [M](../research/skia.md?plain=1#L198) | ? | ? | [M](../research/webrender.md?plain=1#L190) | ? | ? | ? | ? |
| [I9](#I9) · Input method composition (marks accepted, incomplete range queries) | [P](../../crates/inuit-window/src/window.rs#L203) | [M](../research/skia.md?plain=1#L198) | ? | ? | [M](../research/webrender.md?plain=1#L190) | ? | ? | ? | ? |
| [I10](#I10) · Scripted input replay | [S](../../crates/inuit/src/main.rs#L197) | [M](../research/skia.md?plain=1#L209) | [M](../research/impeller.md?plain=1#L206) | ? | ? | ? | ? | ? | ? |

| Capability | Inuit | Core Animation | Scenic / Flatland | Chromium cc / Viz | Smithay | wlroots | DRM / KMS | Wayland |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [I1](#I1) · Hit test in paint order | [S](../../crates/inuit-layout/src/lib.rs#L148) | [S](../research/core-animation.md?plain=1#L148) | [S](../research/fuchsia-flatland.md?plain=1#L136) | [P](../research/chromium-viz.md?plain=1#L134) | ? | ? | ? | ? |
| [I9](#I9) · Input method composition (marks accepted, incomplete range queries) | [P](../../crates/inuit-window/src/window.rs#L203) | ? | ? | ? | ? | ? | ? | [S](../research/text-input.md?plain=1#L88) |
| [I10](#I10) · Scripted input replay | [S](../../crates/inuit/src/main.rs#L197) | [M](../research/core-animation.md?plain=1#L160) | ? | ? | ? | ? | ? | ? |

| Capability | Inuit | X11 | Android / SurfaceFlinger | Windows / DXGI | Embedded GPU stack | LVGL | embedded-graphics | U8g2 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [I3](#I3) · Touch tap and scroll input | [S](../../crates/inuit-android/src/screen.rs#L94) | ? | [P](../research/android-graphics.md?plain=1#L209) | ? | ? | [P](../research/embedded-gpus.md?plain=1#L213) | ? | ? |
| [I9](#I9) · Input method composition (marks accepted, incomplete range queries) | [P](../../crates/inuit-window/src/window.rs#L203) | [P](../research/text-input.md?plain=1#L104) | [S](../research/android-graphics.md?plain=1#L227) | [S](../research/windows-graphics.md?plain=1#L218) | ? | ? | ? | ? |

## Accessibility

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="A1"></a>A1 · Named controls, bounds and focus state | [S](../../crates/inuit/tests/accessibility.rs#L30) | [P](../research/rune.md?plain=1#L99) | [S](../research/masonry.md?plain=1#L240) | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/element.rs#L461-L480) | ? | ? | ? | [S](../research/vercel-native.md?plain=1#L169) | ? |
| <a id="A2"></a>A2 · Invoke a control by its current identity | [S](../../crates/inuit/tests/accessibility.rs#L184) | [S](../research/rune.md?plain=1#L113) | [P](../research/masonry.md?plain=1#L242) | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window.rs#L7887-L7908) | ? | ? | ? | ? | [P](../research/vercel-ui.md?plain=1#L143) |
| <a id="A3"></a>A3 · AppKit roles, labels, values, ranges and required state; invalid and step in help. Other desktop bridges pending | [P](../../crates/inuit-window/tests/panel/appkit.rs#L75) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-a11y/src/macos/text_tests.rs#L71-L144) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_macos/src/window.rs#L2726-L2757) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L179) | ? |
| <a id="A4"></a>A4 · View IR image descriptions from `alt`; decorative images omitted | [S](../../crates/inuit/tests/accessibility.rs#L12) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/el/pills/inline_image_tests.rs#L135-L172) | ? | ? | ? | ? | ? | ? | ? |
| <a id="A5"></a>A5 · Distinguish a replacement row with the same name and path after a list update | [S](../../crates/inuit/tests/accessibility.rs#L230-L258) | ? | ? | ? | ? | ? | ? | [S](../research/vercel-native.md?plain=1#L136-L139) | ? |

| Capability | Inuit | Skia | Impeller | Rive Renderer | WebRender | Vello compute | Vello strips | tiny-skia | Slug |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [A1](#A1) · Named controls, bounds and focus state | [S](../../crates/inuit/tests/accessibility.rs#L30) | ? | [M](../research/impeller.md?plain=1#L195) | ? | ? | ? | [M](../research/vello-sparse-strips.md?plain=1#L115) | ? | ? |

| Capability | Inuit | wgpu | AccessKit | Taffy | Parley | Fontique | HarfBuzz | HarfRust |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [A1](#A1) · Named controls, bounds and focus state | [S](../../crates/inuit/tests/accessibility.rs#L30) | ? | [S](../research/supporting-crates-drawing.md?plain=1#L394) | ? | ? | ? | ? | ? |
| [A2](#A2) · Invoke a control by its current identity | [S](../../crates/inuit/tests/accessibility.rs#L184) | ? | [S](../research/supporting-crates-drawing.md?plain=1#L394) | ? | ? | ? | ? | ? |
| [A3](#A3) · AppKit roles, labels, values, ranges and required state; invalid and step in help. Other desktop bridges pending | [P](../../crates/inuit-window/tests/panel/appkit.rs#L75) | ? | [S](../research/supporting-crates-drawing.md?plain=1#L414) | ? | ? | ? | ? | ? |

| Capability | Inuit | X11 | Android / SurfaceFlinger | Windows / DXGI | Embedded GPU stack | LVGL | embedded-graphics | U8g2 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [A1](#A1) · Named controls, bounds and focus state | [S](../../crates/inuit/tests/accessibility.rs#L30) | ? | ? | [P](../research/windows-graphics.md?plain=1#L237) | ? | ? | ? | ? |
| [A3](#A3) · AppKit roles, labels, values, ranges and required state; invalid and step in help. Other desktop bridges pending | [P](../../crates/inuit-window/tests/panel/appkit.rs#L75) | ? | ? | [S](../research/windows-graphics.md?plain=1#L237) | ? | ? | ? | ? |

## Animation

[Keyed translation](animation.md#translate-a-keyed-subtree-without-measuring-it-again) binds two springs to a subtree. On macOS 14+, the [window clock](animation.md#the-macos-window-clock) supplies a predicted display time. The [panel test](../../crates/inuit-window/tests/panel/appkit/motion.rs) passed with `INUIT_REQUIRE_PRESENTED_TIME=1` on an M5 Pro. It checked the predicted spring position and two hits followed by a miss: a failed submission kept the previous target active until Metal confirmed the return frame. Both rows stay partial because the other window backends lack these callbacks and the program still owns the hit snapshots.

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="N1"></a>N1 · Retarget a spring with velocity | [S](../../crates/inuit-anim/src/lib.rs#L157) | [S](../research/animation.md?plain=1#L39) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/animation.rs#L697-L736) | ? | ? | ? | ? | ? |
| <a id="N2"></a>N2 · Bind motion to a node property | [S](../../crates/inuit-soft/tests/motion.rs) | [S](../research/rune.md?plain=1#L96) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/animation.rs#L275-L289) | [S](../research/gpui.md?plain=1#L210) | ? | ? | ? | ? |
| <a id="N3"></a>N3 · Sample motion for predicted display time | [P](../../crates/inuit-window/src/window.rs#L215-L221) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-present/src/engine/effects.rs#L60-L71) | ? | [M](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/animation.rs#L338-L366) | ? | ? | ? | ? | ? |

| Capability | Inuit | Skia | Impeller | Rive Renderer | WebRender | Vello compute | Vello strips | tiny-skia | Slug |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [N2](#N2) · Bind motion to a node property | [S](../../crates/inuit-soft/tests/motion.rs) | ? | ? | [M](../research/rive-renderer.md?plain=1#L175) | ? | ? | ? | ? | ? |

| Capability | Inuit | Core Animation | Scenic / Flatland | Chromium cc / Viz | Smithay | wlroots | DRM / KMS | Wayland |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [N2](#N2) · Bind motion to a node property | [S](../../crates/inuit-soft/tests/motion.rs) | [S](../research/core-animation.md?plain=1#L93) | ? | [S](../research/chromium-viz.md?plain=1#L125) | ? | ? | ? | ? |
| [N3](#N3) · Sample motion for predicted display time | [P](../../crates/inuit-window/src/window.rs#L215-L221) | [S](../research/animation.md?plain=1#L22) | ? | ? | ? | ? | ? | ? |

| Capability | Inuit | X11 | Android / SurfaceFlinger | Windows / DXGI | Embedded GPU stack | LVGL | embedded-graphics | U8g2 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [N3](#N3) · Sample motion for predicted display time | [P](../../crates/inuit-window/src/window.rs#L215-L221) | ? | [P](../research/android-graphics.md?plain=1#L195) | ? | ? | ? | ? | ? |

| Capability | Inuit | Crepuscularity | FemtoVG | SWGL | TextKit | Android TextLayout | Fantom | DirectComposition |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [N3](#N3) · Sample motion for predicted display time | [P](../../crates/inuit-window/src/window.rs#L215-L221) | ? | ? | ? | ? | ? | ? | [P](../research/windows-graphics.md?plain=1#L166) |

## Windows and platforms

[W10](#W10): [Space's Files check](https://github.com/softwarecorporation/space/blob/1e98984e526abf35999ddafacfb6124436fce77c/scripts/check-inuit-files.py#L53-L100) matched the 44×20 Enter key at rest and on hover in both shells. The [client](https://github.com/softwarecorporation/space/blob/1e98984e526abf35999ddafacfb6124436fce77c/components/desktop/window-files-inuit.in) copies a software tile into the window. That proves compositor placement in QEMU. It leaves physical device consumption of exported scenes open.

[Linux](linux-display.md) and [Windows](windows-display.md) are partial. X11 reads basic and shifted text mappings. [Wayland](../../crates/inuit-window/src/linux/wayland/desktop.rs) reads the compositor's XKB map for text and falls back to US positions without a map. Both handle common dead keys. Win32 passed bitmap and input checks under Wine, including a separate IMM composition probe. Physical GPU, DPI changes and installed input methods still need device tests.

[W15](#W15): without a language version, Xcode 27.3 chose Metal 4.1 and iOS refused the library. The [build requests Metal 3.0 and an explicit target](../../crates/inuit-gpu/build.rs#L76-L85) because Metal 3.1 raises the minimum to iOS 17 or macOS 14.

[W16](#W16): the Android host now [lays out and hit-tests in view coordinates](../../crates/inuit-android/src/tests.rs#L95-L119). Vulkan [pre-rotates the pixels](../../crates/inuit-gpu/src/vulkan.rs#L694) rather than turning a portrait layout sideways. The [landscape trial](phones.md?plain=1#L349-L355) used an emulator. Physical GPU validation remains under [W4](#W4).

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="W1"></a>W1 · macOS window | [S](../../crates/inuit-window/src/window.rs#L839) | [S](../research/rune.md?plain=1#L64) | [P](../research/masonry.md?plain=1#L284) | [S](../research/gpui.md?plain=1#L180) | [P](../research/gpui.md?plain=1#L211) | ? | [S](../research/halcyon.md?plain=1#L30) | [S](../research/vercel-native.md?plain=1#L64) | [M](../research/vercel-ui.md?plain=1#L10) |
| <a id="W2"></a>W2 · Embed in an AppKit panel | [S](../../crates/inuit-window/src/window.rs#L612) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/platform/embed/apple.rs#L250-L280) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_macos/src/window.rs#L1081-L1095) | ? | ? | ? | ? | ? |
| <a id="W3"></a>W3 · iOS view (Catalyst, simulator and iPhone; hardware touch untested) | [P](phones.md#what-was-checked-and-what-was-not) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/platform/ios/view.rs#L313-L330) | ? | [P](../research/gpui.md?plain=1#L189) | ? | [S](../research/fabric.md?plain=1#L163) | [P](../research/halcyon.md?plain=1#L31) | [S](../research/vercel-native.md?plain=1#L67) | ? |
| <a id="W4"></a>W4 · Android surface (emulator evidence only) | [P](../../crates/inuit-android/src/screen.rs#L304) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/platform/embed/android.rs#L175-L214) | [P](../research/masonry.md?plain=1#L282) | [M](../research/gpui.md?plain=1#L190) | ? | [S](../research/fabric.md?plain=1#L163) | [M](../research/halcyon.md?plain=1#L31) | [S](../research/vercel-native.md?plain=1#L67) | ? |
| <a id="W5"></a>W5 · Linux desktop window | [P](linux-display.md) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-window/src/unix/backend.rs#L158-L165) | [P](../research/masonry.md?plain=1#L284) | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_linux/src/linux/display_connection.rs#L137-L147) | [P](../research/gpui.md?plain=1#L211) | ? | [P](../research/halcyon.md?plain=1#L30) | [S](../research/vercel-native.md?plain=1#L64) | [M](../research/vercel-ui.md?plain=1#L10) |
| <a id="W6"></a>W6 · Windows desktop window | [P](windows-display.md) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-window/src/win32/event_loop.rs#L265-L283) | [P](../research/masonry.md?plain=1#L284) | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_windows/src/platform.rs#L727-L750) | [P](../research/gpui.md?plain=1#L211) | ? | [S](../research/halcyon.md?plain=1#L30) | [S](../research/vercel-native.md?plain=1#L64) | [M](../research/vercel-ui.md?plain=1#L10) |
| <a id="W7"></a>W7 · Direct Linux scanout (flip protocol only) | [P](../../crates/inuit-gpu/src/kms.rs#L32) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="W8"></a>W8 · Embedded display (pixel buffer, no board presenter) | [P](../../crates/inuit-soft/src/lib.rs#L149) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="W9"></a>W9 · Freestanding guest render in caller memory | [S](../../crates/inuit-abi/src/lib.rs#L395) | [M](../research/rune.md?plain=1#L229) | [M](../research/masonry.md?plain=1#L311) | [M](../research/gpui.md?plain=1#L193) | ? | [M](../research/fabric.md?plain=1#L164) | [M](../research/halcyon.md?plain=1#L336) | [M](../research/vercel-native.md?plain=1#L233) | [M](../research/vercel-ui.md?plain=1#L150) |
| <a id="W10"></a>W10 · Guest device handoff (scene export and a live compositor tile, no physical device trial) | [P](../../crates/inuit-abi/tests/scene.rs#L137-L191) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="W11"></a>W11 · Headless picture and element tree | [S](../../crates/inuit/src/main.rs#L260) | [S](../research/rune.md?plain=1#L113) | [S](../research/masonry.md?plain=1#L270) | [P](../research/gpui.md?plain=1#L175) | ? | [P](../research/fabric.md?plain=1#L142) | [M](../research/halcyon.md?plain=1#L332) | [P](../research/vercel-native.md?plain=1#L207) | [M](../research/vercel-ui.md?plain=1#L121) |
| <a id="W12"></a>W12 · Report actual presentation separately from submission | [P](../../crates/inuit-window/src/window.rs#L1191-L1201) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-present/src/bridge/host_hit/feedback.rs#L115-L162) | ? | [M](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/platform.rs#L1349-L1356) | ? | ? | ? | ? | ? |
| <a id="W13"></a>W13 · Host-supplied fonts or system font on a phone | [S](../../crates/inuit-ios/src/capi.rs#L55) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-text-fonts/src/fonts/system_fonts/android.rs#L475-L513) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_platform_ios/src/ios/platform.rs#L65-L75) | ? | ? | ? | ? | ? |
| <a id="W14"></a>W14 · Android: replace a screen on the same window after releasing its surface | [S](../../crates/inuit-android/src/tests.rs#L131) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="W15"></a>W15 · Apple: build names the Metal shader language version (`-std=metal3.0`) | [S](../../crates/inuit-gpu/build.rs#L76-L85) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-gpu/src/metal/shader.rs#L684-L700) | ? | [M](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_metal/build.rs#L342-L399) | ? | ? | ? | ? | ? |
| <a id="W16"></a>W16 · Android: landscape layout and taps in view coordinates (emulator only) | [S](../../crates/inuit-android/src/tests.rs#L95-L119) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/platform/android/machine_tests.rs#L121-L144) | ? | ? | ? | ? | ? | ? | ? |
| <a id="W17"></a>W17 · Guest scene export reports the same warning count as rendering | [S](../../crates/inuit-abi/tests/scene.rs#L103-L134) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="W18"></a>W18 · Guest rejects infinite or oversized dimensions before reading the document | [S](../../crates/inuit-abi/tests/scene.rs#L82-L100) | ? | ? | ? | ? | ? | ? | ? | ? |

| Capability | Inuit | Clay | Ghostty | Slint | Iced | Makepad | Xilem |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [W1](#W1) · macOS window | [S](../../crates/inuit-window/src/window.rs#L839) | ? | [S](../research/ghostty.md?plain=1#L85) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [W3](#W3) · iOS view (Catalyst, simulator and iPhone; hardware touch untested) | [P](phones.md#what-was-checked-and-what-was-not) | ? | [P](../research/ghostty.md?plain=1#L85) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [W4](#W4) · Android surface (emulator evidence only) | [P](../../crates/inuit-android/src/screen.rs#L304) | ? | ? | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [W5](#W5) · Linux desktop window | [P](linux-display.md) | ? | ? | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [W6](#W6) · Windows desktop window | [P](windows-display.md) | ? | ? | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [W7](#W7) · Direct Linux scanout (flip protocol only) | [P](../../crates/inuit-gpu/src/kms.rs#L32) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L312) | ? | ? | ? |
| [W8](#W8) · Embedded display (pixel buffer, no board presenter) | [P](../../crates/inuit-soft/src/lib.rs#L149) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L325) | ? | ? | ? |
| [W9](#W9) · Freestanding guest render in caller memory | [S](../../crates/inuit-abi/src/lib.rs#L395) | [P](../research/clay.md?plain=1#L25) | [M](../research/ghostty.md?plain=1#L89) | [P](../research/supporting-crates-toolkits.md?plain=1#L328) | [M](../research/supporting-crates-toolkits.md?plain=1#L406) | [M](../research/supporting-crates-toolkits.md?plain=1#L472) | [P](../research/supporting-crates-toolkits.md?plain=1#L37) |
| [W11](#W11) · Headless picture and element tree | [S](../../crates/inuit/src/main.rs#L260) | [P](../research/clay.md?plain=1#L170) | ? | [P](../research/supporting-crates-toolkits.md?plain=1#L313) | ? | [M](../research/supporting-crates-toolkits.md?plain=1#L478) | ? |

| Capability | Inuit | Skia | Impeller | Rive Renderer | WebRender | Vello compute | Vello strips | tiny-skia | Slug |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [W1](#W1) · macOS window | [S](../../crates/inuit-window/src/window.rs#L839) | ? | [P](../research/impeller.md?plain=1#L4) | ? | ? | ? | ? | ? | ? |
| [W3](#W3) · iOS view (Catalyst, simulator and iPhone; hardware touch untested) | [P](phones.md#what-was-checked-and-what-was-not) | ? | [P](../research/impeller.md?plain=1#L4) | ? | ? | ? | ? | ? | ? |
| [W4](#W4) · Android surface (emulator evidence only) | [P](../../crates/inuit-android/src/screen.rs#L304) | ? | [P](../research/impeller.md?plain=1#L4) | ? | ? | ? | ? | ? | ? |
| [W5](#W5) · Linux desktop window | [P](linux-display.md) | ? | [P](../research/impeller.md?plain=1#L4) | ? | ? | ? | ? | ? | ? |
| [W6](#W6) · Windows desktop window | [P](windows-display.md) | ? | [P](../research/impeller.md?plain=1#L4) | ? | ? | ? | ? | ? | ? |
| [W9](#W9) · Freestanding guest render in caller memory | [S](../../crates/inuit-abi/src/lib.rs#L395) | [M](../research/skia.md?plain=1#L220) | [M](../research/impeller.md?plain=1#L217) | [M](../research/rive-renderer.md?plain=1#L204) | [M](../research/supporting-crates-drawing.md?plain=1#L281) | [M](../research/supporting-crates-drawing.md?plain=1#L167) | [P](../research/vello-sparse-strips.md?plain=1#L20) | [P](../research/supporting-crates-drawing.md?plain=1#L354) | [M](../research/slug.md?plain=1#L32) |
| [W11](#W11) · Headless picture and element tree | [S](../../crates/inuit/src/main.rs#L260) | [P](../research/skia.md?plain=1#L209) | [P](../research/impeller.md?plain=1#L206) | [P](../research/rive-renderer.md?plain=1#L191) | [P](../research/webrender.md?plain=1#L204) | ? | [P](../research/vello-sparse-strips.md?plain=1#L123) | ? | [M](../research/slug.md?plain=1#L135) |

| Capability | Inuit | wgpu | AccessKit | Taffy | Parley | Fontique | HarfBuzz | HarfRust |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [W9](#W9) · Freestanding guest render in caller memory | [S](../../crates/inuit-abi/src/lib.rs#L395) | [M](../research/supporting-crates-drawing.md?plain=1#L65) | ? | [P](../research/supporting-crates-toolkits.md?plain=1#L111) | [P](../research/supporting-crates-toolkits.md?plain=1#L188) | ? | ? | ? |

| Capability | Inuit | Core Animation | Scenic / Flatland | Chromium cc / Viz | Smithay | wlroots | DRM / KMS | Wayland |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [W4](#W4) · Android surface (emulator evidence only) | [P](../../crates/inuit-android/src/screen.rs#L304) | ? | ? | [P](../research/chromium-viz.md?plain=1#L155) | ? | ? | ? | ? |
| [W5](#W5) · Linux desktop window | [P](linux-display.md) | ? | ? | ? | ? | ? | ? | [S](../research/presentation.md?plain=1#L49) |
| [W7](#W7) · Direct Linux scanout (flip protocol only) | [P](../../crates/inuit-gpu/src/kms.rs#L32) | ? | ? | [S](../research/chromium-viz.md?plain=1#L96) | [S](../research/linux-drm-compositors.md?plain=1#L79) | [S](../research/linux-drm-compositors.md?plain=1#L91) | [S](../research/linux-drm-compositors.md?plain=1#L75) | ? |
| [W9](#W9) · Freestanding guest render in caller memory | [S](../../crates/inuit-abi/src/lib.rs#L395) | [M](../research/core-animation.md?plain=1#L170) | [M](../research/fuchsia-flatland.md?plain=1#L163) | [M](../research/chromium-viz.md?plain=1#L153) | [M](../research/linux-drm-compositors.md?plain=1#L149) | [M](../research/linux-drm-compositors.md?plain=1#L149) | [M](../research/linux-drm-compositors.md?plain=1#L149) | ? |
| [W11](#W11) · Headless picture and element tree | [S](../../crates/inuit/src/main.rs#L260) | [P](../research/core-animation.md?plain=1#L160) | [P](../research/fuchsia-flatland.md?plain=1#L155) | [P](../research/chromium-viz.md?plain=1#L146) | ? | ? | ? | ? |
| [W12](#W12) · Report actual presentation separately from submission | [P](../../crates/inuit-window/src/window.rs#L1191-L1201) | [S](../research/presentation.md?plain=1#L96) | [S](../research/fuchsia-flatland.md?plain=1#L83) | ? | ? | ? | [S](../research/presentation.md?plain=1#L35) | [S](../research/presentation.md?plain=1#L59) |

| Capability | Inuit | X11 | Android / SurfaceFlinger | Windows / DXGI | Embedded GPU stack | LVGL | embedded-graphics | U8g2 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [W4](#W4) · Android surface (emulator evidence only) | [P](../../crates/inuit-android/src/screen.rs#L304) | ? | [S](../research/android-graphics.md?plain=1#L38) | ? | ? | ? | ? | ? |
| [W5](#W5) · Linux desktop window | [P](linux-display.md) | [S](../research/presentation.md?plain=1#L66) | ? | ? | ? | ? | ? | ? |
| [W6](#W6) · Windows desktop window | [P](windows-display.md) | ? | ? | [S](../research/windows-graphics.md?plain=1#L37) | ? | ? | ? | ? |
| [W7](#W7) · Direct Linux scanout (flip protocol only) | [P](../../crates/inuit-gpu/src/kms.rs#L32) | ? | ? | ? | [P](../research/embedded-gpus.md?plain=1#L38) | ? | ? | ? |
| [W8](#W8) · Embedded display (pixel buffer, no board presenter) | [P](../../crates/inuit-soft/src/lib.rs#L149) | ? | ? | ? | [P](../research/embedded-gpus.md?plain=1#L38) | [S](../research/embedded-gpus.md?plain=1#L171) | [P](../research/guest-memory.md?plain=1#L44) | [S](../research/guest-memory.md?plain=1#L50) |
| [W9](#W9) · Freestanding guest render in caller memory | [S](../../crates/inuit-abi/src/lib.rs#L395) | ? | ? | ? | ? | ? | [P](../research/guest-memory.md?plain=1#L44) | [P](../research/guest-memory.md?plain=1#L50) |
| [W12](#W12) · Report actual presentation separately from submission | [P](../../crates/inuit-window/src/window.rs#L1191-L1201) | [P](../research/presentation.md?plain=1#L66) | [P](../research/android-graphics.md?plain=1#L200) | [S](../research/windows-graphics.md?plain=1#L143) | ? | ? | ? | ? |

| Capability | Inuit | Crepuscularity | FemtoVG | SWGL | TextKit | Android TextLayout | Fantom | DirectComposition |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [W6](#W6) · Windows desktop window | [P](windows-display.md) | ? | ? | ? | ? | ? | ? | [P](../research/windows-graphics.md?plain=1#L152) |
| [W11](#W11) · Headless picture and element tree | [S](../../crates/inuit/src/main.rs#L260) | ? | ? | ? | ? | ? | [P](../research/fabric.md?plain=1#L142) | ? |

## Backends

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="B1"></a>B1 · Metal | [S](../../crates/inuit-gpu/src/metal.rs#L199) | [S](../research/rune.md?plain=1#L64) | ? | [S](../research/gpui.md?plain=1#L101) | ? | [M](../research/fabric.md?plain=1#L24) | ? | [P](../research/vercel-native.md?plain=1#L64) | ? |
| <a id="B2"></a>B2 · Vulkan drawing | [S](../../crates/inuit-gpu/src/vulkan.rs#L420) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-gpu/src/vulkan/pass_state.rs#L574-L600) | ? | [S](../research/gpui.md?plain=1#L106) | ? | [M](../research/fabric.md?plain=1#L24) | ? | ? | ? |
| <a id="B3"></a>B3 · Direct3D | [M](../../crates/inuit-gpu/src/lib.rs#L13) | [S](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-gpu/src/dx12/command/pass.rs#L554-L583) | ? | [S](../research/gpui.md?plain=1#L107) | ? | ? | ? | ? | ? |
| <a id="B4"></a>B4 · OpenGL or GLES | [P](../../crates/inuit-gpu/src/gles.rs) | [M](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-gpu/src/lib.rs#L133-L152) | ? | [S](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/wgpu_context.rs#L484) | ? | [M](../research/fabric.md?plain=1#L24) | ? | ? | ? |
| <a id="B5"></a>B5 · Processor alone | [S](../../crates/inuit-soft/src/lib.rs#L149) | [S](../research/rune.md?plain=1#L64) | [P](../research/masonry.md?plain=1#L68) | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_renderer_wgpu/src/wgpu_context.rs#L629-L643) | ? | [M](../research/fabric.md?plain=1#L24) | [M](../research/halcyon.md?plain=1#L176) | [S](../research/vercel-native.md?plain=1#L64) | [M](../research/vercel-ui.md?plain=1#L10) |

| Capability | Inuit | Clay | Ghostty | Slint | Iced | Makepad | Xilem |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [B1](#B1) · Metal | [S](../../crates/inuit-gpu/src/metal.rs#L199) | ? | [S](../research/ghostty.md?plain=1#L85) | [S](../research/supporting-crates-toolkits.md?plain=1#L310) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [B2](#B2) · Vulkan drawing | [S](../../crates/inuit-gpu/src/vulkan.rs#L420) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L310) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [B3](#B3) · Direct3D | [M](../../crates/inuit-gpu/src/lib.rs#L13) | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L310) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [B4](#B4) · OpenGL or GLES | [P](../../crates/inuit-gpu/src/gles.rs) | ? | [S](../research/ghostty.md?plain=1#L85) | [S](../research/supporting-crates-toolkits.md?plain=1#L310) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L463) | ? |
| [B5](#B5) · Processor alone | [S](../../crates/inuit-soft/src/lib.rs#L149) | [M](../research/clay.md?plain=1#L37) | [M](../research/ghostty.md?plain=1#L89) | [S](../research/supporting-crates-toolkits.md?plain=1#L309) | [S](../research/supporting-crates-toolkits.md?plain=1#L389) | [M](../research/supporting-crates-toolkits.md?plain=1#L478) | ? |

| Capability | Inuit | Skia | Impeller | Rive Renderer | WebRender | Vello compute | Vello strips | tiny-skia | Slug |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [B1](#B1) · Metal | [S](../../crates/inuit-gpu/src/metal.rs#L199) | [S](../research/skia.md?plain=1#L147) | [S](../research/impeller.md?plain=1#L87) | [S](../research/rive-renderer.md?plain=1#L109) | ? | ? | ? | [M](../research/supporting-crates-drawing.md?plain=1#L339) | [S](../research/slug.md?plain=1#L23) |
| [B2](#B2) · Vulkan drawing | [S](../../crates/inuit-gpu/src/vulkan.rs#L420) | [S](../research/skia.md?plain=1#L147) | [S](../research/impeller.md?plain=1#L87) | [S](../research/rive-renderer.md?plain=1#L109) | ? | ? | ? | [M](../research/supporting-crates-drawing.md?plain=1#L339) | [S](../research/slug.md?plain=1#L23) |
| [B3](#B3) · Direct3D | [M](../../crates/inuit-gpu/src/lib.rs#L13) | [S](../research/skia.md?plain=1#L147) | ? | [S](../research/rive-renderer.md?plain=1#L109) | ? | ? | ? | [M](../research/supporting-crates-drawing.md?plain=1#L339) | [S](../research/slug.md?plain=1#L23) |
| [B4](#B4) · OpenGL or GLES | [P](../../crates/inuit-gpu/src/gles.rs) | [S](../research/skia.md?plain=1#L147) | [S](../research/impeller.md?plain=1#L87) | [S](../research/rive-renderer.md?plain=1#L109) | [S](../research/supporting-crates-drawing.md?plain=1#L244) | ? | ? | [M](../research/supporting-crates-drawing.md?plain=1#L339) | [S](../research/slug.md?plain=1#L23) |
| [B5](#B5) · Processor alone | [S](../../crates/inuit-soft/src/lib.rs#L149) | [S](../research/skia.md?plain=1#L211) | [M](../research/impeller.md?plain=1#L155) | [M](../research/rive-renderer.md?plain=1#L211) | [S](../research/supporting-crates-drawing.md?plain=1#L248) | ? | [S](../research/vello-sparse-strips.md?plain=1#L20) | [S](../research/supporting-crates-drawing.md?plain=1#L317) | [M](../research/slug.md?plain=1#L23) |

| Capability | Inuit | wgpu | AccessKit | Taffy | Parley | Fontique | HarfBuzz | HarfRust |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [B1](#B1) · Metal | [S](../../crates/inuit-gpu/src/metal.rs#L199) | [S](../research/supporting-crates-drawing.md?plain=1#L22) | ? | ? | ? | ? | ? | ? |
| [B2](#B2) · Vulkan drawing | [S](../../crates/inuit-gpu/src/vulkan.rs#L420) | [S](../research/supporting-crates-drawing.md?plain=1#L22) | ? | ? | ? | ? | ? | ? |
| [B3](#B3) · Direct3D | [M](../../crates/inuit-gpu/src/lib.rs#L13) | [S](../research/supporting-crates-drawing.md?plain=1#L22) | ? | ? | ? | ? | ? | ? |
| [B4](#B4) · OpenGL or GLES | [P](../../crates/inuit-gpu/src/gles.rs) | [S](../research/supporting-crates-drawing.md?plain=1#L22) | ? | ? | ? | ? | ? | ? |
| [B5](#B5) · Processor alone | [S](../../crates/inuit-soft/src/lib.rs#L149) | [M](../research/supporting-crates-drawing.md?plain=1#L31) | [M](../research/supporting-crates-drawing.md?plain=1#L391) | [M](../research/supporting-crates-toolkits.md?plain=1#L79) | ? | ? | ? | ? |

| Capability | Inuit | Core Animation | Scenic / Flatland | Chromium cc / Viz | Smithay | wlroots | DRM / KMS | Wayland |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [B1](#B1) · Metal | [S](../../crates/inuit-gpu/src/metal.rs#L199) | [P](../research/core-animation.md?plain=1#L107) | ? | ? | ? | ? | ? | ? |
| [B2](#B2) · Vulkan drawing | [S](../../crates/inuit-gpu/src/vulkan.rs#L420) | ? | [S](../research/fuchsia-flatland.md?plain=1#L69) | ? | ? | ? | ? | ? |
| [B4](#B4) · OpenGL or GLES | [P](../../crates/inuit-gpu/src/gles.rs) | [S](../research/core-animation.md?plain=1#L163) | ? | [S](../research/chromium-viz.md?plain=1#L71) | [S](../research/linux-drm-compositors.md?plain=1#L49) | ? | ? | ? |
| [B5](#B5) · Processor alone | [S](../../crates/inuit-soft/src/lib.rs#L149) | ? | ? | [S](../research/chromium-viz.md?plain=1#L104) | ? | ? | ? | ? |

| Capability | Inuit | X11 | Android / SurfaceFlinger | Windows / DXGI | Embedded GPU stack | LVGL | embedded-graphics | U8g2 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [B2](#B2) · Vulkan drawing | [S](../../crates/inuit-gpu/src/vulkan.rs#L420) | ? | [S](../research/android-graphics.md?plain=1#L55) | [S](../research/windows-graphics.md?plain=1#L37) | [S](../research/embedded-gpus.md?plain=1#L139) | ? | ? | ? |
| [B3](#B3) · Direct3D | [M](../../crates/inuit-gpu/src/lib.rs#L13) | ? | ? | [S](../research/windows-graphics.md?plain=1#L86) | ? | ? | ? | ? |
| [B4](#B4) · OpenGL or GLES | [P](../../crates/inuit-gpu/src/gles.rs) | ? | ? | ? | [S](../research/embedded-gpus.md?plain=1#L75) | ? | ? | ? |
| [B5](#B5) · Processor alone | [S](../../crates/inuit-soft/src/lib.rs#L149) | ? | [S](../research/android-graphics.md?plain=1#L116) | [S](../research/windows-graphics.md?plain=1#L81) | ? | ? | [S](../research/guest-memory.md?plain=1#L44) | ? |

| Capability | Inuit | Crepuscularity | FemtoVG | SWGL | TextKit | Android TextLayout | Fantom | DirectComposition |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [B1](#B1) · Metal | [S](../../crates/inuit-gpu/src/metal.rs#L199) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L310) | ? | ? | ? | ? | ? |
| [B2](#B2) · Vulkan drawing | [S](../../crates/inuit-gpu/src/vulkan.rs#L420) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L310) | ? | ? | ? | ? | ? |
| [B3](#B3) · Direct3D | [M](../../crates/inuit-gpu/src/lib.rs#L13) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L310) | ? | ? | ? | ? | ? |
| [B4](#B4) · OpenGL or GLES | [P](../../crates/inuit-gpu/src/gles.rs) | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L310) | [S](../research/webrender.md?plain=1#L195) | ? | ? | ? | ? |
| [B5](#B5) · Processor alone | [S](../../crates/inuit-soft/src/lib.rs#L149) | ? | ? | [S](../research/webrender.md?plain=1#L195) | ? | ? | [S](../research/fabric.md?plain=1#L156) | ? |

## Format: Crepus tags and structure

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="F1"></a>F1 · Same reader for `.crepus` and `.inui` | [S](../../crates/inuit/src/main.rs#L104) | [M](../research/rune.md?plain=1#L143) | ? | [P](../research/rune.md?plain=1#L150) | ? | ? | ? | ? | ? |
| <a id="F2"></a>F2 · Indented template for supported elements | [S](../../crates/inuit-crepus/src/inuit.rs#L799) | [M](../research/rune.md?plain=1#L143) | ? | ? | ? | ? | ? | ? | ? |
| <a id="F3"></a>F3 · HTML-like JSX syntax (shared parser, parity unverified) | [P](../../crates/inuit-crepus/src/inuit.rs#L903-L917) | [M](../research/rune.md?plain=1#L143) | ? | ? | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L141) | ? |
| <a id="F4"></a>F4 · Native View IR input for known kinds | [S](../../crates/inuit/tests/live.rs#L363-L379) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="F5"></a>F5 · `div view group hstack vstack` | [S](../../crates/inuit-crepus/src/inuit.rs#L192) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/scroll_children.rs#L87-L102) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/hello_world.rs#L17-L41) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L141) | ? |
| <a id="F6"></a>F6 · `list` inset, `section` literal header, `scroll` | [S](../../crates/inuit-crepus/src/inuit.rs#L799) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/scroll_children.rs#L4-L25) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/uniform_list.rs#L15-L36) | ? | ? | ? | ? | ? |
| <a id="F7"></a>F7 · Plain `spacer divider` | [S](../../crates/inuit-crepus/src/inuit.rs#L190) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el.rs#L449-L471) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/native_view.rs#L403-L414) | ? | ? | ? | ? | ? |
| <a id="F8"></a>F8 · `button` with children and click | [S](../../crates/inuit-crepus/src/inuit.rs#L781) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/el/pills/inline_image_tests.rs#L148-L158) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/animation.rs#L111-L122) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L141) | ? |
| <a id="F9"></a>F9 · `img image` literal or bound source, fit | [S](../../crates/inuit-crepus/src/inuit.rs#L827) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/web_image_tests.rs#L45-L75) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/gif_viewer.rs#L21-L28) | ? | ? | ? | ? | ? |
| <a id="F10"></a>F10 · `input textfield textinput` value and literal or bound placeholder | [S](../../crates/inuit/tests/bar.rs#L69) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/selection/input_visual_line_tests.rs#L166-L193) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/input.rs#L516-L530) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L141) | ? |
| <a id="F11"></a>F11 · `textarea` or `input multiline`: wrapping, Enter, vertical arrows and scrolling selections and marks | [S](../../crates/inuit/tests/textarea.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/selection/input_visual_line_tests.rs#L198-L246) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/view_example/example_text_area.rs#L56-L116) | ? | ? | ? | ? | ? |
| <a id="F12"></a>F12 · `input type=password` or `secure` requests masked display (I11) | [S](../../crates/inuit-crepus/src/inuit.rs#L235) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/secure_text.rs#L7-L20) | ? | ? | ? | ? | ? | ? | ? |
| <a id="F13"></a>F13 · Plain text in the listed text tags | [S](../../crates/inuit-crepus/src/inuit.rs#L36) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el.rs#L60-L68) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/hello_world.rs#L29-L32) | ? | ? | ? | ? | ? |
| <a id="F14"></a>F14 · Nested inline elements and styled runs (guest changes colour, size and letter spacing) | [P](../../crates/inuit/tests/inline.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-text/src/core_text_tests.rs#L236-L257) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/text_layout.rs#L80-L85) | [P](../research/gpui.md?plain=1#L210) | [S](../research/fabric.md?plain=1#L60) | ? | ? | ? |
| <a id="F15"></a>F15 · Component tags match inline controls; unused props refused | [P](../../crates/inuit-crepus/tests/components.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-kit-core/src/controls/link.rs#L163-L216) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/text.rs#L254-L269) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L154) | ? |
| <a id="F16"></a>F16 · `include` and default slots keep caller scope; cycles, unknown props and children without a slot refused | [P](../../crates/inuit-crepus/tests/components.rs) | ? | ? | ? | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L154) | ? |
| <a id="F17"></a>F17 · `embed` and `<island>` (caller-supplied still pictures in snapshots; no live webview) | [P](../../crates/inuit/tests/image_href.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/native_view/macos_tests.rs#L102-L128) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/native_view.rs#L149-L168) | ? | ? | ? | ? | ? |
| <a id="F18"></a>F18 · Literal raw text and paths; raw HTML refused as in Native | [P](../../crates/inuit-crepus/tests/content.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-edit/src/document.rs#L127-L140) | ? | ? | ? | ? | ? | ? | ? |

| Capability | Inuit | Clay | Ghostty | Slint | Iced | Makepad | Xilem |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [F15](#F15) · Component tags match inline controls; unused props refused | [P](../../crates/inuit-crepus/tests/components.rs) | ? | ? | [P](../research/supporting-crates-toolkits.md?plain=1#L295) | ? | ? | ? |

| Capability | Inuit | wgpu | AccessKit | Taffy | Parley | Fontique | HarfBuzz | HarfRust |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [F14](#F14) · Nested inline elements and styled runs (guest changes colour, size and letter spacing) | [P](../../crates/inuit/tests/inline.rs) | ? | ? | ? | [S](../research/supporting-crates-toolkits.md?plain=1#L169) | ? | ? | ? |

| Capability | Inuit | X11 | Android / SurfaceFlinger | Windows / DXGI | Embedded GPU stack | LVGL | embedded-graphics | U8g2 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [F8](#F8) · `button` with children and click | [S](../../crates/inuit-crepus/src/inuit.rs#L781) | ? | ? | ? | ? | [P](../research/embedded-gpus.md?plain=1#L201) | ? | ? |
| [F10](#F10) · `input textfield textinput` value and literal or bound placeholder | [S](../../crates/inuit/tests/bar.rs#L69) | ? | ? | ? | ? | [P](../research/embedded-gpus.md?plain=1#L201) | ? | ? |
| [F13](#F13) · Plain text in the listed text tags | [S](../../crates/inuit-crepus/src/inuit.rs#L36) | ? | ? | ? | ? | [P](../research/embedded-gpus.md?plain=1#L201) | ? | ? |

| Capability | Inuit | Crepuscularity | FemtoVG | SWGL | TextKit | Android TextLayout | Fantom | DirectComposition |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [F2](#F2) · Indented template for supported elements | [S](../../crates/inuit-crepus/src/inuit.rs#L799) | [S](../research/rune.md?plain=1#L247) | ? | ? | ? | ? | ? | ? |
| [F6](#F6) · `list` inset, `section` literal header, `scroll` | [S](../../crates/inuit-crepus/src/inuit.rs#L799) | [S](../research/rune.md?plain=1#L247) | ? | ? | ? | ? | ? | ? |
| [F8](#F8) · `button` with children and click | [S](../../crates/inuit-crepus/src/inuit.rs#L781) | [P](../research/embedded-gpus.md?plain=1#L201) | ? | ? | ? | ? | ? | ? |
| [F10](#F10) · `input textfield textinput` value and literal or bound placeholder | [S](../../crates/inuit/tests/bar.rs#L69) | [P](../research/embedded-gpus.md?plain=1#L201) | ? | ? | ? | ? | ? | ? |
| [F13](#F13) · Plain text in the listed text tags | [S](../../crates/inuit-crepus/src/inuit.rs#L36) | [P](../research/embedded-gpus.md?plain=1#L201) | ? | ? | ? | ? | ? | ? |

## Format: attributes, bindings and control flow

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="F19"></a>F19 · IDs and generated row keys for single- and multi-child loops | [S](../../crates/inuit/tests/paths.rs#L23-L43) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/scroll_children.rs#L4-L10) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/a11y.rs#L208-L223) | ? | ? | ? | ? | ? |
| <a id="F20"></a>F20 · Control `label` and boolean or path `disabled` | [S](../../crates/inuit-crepus/src/inuit.rs#L426) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-headless/src/shortcut_tests.rs#L157-L202) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/interactivity.rs#L1418-L1492) | ? | ? | ? | ? | ? |
| <a id="F21"></a>F21 · View IR labels and targets, role, input type, form name, value, min/max/step, required and invalid | [S](../../crates/inuit-abi/tests/controls.rs#L219) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el/a11y/properties.rs#L24-L72) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/interactivity.rs#L5564-L5588) | ? | ? | ? | ? | ? |
| <a id="F22"></a>F22 · Dotted and indexed data paths | [S](../../crates/inuit-core/src/lower.rs#L1515-L1546) | ? | ? | ? | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L141) | ? |
| <a id="F23"></a>F23 · Literal and bound text parts | [S](../../crates/inuit-core/src/lower.rs#L1658-L1667) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/edit.rs#L667-L675) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/hello_world.rs#L17-L31) | ? | ? | ? | ? | ? |
| <a id="F24"></a>F24 · `@click` event strings with interpolation | [S](../../crates/inuit-core/src/lower.rs#L1577-L1610) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/on_key_tests.rs#L16-L20) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/uniform_list.rs#L22-L34) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L141) | ? |
| <a id="F25"></a>F25 · `@input` and `@change` retain names and arguments in IR; the Rust host dispatches declared edits on confirmation | [P](../../crates/inuit/tests/edit_handlers.rs) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/edit.rs#L675-L687) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/view_example/example_editor.rs#L59-L106) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L141) | ? |
| <a id="F26"></a>F26 · Rust and native Inauguration windows share name, argument count and single-use ticket checks for clicks and edits. The compiler does not check native callback signatures | [P](logic.md#a-tap-calls-a-declared-function) | ? | ? | ? | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L165) | ? |
| <a id="F27"></a>F27 · `if` and `else` on a path or its negation | [S](../../crates/inuit-core/src/lower.rs#L605-L611) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/secure_text.rs#L40-L56) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/a11y.rs#L169-L188) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L154) | ? |
| <a id="F28"></a>F28 · `for` over arrays with nested item scopes for display | [S](../../crates/inuit-core/src/lower.rs#L655-L706) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/tests/scroll_children.rs#L87-L101) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/a11y.rs#L207-L224) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L154) | ? |
| <a id="F29"></a>F29 · `match` in [display snapshots](../../crates/inuit-crepus/tests/expressions.rs) and [live paths with literal or wildcard arms](../screens.md#match-a-live-value) | [P](../../crates/inuit/tests/condition_methods.rs) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="F30"></a>F30 · Scoped `let` and `default` in [snapshots](../../crates/inuit-crepus/tests/expressions.rs) and [live scalar declarations](../screens.md#live-declarations), including match arms | [P](../../crates/inuit/tests/live_declarations.rs) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="F31"></a>F31 · [Crepus expressions in snapshots](../../crates/inuit-crepus/tests/expressions.rs); equality, numeric ordering, conjunction, negation and selected methods in live frames | [P](../../crates/inuit-core/src/lower.rs#L1252-L1344) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="F46"></a>F46 · Quoted bindings such as `disabled="{busy}"` | [S](../../crates/inuit-crepus/src/inuit.rs#L903-L917) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="F47"></a>F47 · Method condition `if {line.is_empty()}` inside a loop | [S](../../crates/inuit/tests/condition_methods.rs#L23-L39) | ? | ? | ? | ? | ? | ? | ? | ? |

| Capability | Inuit | Clay | Ghostty | Slint | Iced | Makepad | Xilem |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [F28](#F28) · `for` over arrays with nested item scopes for display | [S](../../crates/inuit-core/src/lower.rs#L655-L706) | ? | ? | [P](../research/supporting-crates-toolkits.md?plain=1#L300) | ? | ? | ? |
| [F31](#F31) · [Crepus expressions in snapshots](../../crates/inuit-crepus/tests/expressions.rs); equality, numeric ordering, conjunction, negation and selected methods in live frames | [P](../../crates/inuit-core/src/lower.rs#L1252-L1344) | ? | ? | [P](../research/supporting-crates-toolkits.md?plain=1#L298) | ? | ? | ? |

The [live declaration tests](../../crates/inuit/tests/condition_methods.rs)
compare `trim`, `upper` and character counts with the pinned evaluator and
check iteration scope, shadowing and refusals. A bare match pattern still
means literal text. Bind the subject explicitly inside the selected arm.

Live [F31](#F31) comparisons accept double-quoted strings on either side of
`==` and `!=`, as in `ready && state == "a&&b"`. Use UTF-8 directly or the
escapes `\"`, `\\`, `\n` and `\t` shared by Crepus and JSON. Single quotes,
raw control characters, other escapes and string ordering remain outside the
live subset. A quoted operand compares against strings and Boolean text;
missing or null becomes empty. Two bare paths keep typed equality. In numeric
ordering, a missing path or null sorts before every number, including negative
numbers, and two such operands compare equal. Live
[comparisons](../../crates/inuit/tests/condition_methods.rs) and
[button labels and actions](../../crates/inuit/tests/live.rs) preserve signed
and unsigned 64-bit integers written without a fraction or exponent. Other
numbers use floating point and can round differently from Crepus. Mixing a
number with a quoted string reports an unsupported expression.

| Capability | Inuit | Crepuscularity | FemtoVG | SWGL | TextKit | Android TextLayout | Fantom | DirectComposition |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [F23](#F23) · Literal and bound text parts | [S](../../crates/inuit-core/src/lower.rs#L1658-L1667) | [S](../research/rune.md?plain=1#L247) | ? | ? | ? | ? | ? | ? |
| [F24](#F24) · `@click` event strings with interpolation | [S](../../crates/inuit-core/src/lower.rs#L1577-L1610) | [S](../research/rune.md?plain=1#L247) | ? | ? | ? | ? | ? | ? |
| [F28](#F28) · `for` over arrays with nested item scopes for display | [S](../../crates/inuit-core/src/lower.rs#L655-L706) | [S](../research/rune.md?plain=1#L247) | ? | ? | ? | ? | ? | ? |

## Format: class utilities and variants

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="F32"></a>F32 · Padding, margin and directional edges | [S](../../crates/inuit-core/src/lower.rs#L1943-L1972) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-layout/src/style/setters.rs#L198-L211) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L998-L1004) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L117) | ? |
| <a id="F33"></a>F33 · Width, height, min, max, fill and fit | [S](../../crates/inuit-core/src/lower.rs#L1973-L1998) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-layout/src/style/setters.rs#L172-L187) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L998-L1000) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L117) | ? |
| <a id="F34"></a>F34 · Gap, direction, alignment and justification | [S](../../crates/inuit-crepus/src/inuit.rs#L215-L233) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-layout/src/style/setters.rs#L354-L378) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/hello_world.rs#L17-L26) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L117) | ? |
| <a id="F35"></a>F35 · Self alignment, wrap, hidden and overflow clip | [S](../../crates/inuit-core/src/lower.rs#L2103-L2106) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-layout/src/style/setters.rs#L354-L371) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/styled.rs#L290-L297) | ? | ? | ? | ? | ? |
| <a id="F36"></a>F36 · Typography: size, weight, family, alignment and inherited line height | [S](../../crates/inuit/tests/leading_clamp.rs#L111-L126) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-core/src/tok.rs#L121-L140) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/styled.rs#L732-L771) | ? | ? | ? | ? | ? |
| <a id="F37"></a>F37 · Foreground and background colors | [S](../../crates/inuit-core/src/lower.rs#L2053-L2057) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/render/image_tests.rs#L65-L70) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/styled.rs#L514-L543) | ? | ? | ? | ? | ? |
| <a id="F38"></a>F38 · Ordered side and corner radius utilities on boxes | [S](../../crates/inuit-core/src/lower.rs#L1883-L1886) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el/visuals/paint.rs#L46-L54) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui_macros/src/styles.rs#L1161-L1225) | ? | ? | ? | ? | ? |
| <a id="F39"></a>F39 · `hover:` styles | [S](../../crates/inuit/tests/live.rs#L382-L437) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el/visuals/interaction.rs#L8-L19) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/interactivity.rs#L902-L912) | ? | ? | ? | ? | ? |
| <a id="F40"></a>F40 · `active:` styles | [S](../../crates/inuit/src/pointer.rs#L180-L195) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el/visuals/interaction.rs#L22-L33) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/interactivity.rs#L1659-L1672) | ? | ? | ? | ? | ? |
| <a id="F41"></a>F41 · `focus:` styles | [S](../../crates/inuit/tests/keyboard.rs#L290) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/input/focus/group_ring_tests.rs#L310-L347) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/elements/interactivity.rs#L1359-L1369) | ? | ? | ? | ? | ? |
| <a id="F42"></a>F42 · `disabled:` styles | [S](../../crates/inuit-crepus/src/inuit.rs#L482-L486) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-kit-core/src/controls/date_picker/mod.rs#L287-L303) | ? | ? | ? | ? | ? | ? | ? |
| <a id="F43"></a>F43 · Adaptive variants by viewport or theme | [S](../../crates/inuit/tests/live.rs#L440-L554) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/window/color_scheme_macos_auto_tests.rs#L34-L65) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/colors.rs#L36-L43) | ? | ? | ? | [P](../research/vercel-native.md?plain=1#L123) | ? |
| <a id="F44"></a>F44 · `flexShrink` affects placement | [S](../../crates/inuit-layout/tests/shrink.rs#L19-L42) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/el/text_tests.rs#L177-L194) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/taffy.rs#L1009-L1014) | ? | ? | ? | ? | ? |
| <a id="F45"></a>F45 · Border classes without a background (repaired: border drawn over transparent fill) | [S](../../crates/inuit-scene/src/lib.rs#L240) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/paint/build/shadow_outside_tests.rs#L255-L290) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/window/style.rs#L69-L96) | ? | ? | ? | ? | ? |
| <a id="F48"></a>F48 · `leading` sets baseline spacing and measured height | [S](../../crates/inuit/tests/leading_clamp.rs#L93-L110) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-core/src/tok.rs#L135-L138) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/styled.rs#L767-L771) | ? | ? | ? | ? | ? |
| <a id="F49"></a>F49 · `truncate` and `line-clamp-1` add an ellipsis only on overflow | [S](../../crates/inuit/tests/leading_clamp.rs#L127-L150) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-el/src/el/text/wrap.rs#L368-L384) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/src/styled.rs#L163-L175) | ? | [P](../research/fabric.md?plain=1#L68) | ? | [P](../research/vercel-native.md?plain=1#L107) | ? |
| <a id="F50"></a>F50 · Placeholder ink uses the colour named by `placeholder:text-[#a6adc8]` | [S](../../crates/inuit/tests/bar.rs#L79-L88) | [P](https://github.com/anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune/src/runtime/selection/input_visual_line_tests.rs#L174-L183) | ? | [P](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/input.rs#L516-L526) | ? | ? | ? | ? | ? |

## Format: React as input

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="R1"></a>R1 · React source: single `.jsx` module to View IR | [P](../../crates/inuit/src/main.rs#L101) | ? | ? | ? | ? | [S](../research/fabric.md?plain=1#L99) | ? | [M](../research/vercel-native.md?plain=1#L10) | [M](../research/vercel-ui.md?plain=1#L14) |
| <a id="R2"></a>R2 · React props, `className`, inline styles including `minWidth`, `maxWidth`, `minHeight` and `maxHeight`, and ordered spreads (`null` and `false` add nothing) | [P](../screens.md#react-input) | ? | ? | ? | ? | [P](../research/fabric.md?plain=1#L78) | ? | ? | ? |
| <a id="R3"></a>R3 · Local function components, children, shorthand fragments and `React.Fragment` | [P](../../crates/inuit-crepus/tests/react.rs) | ? | ? | ? | ? | [P](../research/fabric.md?plain=1#L78) | ? | ? | [P](../research/vercel-ui.md?plain=1#L80) |
| <a id="R4"></a>R4 · Keyed `map` with one root per row and boolean `&&` | [P](../../crates/inuit-crepus/tests/react.rs) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="R5"></a>R5 · Named `onClick` and program-owned snapshots, no hooks | [P](../../crates/inuit-crepus/tests/react_updates.py) | ? | ? | ? | ? | [S](../research/fabric.md?plain=1#L124) | ? | ? | ? |

## Implementation and comparisons

| Capability | Inuit | Rune | Masonry | GPUI | gpui-ce | Fabric | Halcyon | Native UI | Vercel ui |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| <a id="T1"></a>T1 · Inauguration migration with both consumer gates (30 source files, Rust fallback remains) | [P](inauguration.md#inuit-draws-through-the-parts-that-pass-in-both-places) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="T2"></a>T2 · Matched language benchmarks (data, edits, springs, points, coverage from eight flattened glyph outlines, two static CPU paints, damage discovery for rectangles and glyphs, full and retained paints with fixed masks after edits, a 37-node layout without wrapping, reflow of three cached ASCII labels, two wrapping siblings in shared Rust layout and a fixed shrinking toolbar at seven widths and three scales) | [P](../../examples/bench-languages/run.sh#L2) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="T3"></a>T3 · GPUI and Rune comparison (first, steady and changed frames; not a full input replay) | [P](../benchmarks/renderers.md#december-24-comparison) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="T4"></a>T4 · Field editing written in Inauguration and compared with Rust | [S](../../crates/inuit-core/tests/inauguration.rs#L213) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="T5"></a>T5 · Colour packing, alpha and hex parsing written in Inauguration | [S](../../crates/inuit-core/tests/inauguration-color.rs#L121) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="T6"></a>T6 · Caller-owned scratch arena written in Inauguration | [S](../../crates/inuit-core/tests/inauguration-scratch.rs#L72) | ? | ? | ? | ? | ? | ? | ? | ? |
| <a id="T7"></a>T7 · Guest `inuit_edit` entry written in Inauguration and compared with Rust | [S](../../crates/inuit-abi/tests/inauguration-edit-entry-guest.rs#L33-L35) | ? | ? | ? | ? | ? | ? | ? | ? |

## Build order

This list orders open rows by consumer impact. The numbered cases below are acceptance checks, including regressions for operations already supported. Run the language and performance checks at each stage.

| Priority | Open Inuit rows | First proof to collect |
|---|---|---|
| P0 Phones | `I9` `A3` `W3` `W4` | Compose and cancel an edit across suspend and resume on real phones. |
| P0 Space | `W10` `D9` `L4` `F14` | Boot and replay a mixed-direction paragraph through the compositor with caller-owned storage and an undersized buffer. |
| P0 Desktop | `W5` `W6` | Replay a composed edit and a scale change on native Wayland, X11 and Win32 with physical GPUs. |
| P0 Evidence | `T1` `T2` `T3` | Identify linked Inauguration stages and compare both consumers with Rust before timing matching scenes. |
| P1 Drawing and motion | `D15` `N3` `W12` | Replay a custom stroked control, retarget it during movement and tie hit testing to confirmed presentation. |
| P1 Images and repaint | `D11` `D17` `D18` `D19` `D20` `D21` | Compare clipped, filtered and scrolled output with a full repaint, including translucent edges. |
| P1 Screen input | `F3` `F15` `F16` `F17` `F18` `F25` `F26` `F29` `F30` `F31` `R1` `R2` `R3` `R4` `R5` | Replay the same keyed state change through each grammar. Compare diagnostics as well as pixels and actions. |
| P2 Additional targets | `W7` `W8` `B3` `B4` | Check scanout and board limits on hardware. Separate backend parity from the Windows window milestone. |

Items 1–6 address the [desktop, phone and guest milestones](architecture.md#the-milestones). Each ID links to the existing implementation or its limit. References supply behavior to compare, not dependencies to add. For every new draw operation compare the same fixture on [both GPU paths](../../crates/inuit-gpu/tests/parity.rs#L48-L82) and [guest replay](../../crates/inuit-abi/tests/scene.rs#L137), including a [short buffer](../../crates/inuit-abi/tests/scene.rs#L192).

### Accessibility and layout regressions first

| Case | Done when | Reference |
|---|---|---|
| A. Same-name replacements [A5](#A5) | Replace a row with another of the same name at the same path. A retained accessibility action must never activate the replacement. Reordering the original item preserves its identity. | [Native UI keys](../research/vercel-native.md?plain=1#L136-L139) |
| B. Narrow rows [L15](#L15) | Compare with the same [GPUI row](../research/gpui.md?plain=1#L132-L141). Shrink eligible children to keep the word on the first line when their minima allow it. | [Taffy](../research/supporting-crates-toolkits.md?plain=1#L79) |
| C. About licences [L12](#L12) | Draw a full licence with surrounding controls directly under the root and two stacks deep. Check short storage separately. | [Clay arena lifetime](../research/guest-memory.md?plain=1#L36) |
| D. Paragraphs [L11](#L11) | Compare line breaks for the same paragraph bound in a loop and written literally at 412 pt, with identical boundaries. | [Wrapping](../research/gpui.md?plain=1#L129) |

### Consumer integration gates

| Priority and capability | Done when | Reference |
|---|---|---|
| 1. Space compositor and device [W10](#W10) | Boot the guest, display both states of each fixture through the compositor, consume exported pages before reuse and compare device output with software. | [Guest lifetime](../research/guest-memory.md?plain=1#L61), [Space fixture](architecture.md?plain=1#L452) |
| 2. Linux [W5](#W5) | Present, resize and reconnect a Wayland and an X11 window. Replay focus, keys, wheel and a composed edit in each. | [Presentation](../research/presentation.md?plain=1#L47), [input](../research/text-input.md?plain=1#L88) |
| 3. Windows [W6](#W6) | Show the same screen on Win32 with Vulkan and software. Preserve selection through DPI and swapchain changes. | [Windows graphics](../research/windows-graphics.md?plain=1#L37) |
| 4. iOS [W3](#W3) | On simulator and hardware, edit, scroll, rotate and resume with the same field and event stream. | [Phone cases](phones.md#what-was-checked-and-what-was-not), [UIKit input](../research/text-input.md?plain=1#L126) |
| 5. Android [W4](#W4) | On a physical GPU, edit a field, fling the list, destroy and recreate the surface, then resume without a lost edit. | [Surface lifetime](../research/android-graphics.md?plain=1#L38) |
| 6. Composition on all hosts [I9](#I9) | Replace a selection, revise preedit, cancel, then commit once. The candidate window, marked range and caret agree after scrolling. | [Portable caret replay](../../crates/inuit/tests/textarea.rs#L11), [five host contracts](../research/text-input.md?plain=1#L67) |

### Requested work

| Priority and capability | Done when | Reference |
|---|---|---|
| 7. Gradients and shadows [D4](#D4) [D5](#D5) | Match stop colors, alpha and shadow falloff on fractional rounded boxes at two scales. | [GPUI](../research/gpui.md?plain=1#L72), [Rune](../research/rune.md?plain=1#L57) |
| 8. Rounded clips [L8](#L8) | The [host and guest ABI test](../../crates/inuit-abi/tests/action_at.rs#L68) checks pixels and taps against both scrolling arcs at 1×, 1.25× and 2×. Two translucent buttons overlap inside the clips. Neither paints or fires when the clips are disjoint. | [WebRender and Vello](../research/clipping.md?plain=1#L58) |
| 9. Group transforms [D13](#D13) | Rotate and scale nested groups. Inverse hits, clipping, caret and accessible bounds follow the drawn positions. | [Flatland](../research/fuchsia-flatland.md?plain=1#L34), [Fabric](../research/fabric.md?plain=1#L138) |
| 10. Custom elements [D14](#D14) | A program supplies measurement, drawing, input and semantics for a new control. Its scene replays without host pointers. | [Masonry](../research/masonry.md?plain=1#L24), [Halcyon](../research/halcyon.md?plain=1#L258) |
| 11. Filters and opacity [D11](#D11) [D12](#D12) | Blur samples beyond damage bounds. A half-transparent group blends once even where children overlap. | [WebRender](../research/webrender.md?plain=1#L168), [Impeller](../research/impeller.md?plain=1#L124) |
| 12. Element shaders [D15](#D15) | A bounded effect sees only declared textures and uniforms. A matching processor implementation draws the guest fixture. Reject unsupported effects before publishing. | [Halcyon](../research/halcyon.md?plain=1#L167), [Makepad](../research/supporting-crates-toolkits.md?plain=1#L456) |
| 13. Inauguration migration [T1](#T1) | Integrate the compared implementations before retiring their Rust counterparts. Gate floating-point stages on bit parity, C calls and guest soft float. Retire Rust per stage only after both consumers pass. | [Seven steps](inauguration.md?plain=1#L440), [comparison gate](inauguration.md?plain=1#L463) |
| 14. Zig, Rust and Inauguration [T2](#T2) | The [wrapped column](../../examples/bench-languages/wrapped.rs) uses each [cached reflow kernel](../../examples/bench-languages/reflow.rs) inside Rust layout for two siblings at ten widths. The [37-node screen](../../examples/bench-languages/layout.rs) still excludes wrapping. Contextual reshaping remains outside timing. The retained paint check shares Rust damage and fixed masks. The [mask check](../../examples/bench-languages/mask.rs) starts after flattening and stops before packing. The [discovery check](../../examples/bench-languages/discover.rs) compares three fixture scans with production damage before painting is timed. Measure peak memory separately from buffer capacities, mismatches and timing distributions. | [Current method](../../examples/bench-languages/report.md), [frame stages](../../crates/inuit/examples/bench.rs#L64) |
| 15. GPUI and Rune comparison [T3](#T3) | Extend the [companion runs](../benchmarks/renderers.md#repeat-the-320-row-trace) to matched fonts and scripted actions. Check pixels and event lines first. Time cold start, warm edit, scroll, submission and completion separately on the same machine. | [Rune fixture](../research/rune.md?plain=1#L239), [GPUI harness](../research/gpui.md?plain=1#L175) |
| 16. Unchanged Crepus [F3](#F3) | Run paired JSX and indented fixtures for every tag, attribute, utility and state in the pinned grammar. Compare pixels, tree, diagnostics and events with native IR where it preserves the feature. | [Parser paths](logic.md?plain=1#L19), [IR losses](architecture.md?plain=1#L482) |
| 17. Components and includes [F15](#F15) [F16](#F16) | Both spellings of SwitchRow match the inline control with scoped props, slots and events. Reject cycles and unknown props. | [General fixture](logic.md?plain=1#L92), [Native templates](../research/vercel-native.md?plain=1#L154) |
| 18. Program bindings [F25](#F25) [F26](#F26) | Resolve declared input, change and click signatures. One tap changes General once in Rust and TypeScript. Reject stale calls and missing handlers. | [Dispatch](logic.md?plain=1#L53), [Native checks](../research/vercel-native.md?plain=1#L165) |
| 19. Expressions and branches [F29](#F29) [F30](#F30) [F31](#F31) | Compare scoped declarations, matching arms and computed results against the pinned evaluator. Include nested loops, shadowing and errors. | [Crepus evaluation](../../crates/inuit-crepus/src/lib.rs#L50), [Slint bindings](../research/supporting-crates-toolkits.md?plain=1#L298) |
| 20. React input [R1](#R1) [R2](#R2) [R3](#R3) | Lower a React screen with component props, spreads, fragments, classes and styles to the same visible tree as the Crepus fixture. Keep JavaScript out of the guest. | [Fabric render and commit](../research/fabric.md?plain=1#L78) |
| 21. React updates [R4](#R4) [R5](#R5) | Reorder keyed rows, hide a sibling and dispatch a callback. Preserve focus on the same item and render the new state once. | [Fabric events](../research/fabric.md?plain=1#L124), [Native keys](../research/vercel-native.md?plain=1#L136) |
| 22. Embedded and raw content [F17](#F17) [F18](#F18) | Compare an embed, literal raw text and a raw fragment with their Crepus output. Diagnose constructs that require an unavailable host surface. | [Node boundary](../../crates/inuit-crepus/src/inuit.rs#L91), [host content](../research/rune.md?plain=1#L254) |
| 23. Direct scanout [W7](#W7) | On an owned display, test and commit a real buffer, wait for its flip, release only the previous buffer and recover from session loss. | [Smithay and wlroots](../research/linux-drm-compositors.md?plain=1#L75) |
| 24. 3D objects [D16](#D16) | A bounded element draws intersecting triangles with depth, perspective and clipping in front of a 2D background. Compare a fixed camera on both consumers. | [Halcyon's separate 3D module](../research/halcyon.md?plain=1#L171) |

### Remaining gaps by effect on the screen

| Priority and capability | Done when | Reference |
|---|---|---|
| 25. Shaping and reading order [D9](#D9) [L4](#L4) | Match joined Arabic, combining marks, ligatures and mixed-direction line breaks, including cluster offsets and fallback faces. | [HarfBuzz and Parley](../research/text-input.md?plain=1#L36) |
| 25a. Other colour glyph formats [D21](#D21) | [Software and Metal agree](../../crates/inuit/tests/colour.rs) on COLR v0, CBDT PNG, gzip SVG and `sbix` JPEG. Extend that comparison to COLR v1 paint graphs and other strikes while preserving [on-demand loading](../../crates/inuit/src/lib.rs#L3777-L3793). | [Rive glyph images](../research/rive-renderer.md?plain=1#L161-L162), [GPUI first use](../research/gpui.md?plain=1#L87-L93) |
| 26. Grapheme editing [I8](#I8) | Caret, selection and deletion respect combining marks and joined emoji. Test both visual directions and guest byte offsets. | [Clusters and graphemes](../research/text-input.md?plain=1#L15) |
| 27. Assistive technology [A3](#A3) [A4](#A4) [F21](#F21) | Expose image alternatives, control relationships, range, required state and edits on each host. Screen-reader activation targets the right row after reorder. | [AccessKit](../research/supporting-crates-drawing.md?plain=1#L394), [UI Automation](../research/windows-graphics.md?plain=1#L237) |
| 28. Multiline fields [F11](#F11) | Wrap, insert a newline, move vertically and scroll the selection and composing range into view. | [Paragraph reflow](../research/text-input.md?plain=1#L48) |
| 29. Flex shrink [L1](#L1) [F44](#F44) | Unequal factors distribute a deficit, respect minima and remeasure affected text without overlap. | [Taffy](../research/supporting-crates-toolkits.md?plain=1#L79), [Halcyon](../research/halcyon.md?plain=1#L230) |
| 30. Inline runs [F14](#F14) | [Nested weight, family and color](../../examples/inline/paragraph.inui) share a baseline per line. [Tests](../../crates/inuit/tests/inline.rs) check wrapped bounds and disjoint selections. [The guest follows span sizes, variable weights, widths and spacing across wraps and focus](../../crates/inuit-abi/tests/rtl_marks.rs#L24-L80) but still uses one font family. | [Parley](../research/supporting-crates-toolkits.md?plain=1#L161) |
| 31. Adaptive classes [F43](#F43) | [Five width thresholds](../../crates/inuit/tests/size.rs) and explicit light or dark appearance apply before hover and disabled styles. | [Class precedence](../screens.md#adaptive-classes), [live controls](../../crates/inuit/tests/live.rs#L440-L554) |
| 32. Vector paths [D3](#D3) | Fill holes under both winding rules and stroke curves with joins and caps at multiple scales. | [Impeller](../research/impeller.md?plain=1#L94), [Vello](../research/vello-sparse-strips.md?plain=1#L83) |
| 33. Grid [L2](#L2) | [Fixed and flexible tracks and spans](../../crates/inuit/tests/grid.rs) draw with directional gaps. [Content tracks](../../crates/inuit-layout/tests/layout.rs) wrap like standalone text at the resolved width. | [Grid subset](architecture.md#grid-tracks-and-placement) |
| 34. Node motion [N2](#N2) [N3](#N3) | Retarget by identity at predicted display time, preserve velocity through missed frames and hit the sampled position. | [Rune and Core Animation](../research/animation.md?plain=1#L21) |
| 35. Display feedback [W12](#W12) | Track submit, release and display separately. Record dropped frames and unknown timing without inventing a timestamp. | [Presentation](../research/presentation.md?plain=1#L49) |
| 36. Window damage [D17](#D17) | [Wayland](linux-display.md#wayland-window) repairs missed changes when a slot returns. [Both files match full paints](../../crates/inuit-window/src/linux/wayland/desktop/tests.rs) after a translucent glyph moves and releases arrive out of order. Extend damage beyond software presentation. | [WebRender](../research/webrender.md?plain=1#L134) |
| 37. Scroll tiles [D18](#D18) | Reuse content tiles during scroll, repaint changed rows and invalidate affected neighbors under a blur. | [WebRender](../research/webrender.md?plain=1#L85) |
| 38. Occlusion [D19](#D19) | Extend conservative culling to partial spans while preserving antialiased edges, translucent overlaps and filtered output. | [Chromium](../research/chromium-viz.md?plain=1#L70), [Vello](../research/vello-sparse-strips.md?plain=1#L61) |
| 39. PNG coverage [D7](#D7) | Interlaced and 16-bit RGBA match libpng. Packed grayscale and palette rows match the original pixels in both orders, including transparency. | [Packed rows](../../crates/inuit-image/src/png.rs#L507-L574), [pixel comparisons](../../crates/inuit-image/tests/png.rs) |
| 40. Embedded presentation [W8](#W8) | Show a clipped, scrolling fixture on a board with measured peak storage for pixels, pitch, masks and scratch. | [Board budget](../research/embedded-gpus.md?plain=1#L236) |
| 41. GLES fallback [B4](#B4) | On a GLES-only board, present the parity fixture and fall back to the processor when required formats are absent. | [EGL and GLES](../research/embedded-gpus.md?plain=1#L117) |
| 42. Direct3D alternative [B3](#B3) | If Windows needs a second accelerated backend, run the same scenes through DXGI and separate pacing from resource fences. | [Direct3D tradeoffs](../research/windows-graphics.md?plain=1#L86), [GPUI](../research/gpui.md?plain=1#L107) |
| 43. SVG pictures [D20](#D20) | [Picture tests](../../crates/inuit-image/tests/svg.rs) compare the multicolour icon with librsvg at two scales and check viewBox placement. Pictures and glyphs honor all nine root alignments with `meet` or `slice`, or stretch with `none`. The host caches pages at the current scale. [Caller-owned SVG masks](../../crates/inuit/tests/image_href.rs) support tint changes at replay; template pictures remain multicolour. | [Masonry](../research/masonry.md?plain=1#L81), [GPUI](../research/gpui.md?plain=1#L94) |
