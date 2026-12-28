# GPUI source compatibility

For a single-window Rust view, keep `use gpui::...` and replace the `gpui` dependency in the application's `Cargo.toml` with a path to this checkout:

```toml
gpui = { package = "inuit-gpui", path = "../inuit/bindings/gpui" }
```

Run the application normally for an Inuit desktop window. To draw one software frame instead, run `INUIT_GPUI_PNG=frame.png cargo run`. Set `INUIT_GPUI_FONT` to a TTF or OTF path to override font discovery (macOS system font, common DejaVu Sans or Segoe UI paths).

Add `features = ["quarter-pixel-text"]` to the dependency to opt into quarter-pixel horizontal text placement in both modes. Inuit can then cache up to four masks per outline instead of one. The default stays at whole pixels. Font hinting and blending still follow Inuit.

In both modes the binding uses `Host::with_aligned_baselines()` for plain text. It rounds the top of each text block to a device pixel, keeps fractional line spacing and rounds each baseline down after centering the font's ascent and descent. Other Inuit hosts keep their existing placement by default.

Add `features = ["gpui-wrap"]` to use GPUI 0.2.2-style line breaks for plain left-to-right labels. The binding fits the shaped paragraph, including spaces, before moving words or splitting long words. You can combine this with `quarter-pixel-text`. By default Inuit keeps its own line breaks.

The comparison target is Linux. The binding shapes common Latin punctuation pairs in separate spans where Linux GPUI does, so `->` stays two glyphs even in a font with an arrow ligature. This covers a subset of Unicode line breaks. Inuit keeps a combining mark with its base and treats CRLF as one hard break. GPUI can split a mark or give the carriage return a width. Reordered text, inline spans, letter spacing and line clamps keep Inuit's original behavior.

`Application::run` calls the launch closure once. `open_window` builds one entity with `cx.new`, calls `Render::render`, and converts nested `div()` and string children to Inuit View IR. Inuit lays out and paints that scene. The binding supports window size and title, pixel dimensions, row and column stacks, gaps, alignment, padding, colors, text sizes, borders, rounded corners and selected spacing presets. See `src/lib.rs` for the exact methods.

`bg`, `text_color` and `border_color` accept `rgb`, `rgba` and `hsla` in any order. The last call for each property wins. `hsla(h, s, l, a)` clamps each channel to 0 through 1. Hue is measured in turns, so both endpoints give red at full saturation and half lightness. On `Hsla`, `alpha` replaces alpha and `opacity` multiplies it. Both clamp their argument.

Convert with `Hsla::from(rgb(0x336699))` or `color.to_rgb()`. Like [GPUI 0.2.2](https://docs.rs/crate/gpui/0.2.2/source/src/color.rs), `u32::from(rgba_color)` truncates channels. For painting, Inuit rounds each channel to the nearest byte before blending, so translucent pixels can differ from GPUI.

Padding accepts `px()` and `rems()` lengths. `p` sets all four edges, `px` and `py` set an axis, and `pl`, `pr`, `pt` and `pb` set one edge. The last call affecting each edge wins, including presets. For example, `.px_4().p(px(3.))` leaves 3 px on every side, while `.p(px(3.)).px_4()` leaves 1 rem on the left and right.

Margins reserve space outside the box. Use `m` for all edges, `mx` and `my` for an axis, or `ml`, `mr`, `mt` and `mb` for one edge. The last call on each edge wins. For example, `.m(px(3.)).mx(rems(0.5)).ml(px(0.))` leaves no left margin, half a rem on the right and 3 px above and below.

Use nonnegative `px()` and `rems()` margins. Unlike GPUI, Inuit rejects negative margins when reading the scene. If fixed children and their margins exceed the available space, `justify_end()` starts them at the leading edge instead of shifting them backwards as GPUI does.

Run `cargo run --manifest-path bindings/gpui/counter/Cargo.toml` from the Inuit root for a two-button example. Give each clickable div a unique nonempty string `id`. Each div containing both the press and release receives a click, even if the pointer left it in between. Overlapping divs run front to back (later siblings first, children before parents). Each div's `on_click` listeners run in registration order. `cx.stop_propagation()` finishes the current div and skips the rest of the hit list.

`hidden()` removes a div from layout, including its gap. Its own tab stop and key listeners remain, but its descendants leave the focus route. `flex()` restores display without changing an explicit row or column direction. `visible()` alone does not undo `hidden()`.

`invisible()` keeps the space but suppresses paint, pointer targets, tab stops and listeners throughout the subtree. Screen readers skip its text, including when naming a visible ancestor button. A focused handle inside still routes keys to visible ancestors. `visible()` reverses `invisible()` on the same div, but cannot reveal a child under an invisible parent. Display and visibility each follow the last setting on that div.

Call `cx.notify()` after changing the view. Listeners see live state and focus. Queued mouse clicks share the current render, so focusing the second target cannot activate a replacement created by the first click. When a resize arrives with a mouse press, hit testing uses the previous viewport and its listeners until the binding refreshes the scene. Synthetic `Input::Tap` actions instead refresh immediately, even in a batch. Keyboard and accessibility activation address one ID rather than the pointer hit list.

A key that moves focus or calls `cx.notify()` can change the click targets. The binding draws that update first and requests another frame for the next physical click and remaining input, even if no more input arrives. This boundary is the host draw, not confirmation that pixels reached the display. The host supplies one viewport per batch, so intermediate sizes and exact resize timing are unavailable.

For keyboard input, store a `cx.focus_handle()` in the view and attach `.track_focus(&handle)` to one div. Call `window.focus(&handle)` for initial focus. Otherwise the view starts unfocused. A left mouse press or tap focuses the frontmost tracked div under the pointer, even without an ID or any click listeners in the view. Releasing elsewhere keeps focus.

As in GPUI 0.2.2 on X11, Tab does not move focus automatically. In an `on_key_down` listener on a target or its ancestor, handle `event.keystroke.key == "tab"`. Call `window.focus_prev()` if `event.keystroke.modifiers.shift` is set, otherwise `window.focus_next()`. Without a focused target neither key reaches a listener. Calling the methods directly starts at the last or first stop, respectively.

Use `cx.focus_handle().tab_index(2).tab_stop(true)` with `track_focus`, or `div().id("name").tab_index(2)` without a handle. An explicit handle takes precedence over div settings. A handle's index alone does not enable a stop. On an indexed div with a unique string ID, `.tab_stop(false)` skips the div during traversal but keeps its position when focused by pointer. An indexed div without a handle or ID has no stop of its own. Stops follow signed index order, break ties in tree order and wrap in both directions.

An indexed div without an explicit handle keeps focus while its ID and named ancestors remain in the view, even when temporarily excluded from traversal. Removing that path breaks continuity. Recreating it does not restore focus. An explicit handle can resume receiving keys when the view tracks it again, unless focus moved elsewhere.

Use `.tab_group()` to prefix each descendant's tab order with the div's index (default zero). Groups can nest. A stop at `2` comes before `2, -1`, and children of groups with the same index can interleave. The group's own handle stays in its parent's order. Grouping alone does not make the div focusable. Use unique IDs across the window; groups do not scope IDs.

Click-only views without tracked handles or key listeners keep Inuit's native button navigation. In those views Tab and Shift+Tab select buttons for Enter or Space to activate. This differs from GPUI 0.2.2 on X11. A pointer click alone does not select a button for keyboard activation.

`.capture_key_down(cx.listener(...))` runs from the root to the focused div. Then `.on_key_down(cx.listener(...))` bubbles back from that div to the root. Listeners on the same div run in registration order within each phase. `cx.stop_propagation()` skips all remaining listeners for that key, including the bubble phase if called during capture. Moving focus redraws the view after the key and affects the next key. Focusing the same handle does not request a redraw. Call `cx.notify()` for other view changes.

On macOS, registering either kind of key listener reserves plain Escape for the view. It reaches listeners as `"escape"` along the normal focus path. Without focus it does nothing. A window with no key listeners quits on plain Escape, even if it tracks focus or handles clicks.

By default the adapter translates single printable ASCII characters, navigation and editing keys, and command chords supplied by Inuit. Modifier information depends on the native backend. Key-up, physical key codes in the application API and IME integration are unsupported.

The experimental `linux-key-origin` feature routes physical non-ASCII Linux keys separately from text edits. A German `ö` key reports `;`, while French dead diaeresis followed by `o` reports `odiaeresis`. On the first prefix the window reads a Compose table using `LC_CTYPE` with a `C` fallback. Without a table, dead acute followed by `e` reports plain `e`. This leaves Inuit's text edits unchanged. Only sequences recognized by Inuit's prefix handling are covered, not arbitrary custom Compose sequences. Untagged non-ASCII commits stay text. This does not add a Wayland input-method client.

Each auto-repeat delivers another key-down. As in GPUI 0.2.2, `KeyDownEvent.is_held` is `true` for Wayland timer repeats and `false` for X11 repeats. Initial presses and presses after release report `false`. Other hosts still report `false`; their upstream behavior has not been verified.

Pressing a clickable div keeps its background color, as in GPUI 0.2.2. Native Inuit buttons still darken by default.

Text and listener changes retain the screen. Changing styles, IDs or children replaces the document and resets Inuit control focus and pointer state. A press follows the div's ID and named ancestors through temporary movement, hiding or listener changes. Anonymous wrappers do not count. Moving keyboard focus does not cancel or transfer a press. Release must hit the same path with an active listener. Removing a path cancels that target. Finger scrolling or a rejected scene cancels the whole press. If the caller handles a rejected document and continues drawing, the last accepted view keeps its indexed focus and tab order. The native window loop propagates the error instead of retrying.

Unlike GPUI 0.2.2 on X11, leaving the window cancels a press even if the pointer returns. A viewport or scale change also cancels a press begun with key routes, even when the button stays under the pointer. The native window, font, glyph cache and explicit focus handle stay in place. Only a matching `track_focus` in the current view receives keys.

Reading `window.viewport_size()` during the first render keeps the view live on resize, even if its first button appears only at a different size. Without that read, click listeners or key routes, the desktop window lays out the initial snapshot on resize. Reading the size only in the window builder does not keep the view live. PNG output always renders once.

The window starts at 16 px per rem. `window.set_rem_size(px(20.))` changes the base font, `rems()` lengths and presets for spacing, size, text and corner radius. Explicit `px()` values and border widths stay fixed. As in GPUI 0.2.2, the default line height is 1.618034 times the effective font size.

Labels inherit `.font_weight(FontWeight::SEMIBOLD)` and `.line_height(px(24.))` independently. The last setting on a div wins. `rems(1.5)` uses the window's rem size at the end of render; `relative(1.5)` uses each label's own font size. `phi()` restores the default ratio. Fractional line spacing is preserved, including absolute heights of 2 px or less and ratios above 2.

Use a variable font such as `examples/fonts/Geist[wght].ttf` to see different weights. A single static face cannot supply other weights. Inuit accepts whole weights from 1 through 1000, including the nine named weights from `FontWeight::THIN` to `FontWeight::BLACK`.

The binding uses `Host::with_device_layout()`. After fractional measurement, Inuit rounds each child's offset in device pixels and adds it to the placed parent. It sizes each box from the original screen edges. Paint, clips, accessibility and hit testing use those same boxes. Other hosts keep fractional layout by default. See [GPUI's layout pass](https://docs.rs/crate/gpui/0.2.2/source/src/taffy.rs) and [Taffy's rounding rules](https://docs.rs/taffy/0.9.0/src/taffy/compute/mod.rs.html).

This is a source subset, not GPUI binary compatibility. `open_window` blocks until close or PNG completion and returns `Result<(), String>`. A second window fails. `Bounds::centered` passes the size only; the desktop controls placement and activation (`activate` has no effect). `ClickEvent` carries no payload. There are no async tasks, actions, custom painting or GPUI macros. Unsupported methods fail to compile. Layout and fonts follow Inuit; `flex_1` sets grow and shrink to 1 with a 0% basis in definite, nonwrapping, nonscrolling stacks. `border_dashed()` uses Inuit's dash spacing and `shadow_lg` uses a single shadow.

`min_w` replaces the automatic minimum, including when set to zero. A preferred `w` caps the automatic minimum without fixing the final share. Ordinary divs shrink by default. Use `flex_none()` to keep a sibling at its own size even when the row overflows.

## Check the adapter

From the Inuit root, run `cargo test --manifest-path bindings/gpui/Cargo.toml`. The standalone crate's integration test renders an original view using the bundled Geist font, decodes its PNG and checks the viewport, text, swatch colors, gap and single-window limit.

For an external source check, use `examples/hello_world.rs` from the published `gpui` 0.2.2 crate as a Rust 2024 application's `src/main.rs`. Change only the manifest dependency as above. The expected 500 × 500 picture has a blue frame, white “Hello, World!” and six swatches in red, green, blue, yellow, black and white order on gray. The example source is not vendored here.
