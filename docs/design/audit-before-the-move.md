# Before Inuit moves to Inauguration

Fix the arena and the empty wrapping row before using Rust as the reference. The first exposes invalid typed values through a safe interface. The second can stop Space on a perfectly ordinary empty list. For the first migration step, make replay retain edits across fields before comparing the two commands.

This is a source review of `f16cc4e`. Examples below are traces through the code, not executed tests. **Rust** means correct the reference and pin the example before moving that part. **Inauguration** means preserve the observable result and leave the machinery behind. Locations are relative to `crates/`; `crate/file.rs` abbreviates `crate/src/file.rs`. Each finding counts once, against the first crate cited.

## Ranked findings

1. **Rust · invalid memory values.** `inuit-core/scratch.rs:90–110,126–134,168–178` makes a `&mut [T]` over arbitrary bytes before initializing `T`. Alignment and length do not make zero bytes valid references. Even `ScratchVec<Node>` reserves slots containing strings this way (`lower.rs:68`). Reserve `MaybeUninit<T>`, write each slot, and expose only the initialized prefix. Use initialized fills for fixed arrays. Keep the checked byte multiplication. **Repaired in `Initialize scratch values before exposing them and handle arena limits` and in `Keep the arena from exposing typed storage before it is written`: vectors, copies, layout and raster arrays, and no typed storage is exposed before it is written. A cache reads back what it holds through `Scratch::retain`.**
2. **Rust · guest stops.** `inuit-layout/lib.rs:641–650,669,681–695,886–890` appends an empty line for a width-constrained wrapping row with no children, then forces its count to one. `main_of(0)` indexes empty slices. An empty `forEach` suffices. Delete `count.max(1)`; zero gaps and an empty range already work. The freestanding panic handler loops forever (`inuit-payload/lib.rs:18–22`). **Repaired in `Keep an empty wrapping row from stopping a guest`.**
3. **Rust · wrong field edited.** `inuit/fields.rs:88–103,179–192,327–329` moves the focus ring by path but retains the editor by local key. Tab between two groups' `#0` inputs and typing still changes the first binding. `lib.rs:946,975–983` also refocuses by key, and `inuit-core/lower.rs:458–460` can draw both carets. Match the editor and refocus by path, and gate the keyed caret by `focusPath` when supplied. Preserve key-only guest contexts. **Repaired in `Match the editor of a field and its refocus by path` and `Gate the keyed caret by focus path`: the editor follows the ring by the path of its input, a live screen finds the field again by path after new data, and the reader gives the caret it keeps by key only to the input that `inuit.focusPath` names when the context supplies one, while a context that keeps nothing but `inuit.fields` draws as before. `crates/inuit/tests/editing.rs` types into the second of two inputs that share a key, and a test of the reader checks where their carets are drawn.**
4. **Rust · replay loses data.** `inuit/main.rs:197–204,232–248`, `fields.rs:314–328,489–495` and `pointer.rs:208–210` defer binding and rebuilding after edits and presses. Typing into A then B replaces A's editor before saving A; the final picture contains only B's edit. Bind each edit to the persistent context and refresh the frame before the next dependent step, as focus already does at `main.rs:215–220`. Press-up must see press-down's layout. **Repaired in `Keep every edit of a script and redraw before the next step`: before each step, `inuit render` writes the text of the focused field into the context it keeps, and after each step that changed the screen it reads the screen again, so a press, a release, a tap or an edit that follows sees the layout as it was drawn. `crates/inuit/tests/scripts.rs` edits two fields in turn and taps a button where a long text has moved it.**
5. **Rust · edits go to the wrong object.** `inuit-core/lower.rs:296–300,449–459,696–710` resolves `item.label` in a loop but stores the unexpanded binding. `inuit/fields.rs:321,364–394` writes to root `item.label`, leaving `rows[1].label` unchanged. Keep the collection path and position in the scope and resolve the editable address there, including outer scopes. Keep the display key separate. **Repaired in `Write the edit of an input in a loop to its own item`: a scope keeps the path of its item in the context, as `groups[0].rows[1]`, and the binding of an input is resolved through the open scopes to that path. The key of a node in one loop is unchanged. `crates/inuit/tests/editing.rs` edits the second row of a loop and an input of a loop inside a loop.**
6. **Rust · repaint erases unchanged pixels.** `inuit-soft/lib.rs:107–132,184–199,215–236` intersects the solid span with damage, then extends it using only the record clip. On row 5 of a 100×40 opaque box at the origin with radius 10, damage at x=40..60 lets the fill reach back to x=20. A foreground mark at x=25 gets erased and is outside its own replay. Bound both extensions by `x0..x1`, then compare the whole target against a fresh paint. **Repaired in `Keep a fill painted again inside the rows and columns of the damage`.**
7. **Rust · truncated glyphs.** `inuit-text/atlas.rs:151–194,214–216` checks page height before wrapping to the next row. On an 8×8 page a 7×6 mask followed by a 3×4 mask puts the latter at y=6. Two rows are silently skipped and the incomplete mask is cached. Wrap first, then check vertical room and start a new page if needed. **Repaired in `Start a new page of the atlas when a mask does not fit under its row`.**
8. **Rust · retry cannot succeed.** `inuit-abi/lib.rs:535–543,558–560`, `cache.rs:196–209` and `inuit-scene/lib.rs:159–169,211–228` cap records at 32 per node plus 64. A root and one label get 128 slots even for 150 visible glyphs. More scratch never changes that cap. Size both paths from placed glyph counts plus a checked upper bound for boxes, pictures and field decorations. Let arena allocation report total bytes needed.
9. **Rust · Metal waits on unsubmitted work.** `inuit-gpu/metal.rs:190–203,221–243,308–312,330,352` saves the command buffer in the ring before texture creation can fail. That error skips `endEncoding` and commit, yet the next visit waits for completion. Prepare textures before registering the slot, and end encoding before propagating errors. The wait is evident in source; its driver outcome was not tested. **Repaired in *Metal keeps a failed frame out of the ring and ends its encoding*.**
10. **Rust · translucent text differs across backends.** `inuit-soft/lib.rs:309–315,349–351` and `inuit-gpu/paint.comp:23–24,68–70` multiply glyph coverage by ink alpha before `blend` does it again. A full white mask at alpha 128 over black gives 64 instead of Metal's 128 (`paint.metal:96–101`). Pass the raw mask to both blends. Check a placeholder against the expected channel, not just software against Vulkan.
11. **Rust · controls share a path.** `inuit-core/lower.rs:275–282,295–301,320–334` restarts child indices at each expansion. A two-child loop generates `#0` and `#1` under the same parent on every iteration. Even full-path activation can select the first row (`inuit/lib.rs:990–998`). Include the iteration and body position in expanded paths, and disambiguate conditional children from siblings. Preserve existing unique paths and single-child `items[1]` keys. **Repaired in `Give every child of a loop and of a conditional a key of its own`: a child of a body with several children is named `rows[1].#0`, and a child of a conditional takes the name of the conditional's own place and its own, as `#1.#0`, only when a sibling or an earlier conditional's child has the name it would otherwise take. Keys and paths that were unique stay as they were, and the spelling is in `README.md` and `architecture.md`. `crates/inuit/tests/paths.rs` checks the names and that no two nodes of an example screen share a path. `Name the items of a loop inside a loop from where its list lies` and `Keep the name a conditional chose for a conditional under it` close the two ways a nested loop or a nested conditional still shared a name.**
10. **Rust · translucent text differs across backends.** `inuit-soft/lib.rs:309–315,349–351` and `inuit-gpu/paint.comp:23–24,68–70` multiply glyph coverage by ink alpha before `blend` does it again. A full white mask at alpha 128 over black gives 64 instead of Metal's 128 (`paint.metal:96–101`). Pass the raw mask to both blends. Check a placeholder against the expected channel, not just software against Vulkan. **Repaired in `Apply the transparency of glyph ink once in the processor and Vulkan`.**
11. **Rust · controls share a path.** `inuit-core/lower.rs:275–282,295–301,320–334` restarts child indices at each expansion. A two-child loop generates `#0` and `#1` under the same parent on every iteration. Even full-path activation can select the first row (`inuit/lib.rs:990–998`). Include the iteration and body position in expanded paths, and disambiguate conditional children from siblings. Preserve existing unique paths and single-child `items[1]` keys. **Repaired in `Give every child of a loop and of a conditional a key of its own`: a child of a body with several children is named `rows[1].#0`, and a child of a conditional takes the name of the conditional's own place and its own, as `#1.#0`, only when a sibling or an earlier conditional's child has the name it would otherwise take. Keys and paths that were unique stay as they were, and the spelling is in `README.md` and `architecture.md`. `crates/inuit/tests/paths.rs` checks the names and that no two nodes of an example screen share a path.**
12. **Rust · invalid output size.** `inuit/main.rs:122–128,172–177`, `bin/companion.rs:74–76` and `lib.rs:594–603,187–195` allow nonfinite dimensions through float parsing to unchecked pixel allocation. `NaN` casts to zero and positive infinity saturates to `usize::MAX`. Validate scaled dimensions before layout, sharing the hosted size rule (`inuit-host/lib.rs:88–92`), and check byte products before allocating. **Repaired in *Reject invalid screen sizes before reading a frame*.**
13. **Rust · AppKit gets contradictory editing state.** `inuit-window/window.rs:180–184,204–234` accepts marked text but always reports no mark and a selection at zero. Both callbacks discard explicit replacement ranges. Use the UTF-16 field snapshot already supplied by `inuit/lib.rs:1128–1130` and `fields.rs:300–306`, reflect pending composition immediately, and use the selection only when AppKit supplies no replacement range. **Repaired in `Tell the system's text input what the field holds`: the view answers an input method's questions about the selection, the composition and the text from what the program reported of the field at the last frame, in UTF-16 units, and it answers with what the system's text input just inserted or composed before the next frame is drawn. `crates/inuit-window/tests/window/appkit.rs` asks the view after each step and after a frame.** **Repaired in `Hand AppKit's replacement ranges to the program`: the view gives the program a replacement range that AppKit supplies as `Input::Replace`, or as `Input::Select` before a composition.**
14. **Rust · padded pages sample the wrong row.** `inuit-abi/lib.rs:342–354,656–661,685–704` checks page stride but drops it before `inuit-text/lib.rs:719–739` samples by width. A one-column mask with stride two reads padding for its second pixel. Carry byte stride into row addressing and check it covers the row. Keep exported packed pages unchanged.
15. **Rust · stale picture shape.** `inuit-gpu/metal.rs:336–350,364,378–386` reuses textures by mark alone. A red/blue 2×1 picture replaced by the same bytes at 1×2 keeps the horizontal texture. Compare width and height as well as the mark. **Repaired in *Metal remakes a kept texture when the page\'s shape changes*.**
16. **Rust · missing border.** `inuit-scene/lib.rs:179–195` only emits a non-divider rectangle for `Some(background)`. An unfilled stack with a visible two-pixel border draws nothing. Test border visibility before deciding to emit, using transparent fill when only the border is present. **Repaired in *A border alone draws over a transparent fill*.**
17. **Rust · a sole child grows twice.** `inuit-layout/lib.rs:837–863` sets the auto-sized child to the full screen but distributes space using its old size. With no margins, a 20-pixel child with growth 1 in 100 pixels gets 180. Update `used` by the size change before sharing the remainder. **Repaired in `Count the room given to a sole view before the rest is shared`.**
18. **Rust · wrapped text reports phantom width.** `inuit-text/lib.rs:532–545,574–586` moves the partial word but charges its ink to the previous line. With unit advances, `aaa bbb` at width six becomes two lines of three yet reports six. Remember the last non-space extent at the break and use it when moving the word. **Repaired in `Leave a moved word out of the width of the line it left`.**
19. **Rust · ignored style values.** `inuit-core/lower.rs:363–370,1028–1031,1051` stores `lineHeight` and `flexShrink`. `inuit-text/lib.rs:588–600` always uses the face's line height; `inuit-layout/lib.rs:853–863` only distributes positive space. Neither override affects placement. Until supported, report non-default requests through `undrawn` (`lower.rs:1071–1073`) rather than promising support or adding new layout features during the move. **Repaired in *Warn when Inuit ignores nonzero flexShrink*; `lineHeight` is made to work by the leading change.**
20. **Rust · wrong transparency.** `inuit-image/lib.rs:108,161–169` compares three RGB bytes to the first three bytes of six-byte PNG `tRNS`. Red `(255,0,0)` fails against `00 ff 00 00 00 00`. Compare each widened sample to its big-endian pair as grayscale already does. **Repaired in *Match truecolour PNG transparency by 16-bit channel*.**
21. **Rust · keyed taps never reach the tap handler.** `inuit/main.rs:207–209,232–241,302–313` sends every step with `key` to field replay, including a button tap. Dispatch explicit tap operations before edits and reserve field replay for typing, paste and key presses. Keep coordinate taps. The separate companion command handles keyed taps itself (`bin/companion.rs:97–103`). **Repaired in `Send a tap that names a node by its key to that node`: `inuit render` replays a step as an edit of a field only when the step says `type`, `press` or `paste`. Any other step is a tap, on the node its key names or at its point, and a step that says `"type":"tap"` is a tap as well when its key names a node that is not an input. With the key of an input it types the word `tap` into the field, as it always did (`Tell a tap from typing the word tap in a script`). `crates/inuit/tests/scripts.rs` taps a button by its key both ways.**
22. **Rust · invalid binding can overwrite a valid field.** `inuit-core/lower.rs:640–645,696–710,1185–1216` turns `query[bad]` into plain `query` when the latter exists; validation runs only on lookup failure. `inuit/fields.rs:370–373` repeats the same parse. Use one fallible step parser for reads and writes, distinguishing absent brackets from invalid indices. Reject malformed input bindings before storing them (`lower.rs:449–458`). **Repaired in `Add a shared parser for binding steps`.**
23. **Rust · wrong memory error.** `inuit-core/lower.rs:825–829,1281–1284` converts `Full` during numeric text formatting to `NoRoot`, so `inuit-abi/lib.rs:754–759` reports a bad document. Retain the first `Full` in `Sink` and return `ReadError::Scratch` with it. **Repaired in `Report the room a number needed when the arena runs out`.**
24. **Rust · fabricated memory requirement.** `inuit-text/raster.rs:71–76,200–210,249–272` reduces a failed segment allocation to a flag and reports 4,096 bytes even if the caller already lent more. Store the first `Full`, stop appending, and return it after the outline callback. Drop the always-successful `line` result. **Repaired in `Report the room an outline needed when the arena runs out`.**
25. **Rust · inconsistent status.** `inuit-abi/lib.rs:401–417` initializes `report.code` to `OK` and bypasses its final assignment on short stride. Width 64, scale 1 and stride 252 return `INVALID` with a successful report. Route that check through the final assignment.
26. **Rust · invalid JSON accepted.** `inuit-core/json.rs:298–310,341–345` accepts `01` and returns infinity for `1e400`. The host parses context with serde_json (`inuit/lib.rs:849–855`), so the two readers disagree. Reject a second integer digit after an initial zero and reject nonfinite results. Keep the documented 19-digit limit. **Repaired in `Refuse a leading zero and a number too large for a float in JSON`.**
27. **Rust · failed presentation counts as drawn.** `inuit-window/window.rs:740–744,781–812` clears dirty state, logs a frame or presentation error and returns true even in an attached panel. Return false on failure and mark retryable presentation failures dirty without replaying consumed keys. **Repaired in `Count only a presented frame as drawn`: `Attached::draw` and `Window::draw` return false when the screen refuses a frame or when Metal does not present it. A frame that was made and not presented marks the screen dirty, so that the next tick presents it again, and the input it carried is not given to the screen a second time. A frame the screen refused is not asked for again until something changes. `crates/inuit-window/tests/panel/appkit.rs` refuses one frame and fails one presentation, and checks what the screen was asked each time.**
28. **Rust · silently missing styles.** `inuit-crepus/inuit.rs:303–325` caches an empty style for template errors, failed serialization and missing roots alike. Propagate unexpected errors with tag and classes; restrict fallback to explicitly supported omissions. Otherwise parity can bless a screen stripped of styling.
29. **Rust · public arena edge cases panic.** `inuit-core/scratch.rs:72–80,133–134,168–174` passes alignment 3 to `align_offset`, adds lengths unchecked in `Full`, and doubles zero capacity to zero before writing index zero. Reject non-power-of-two alignment, saturate size reports and grow to at least one. These are API cases, not observed renderer calls.
30. **Inauguration · shrink: group children once.** `inuit-core/lower.rs:106–126,131–137,420–431,549,601–604` scans every remaining node for every parent, even leaves. A flat tree of 1,001 nodes performs 500,500 parent checks. Build sibling links once in scratch and follow them in the same stack order. Delete the preliminary counts and ranges overwritten by grouping; preserve node order because it determines record order.
31. **Inauguration · shrink: keep transient state out of application JSON.** `inuit/lib.rs:955–965,1079–1085` clones, serializes and reparses the entire context on each pass, including hover-only redraws. Pass borrowed state alongside parsed data internally. Keep the guest JSON adapter described below. Reuse the same invalidation rule for live and guest frames (`lib.rs:433–449`, `inuit-abi/cache.rs:277–295`) without sharing storage.
32. **Inauguration · delete: process-lifetime font ownership.** `inuit/lib.rs:480–485,503–507,519–523,539–545` leaks owned font bytes even when a host is dropped. Keep the bytes with the screen and lend them to the renderer as `inuit-host/lib.rs:123–138` already does for a call. Do not shorten the lifetime of an attached view's fonts. **Repaired in `Free the font bytes a host owns when it is dropped`: a host keeps the bytes in its last field, lends them to its faces and gives them back when it is dropped. The arena was already released with the host; `crates/inuit/tests/memory.rs` counts the bytes both hosts leave behind.**
33. **Inauguration · shrink: avoid repeated path scans.** `inuit/pointer.rs:120–127` searches every node for each saved scroll offset on every pass (`lib.rs:971`). When offsets exist, walk nodes once and retain positive clamped offsets for matching paths in a fresh map. No permanent index is needed. **Repaired in `Clamp the scroll offsets in one walk of the nodes`: `Pointer::clamp` walks the nodes once into a fresh map and keeps an offset whose node the layout leaves scrolled. A unit test in `inuit/pointer.rs` counts the nodes it looks at.**
34. **Inauguration · shrink: resolve focus utilities once.** `inuit/fields.rs:94–100` reconstructs a template on each Tab through `pointer.rs:46–50`. Use the same class extraction and per-screen resolution cache as hover and active (`pointer.rs:24–28,108–114`). Keep the default focus border separate. **Repaired in `Resolve the focus utilities of a screen once`: `Fields` extracts the `focus:` utilities with the function that extracts `hover:` and `active:`, and resolves each group once through the same cache that the pointer uses. A unit test in `inuit/src/lib.rs` counts the resolutions over four Tabs.**
35. **Inauguration · delete: duplicate clip math.** `inuit-soft/lib.rs:302–306` repeats the half-open test in `inside` at `166–168`. Use `if !inside(record.clip, cx, cy)` as the picture path does. Together with #10 this removes five source lines from the blit path alone. **Repaired in `Apply the transparency of glyph ink once in the processor and Vulkan`.**

## First change by crate

Counts use `git ls-files 'crates/*/src/*.rs' | xargs wc -l` at the reviewed revision: 13,938 lines including inline tests and `inuit/src/bin/companion.rs` (125). The top-level `src/*.rs` glob alone gives 13,813. Shaders provide evidence but do not count as Rust. Order follows [the migration plan](inauguration.md); `inuit-host` is the hosted bridge next to step 1. A zero means no supported finding in the inspected paths.

### `inuit`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 2,608 | 8 | Persist each replay edit (#4) for the command; match focus by path (#3) for the live host. |

### `inuit-host`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 321 | 0 | None. Preserve all-or-nothing output. |

### `inuit-crepus`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 612 | 1 | Report failed style resolution (#28). |

### `inuit-image`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 250 | 1 | Decode all three transparency samples (#20). |

### `inuit-core`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 3,377 | 9 | Initialize arena slots before exposing typed values (#1). |

### `inuit-soft`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 370 | 3 | Confine span extensions to damage (#6). |

### `inuit-anim`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 240 | 0 | None. Preserve retargeting at the sampled velocity. |

### `inuit-scene`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 243 | 1 | Emit border-only rectangles (#16). |

### `inuit-layout`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 1,006 | 2 | Allow an empty wrapped line (#2). |

### `inuit-text`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 1,471 | 3 | Check atlas height after row wrap (#7). |

### `inuit-abi`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 1,380 | 3 | Size records from layout (#8). |

### `inuit-payload`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 22 | 0 | None locally. Eliminate the panic upstream (#2). |

### `inuit-gpu`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 1,058 | 2 | Keep failed commands out of the ring (#9). Apply #10 with software. |

### `inuit-window`
| Lines | Findings | First change |
| ---: | ---: | --- |
| 980 | 2 | Report the actual composition and selection (#13). |

## Seven context keys carry six kinds of interaction state

`inuit.fields` carries selection and marked ranges by key. `inuit.scroll` carries offsets in points by path. `inuit.hover`, `inuit.pressed` and `inuit.disabled` carry three style maps. `inuit.focusPath` and `inuit.pressPath` carry identities even without a style. That is seven entries, or six concerns when held identity and pressed style are counted together. Keyboard focus style shares `hover`; there is no eighth focus-style key. The editable value itself stays at its application binding.

The writers are `inuit/fields.rs:107–120,314–329` and `pointer.rs:54–68`. The reader also accepts a disabled override before the template's `disabledStyle` (`inuit-core/lower.rs:341–345,386–387,416,458–460,676–686`). Keep these keys at the guest boundary: Space owns editing and the five C calls must stay compatible. Inside the live host, keep selection and focus with the editor, offsets and capture with the pointer, and merge styles only for drawing. An empty `inuit` object alone disables the guest's direct rebind path (`lower.rs:74`, `inuit-abi/cache.rs:150–161`).

## Checks worth keeping

- `Fields::controls` visits subtrees in reading order and skips disabled controls (`inuit/fields.rs:71–80`). `Pointer::track` and `up` cancel a changed event even at the same path (`pointer.rs:76–91`). `ScreenHandle::set_data` parses before replacing queued bytes (`lib.rs:838–845`). `inuit_host_render` checks both capacities before writing either output (`inuit-host/lib.rs:180–191`).
- `boundary`, `replace` and `move_caret` clamp stale UTF-8 positions before slicing (`inuit-core/edit.rs:49–58,85–98,134–145`). JSON `value` checks depth and `string` rejects lone surrogate halves (`json.rs:141–148,269–290`). `read_for_cache` excludes NaN scale with a positive bounded comparison (`lower.rs:43–45`).
- `cache::render` invalidates the prior target before changing memos and commits after paint (`inuit-abi/cache.rs:136–149,245–262`). `inputs` strips borrowed strings and classes; `restore` rebuilds views over copied text and glyphs (`cache.rs:219–236,267–297,391–394`). Layout `restore` copies glyphs back into scratch (`inuit-layout/lib.rs:407–425`). Under the documented intact, stationary cache contract I found no retained pointer into old request text or scratch. This does not waive #1. `within` checks exported ranges (`inuit-abi/lib.rs:622–628`).
- `distance` clamps each quadrant's radius and `coverage` saturates (`inuit-soft/lib.rs:42–74`). `place` crops the source for cover and centers the destination for contain (`inuit-scene/lib.rs:84–99`). `clipped` keeps an empty intersection distinct from no clip (`inuit-layout/lib.rs:985–993`). `layout_with_fallbacks` and `Atlas::placed_mask` keep the chosen face through rasterization (`inuit-text/lib.rs:459–482`, `atlas.rs:226–227`).
- `Store::set_target` samples before changing a spring and does not restart an identical goal (`inuit-anim/lib.rs:157–176`). Vulkan `pack` reserves output room and checks page length (`inuit-gpu/vulkan.rs:13–49`). `Scanout::submit` and `event` retire the old buffer only on the matching flip (`kms.rs:32–77`). `Key::chord` fixes modifier order (`inuit-window/lib.rs:49–58`).

## Limits of the review

No builds, tests, rendering, timings, driver calls or guest boot. The examples are proposed checks for the Rust reference. I traced the named paths and searched all crate sources; I did not read every test, example, platform binding, shader instruction, font table, animation approximation, dependency implementation or packaging script. I did not establish the frequency of cache misses or whether a new guest lookup index would repay its memory cost. I would keep the flat guest store until measured (`inuit-abi/cache.rs:504–514,569–581`).

Two contracts need a decision before changing pictures. The caret comment and `caret_rect` say one device pixel, while the scene uses rounded scale (`inuit-scene/lib.rs:231–239`, `inuit/lib.rs:765–772`). Confirm the intended unit. Also decide how to spell newly disambiguated paths in #11 for callers that persist them. Neither question requires a new scene format.

Conservative deletion estimate for #35 and the redundant alpha line in #10 only, excluding replacement logic elsewhere: net: -5 lines, -0 deps possible.
