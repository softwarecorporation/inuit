# Rune views on Inuit

This Rust crate replaces the `rune` dependency for a subset of
[Anomaly Rune](https://github.com/anomalyco/rune/tree/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac).
Point the application's dependency at this directory instead of the git revision:

```toml
[dependencies]
rune = { path = "../inuit/bindings/rune" }
```

The [swift tally](tally/src/main.rs) uses the same view, application entry point
and pointer test with either dependency. Run these commands from `bindings/rune`
with Rust 1.99.1. This is a separate Cargo workspace.

```sh
cargo test --workspace --all-targets -j 6
cargo run --example signals -- --script examples/keys.json --tree signals.json --snap signals.png
cargo run --example stations -- --script examples/stations.json --tree stations.json --snap stations.png
cargo run -p tally -- --scene dawn --script tally/taps.json --snap tally.png --tree tally.json
cargo run -p tally
```

The scene starts at 12. The script adds two birds and then one. The tree should
say `Swifts counted: 15`. The last command opens a desktop window. To compare
with Rune, copy `tally/src/main.rs` and `tally/taps.json` to a fresh binary
package with `rune` pinned to the revision above and run its binary test and
the same script. The test in `tally/tests` checks Inuit's own output format.

## What carries over

`AppSpec::new`, named scenes and `run` build a view from state and `Cx`.
`row`, `col`, `el` and `text` lower to Inuit View IR. The binding covers string
keys, children, sizes, centering, gap, padding, radius, sRGB and hex colors,
text size and weight, and `on_press` closures taking `&mut S`.
Adding `on_press` to a row or column preserves its cross-axis alignment.
By default, auto-sized children stretch and fixed-size children start at the
top of a row or the left of a column, even when they overflow. Use `.center()`
to center them on both axes.
`Runtime::find` returns the center in points for a unique key. Pointer-down
captures the button. After a drag, releasing inside that button activates it,
even over a nested control or after leaving and returning. Releasing outside
the button or window cancels the press. `frame` runs queued handlers and
rebuilds the view.
Desktop windows on Linux (Wayland or X11), macOS and Windows present Inuit
drawing records. Headless runs can replay scripts, export the tree or paint
a PNG with `--snap` using Inuit's software renderer. Neither path needs the
Rune repository at build or run time.

The [signals example](examples/signals.rs) uses the app-level `on_key` pattern
from Rune's `matched` example. `Runtime::key` queues a `KeyEvent` until the next
frame. Returning `true` handles the key and rebuilds the view by default.
Returning `false` keeps state mutations but does not itself refresh the view.
The script applies channel 2, previews 1, ignores 9, then cancels. The final
Enter has no preview to apply, so the tree reads `Live: 2   Preview: 0`.

### Scrolling a column

The [stations example](examples/stations.rs) puts a column of buttons inside
`col().key("route").w_full().h(120.).scroll(ScrollSpec::default())`.
The [script](examples/stations.json) moves the list up 80 points and taps
Salt pans. Home resets the selection to Jetty without moving the list.
The final tap selects Orchard. The rows handle presses but have no Tab stops.
The header and footer stay put. To run the same script on the pinned Rune,
enable `rune/tooling`.

After the first frame, `Runtime::wheel(x, y, dy)` takes points. Negative `dy`
reveals later rows. The next frame shows the new offset. Wheel movement
cancels a held row; pushing against a limit does not. A new press before
the redraw still hits the row on screen. A wheel run can continue just outside
the clip within 10 points of its start and half a second of the last delta.

For rows with `.focusable(true)`, Tab, Shift+Tab and focus-group navigation
reveal the row in the next frame, even as it moves after a removal. A fully visible
row or a tall row covering the viewport leaves the offset alone. Otherwise
the column reveals the hidden edge. Navigation stops wheel easing and
preserves a held press on a surviving row. If a new column vanishes
and returns before its first draw, only the last navigation requests a
reveal. The row's position in the final layout determines the offset.

The immediately preceding keyed column can recover its offset and resume
an interrupted wheel animation if its full path returns before its exit
animation ends. A different parent gives the column a different path.
Removing a pressed row cancels the press even if it returns before release.

Use one bounded vertical column with ordinary rows. Drawing a view with
nested or sibling scroll viewports panics. `stick_bottom`, touch scrolling,
momentum and `Tx` scroll requests are outside this subset. Native Linux wheels
move 120 points per X11 button notch or Wayland detent, including fractional
Wayland detents. Without detent data, Wayland finger and continuous axes move
12 points per unit and other axes move one. On macOS a wheel line moves 40
points, including proportional travel for fractional lines. Precise AppKit
events already give points. Wheel notches ease toward their
accumulated destination unless motion is reduced. On Wayland, opposite detents
queued together can briefly move the list even when it settles back at its
starting position. Continuous input interrupts that movement and scrolls
directly. On macOS the column translation snaps to whole device pixels on
each frame, matching Rune's default font smoothing. Elsewhere the column
settles onto device pixels over 80 ms after a quiet frame. Paint and presses
follow that movement together;
`find` and `--tree` keep logical coordinates. `find` can differ from Rune
for offscreen rows during a reorder.

### When a held press ends

Pointer motion checks the captured button's bounds where it was drawn. A
keyboard reveal under a still pointer leaves the last hit unchanged. On macOS,
a wheel event also reports pointer motion, even when it scrolls nothing.
Moving back to the press point checks it again, even if another row now
occupies it. If the captured row scrolls far enough that Rune no longer
retains its hit rectangle, motion checks its unscrolled layout bounds instead.
The other row needs a fresh press.

A focusable control captures a press even without `.on_press(...)`.
Removing the handler while keeping the control focusable preserves the hold,
but releasing without a handler does nothing, even inside a button.

A held press follows a keyed control while its path stays unique and the
control stays focusable or pressable through every rebuild. A resize, scale
change, ambiguous path or removal cancels the press.
Even one missing frame with `frame(0.)` is enough. If you press A, remove it
and put B at the same path, releasing activates neither button. B needs a
[fresh press](tests/capture.rs). The pinned Rune runtime can activate B on
that release. Inuit deliberately cancels because a reused key cannot tell
the original button from a replacement.

### Moving controls

When a live control moves or changes size, `Runtime::frame(dt)` advances its
four edges by `dt` seconds after dispatch. The first frame starts at rest.
Changing the destination mid-flight preserves the current position and speed.
Give siblings distinct keys to follow them across a reorder. Unkeyed children
follow their positions. A resize or scale change settles the layout.

Inuit draws and picks the same boxes, snapped to 1/64 of a device pixel.
`find` reports the center of the whole moving box. `.clip_rounded(radius)`
clips the ink to rounded corners, while input uses the rectangular clip.
`click` settles the layout and presses the center of the visible part. It
panics if the control is missing, fully clipped or has no area. To press a
control in motion, use `pointer_down` and `pointer_up` with points instead.
See the [motion tests](tests/motion.rs) for a return trip between two rows.

Windows request frames until motion stops. A gap advances existing
motion by at most 250 ms. New motion gets at most 1/120 of a second on
its first window frame. A host can call `Runtime::set_system_reduced_motion`
to make new layout changes immediate. The default is false. The window
host does not read this preference from the OS. `cx.system_reduced_motion()`
reports the host setting. `cx.reduced_motion(on)` overrides it for this
view build. `Runtime::reduced_motion()` reads the result.

On X11, a settled Rune window waits for the next X event instead of
polling for another frame. Input, exposure and resize still wake it.
Other Inuit windows keep their timed checks unless they opt in.

When the window asks for the same settled frame again, the binding reuses
the last placement and Inuit's drawing records. It keeps separate records
only if snapping changed the draw. Text shares Inuit's glyph masks when
their coverage matches. A moving clip or a small change in font size can
require a different mask. The binding keeps those pixels for the current
view and remembers which size it painted first, without a second atlas.

Removed controls leave the scene immediately. A control that returns with
the same key starts at its destination, like a new control. It does not
resume its old spring as it can in Rune. A fresh tap uses the new box.
The binding does not draw entrance or exit fades or implement custom
transitions. The spring calculations adapt Rune's default motion under
its [MIT license](RUNE-LICENSE).

### Focused keyboard input

Use `.focusable(true)` for a keyboard target. Add a unique, nonempty string
key if focus should follow it when siblings move. The key is optional even
with `.on_key(...)`:

```rust
el().size(120., 80.).focusable(true)
    .on_key(|count: &mut usize, event, tx| {
        if event.key != Key::Down { return false; }
        if !tx.key_repeat() { *count += 1; }
        true
    })
```

Without a key, a target takes focus by its zero-based position among **all**
siblings. Swapping two unkeyed buttons leaves focus and a held press on the
same slot. After a rebuild, the button now in that slot handles the next key.
A keyed parent can move without changing its children's slots.

An explicit empty key is not a slot. If you give a focusable `.on_key(...)`
target a key, the binding rejects an empty key or one shared with another
focusable `.on_key(...)` target, even under different parents. Empty or
repeated keys on press-only controls keep them pointer-only. A handlerless
target with a repeated nonempty key keeps a Tab stop by sibling position
without displacing an `.on_key(...)` target.

Each branch paints before its next sibling. Where branches overlap, the last
painted element with a press handler or a focus stop receives the pointer.
Passive elements let presses through, even when their fill is opaque.
Keyboard focus paints a three-point outline outside the target. Ancestors
clip it and later siblings can cover it. `.clip_rounded(...)` on the target
hides its outline, but scrolling alone does not. Pointer-down hides the outline.

Pointer-down on a target or its passive content gives it focus. A focusable
child blocks presses on ancestors, even if it has no press handler. A child
with `.on_press(...)` but no focus takes the press and clears focus unless
a focusable ancestor has `.on_key(...)` or is a scroll region. The nearest
such ancestor gets focus. A preview alone does not qualify. Pressing outside
clears focus. With focus, `.on_key_preview(...)` runs from the outermost
ancestor down to the target, then `.on_key(...)` bubbles from the target back
out. Both take the same callback signature. Each setter replaces all handlers
for its phase on that element. To keep them, use `.chain_on_key_preview(...)`
to run a new preview first, or `.chain_on_key(...)` to run a new bubble handler
last. Ancestors need no key or focus flag to listen. A preview adds no Tab stop.
Siblings never receive the event. In both phases `tx.key_on_focused()` is true
only at the target and `tx.key_repeat()` stays the same along the route.
Returning `true` stops all remaining handlers, navigation and activation.

In a preview, bubble or app handler, `tx.live_only()` skips the view rebuild
for that key. Use it only when the view reads nothing that changed. For a
queue of keys, the initial view and pending appearance changes build first.
`tx.local_only()` still rebuilds the active window unless the handler also
called `live_only()`. Either makes `tx.stays_local()` true. Returning `false`
clears both requests before the next handler, without undoing state edits.
`tx.chain_step(f)` runs `f` with fresh flags and returns its result. The
combined update stays local only if both steps stay local, and skips the view
only if both steps are live-only.

`Runtime::frame` processes queued inputs in order. It rebuilds a dirty view
before each key and at the end of the queue. Pointer-down uses the last
built view. For example, if an appearance change is pending, `pointer_down`
and `pointer_up` queued before the first key still use the old press handler.
Each rebuild between down and up must keep the captured path unique and
pressable or focusable. If it disappears even once, restoring the path in
the same frame cannot revive the release. A fresh down after restoration can
start a new press in that same frame, provided it hit the drawn control.
If the restoring key's rebuild is pending, a hold spanning the next key or
frame boundary checks the drawn path against that rebuild.
The binding does not pick a new button by the old coordinates.

For both queued and native input, a release or tap on a control that was
focus-only in the last drawn view does nothing. Draw the enabled control before
releasing to use its new handler. A refused frame does not replace the last
drawn view. If the displayed control already had a handler, intervening keys
can replace it or restore a layout that fits. The release uses the current
handler only if the path survived and the layout fits.

`Frames::frame` drains queued `Runtime` events before processing its native
input batch. Pointer downs and taps hit the layout at the start of that batch,
even if a key or an earlier release rebuilds the view. Before the first draw,
only a button in that initial layout can fire. If measurement fails before
that first draw, later releases have no effect until a draw succeeds.
Earlier callbacks still count.
Release uses the current handler at the captured path, never a replacement
at the same point. The next batch uses the last frame drawn, even if a
control is still moving.

A queued pointer hit whose target has disappeared or collapsed can still
name the focused key until the next rebuild, without routing keys to the old
handlers. If the path is absent both before and after that rebuild, the hit
can pass focus to a neighbor only until Rune's default exit would retire it.
`Runtime::frame(dt)` counts elapsed seconds after dispatch, including idle
frames. A disabled control still has a path. Focus that was already live
when its control disappeared follows the usual recovery rules below.

For a detached hit, rescue searches the live order followed by exiting paths
in their former order. A surviving group peer still has priority. The binding
tracks entrance and exit opacity and velocity across reversals. New transitions use
the view's effective preference: default springs or a 180 ms ease-in-out
fade under reduced motion. Native frames use the window gap limits above.
An explicit `Runtime::frame(dt)` uses only the supplied time and resets
the window clock. Both routes retire exits after input dispatch.
While a control shrinks to zero, a press on its visible box can still name
it as the focus and anchor Tab. The collapsed destination cannot receive
key handlers or Space.

After bubbling, Tab and Shift+Tab cycle in view order. The focused target
consumes unmodified Space (`Text(" ")`) even without a press handler. The
initial key down calls its `.on_press(...)` once. Repeats do not activate it.
Enter and modified Space fall through to the app. With no focus, previews
do not run and the app gets first refusal before Tab enters the first target
or Shift+Tab enters the last. Focus follows a reordered key under the same parents.
Rune identifies each parent by its key or, without one, its sibling position.
Use distinct keys among siblings, including containers. The adapter does not
repair duplicate sibling keys or implement Rune's strict-key diagnostics.
Under duplicate sibling keys an unkeyed control can still be clicked, but it
cannot take focus or carry a press across a rebuild. If a queued hit loses
its unkeyed target because two parents now share a key, Tab starts at the
first target and Shift+Tab at the last.

In a preview, bubble or app handler, `tx.focused()` returns the key that had
focus at the start of dispatch. An unkeyed target reports its position, such
as `#1` for the second child. A literal key `"#1"` is a separate identity:
`tx.focus("#1", true)` requests that key, not the second child. Switching
between them cancels activation repeats even though `tx.focused()` reads the
same. `tx.focus_visible()` reports keyboard mode at the start of dispatch.
Tab, arrows, Home and End (plain or with Shift) switch to
keyboard mode for the next event. Pointer-down switches it off immediately,
even for keys still waiting in the queue.

Call `tx.focus("save", true)` to focus the first shown element keyed `save`
or its first shown focusable descendant. `tx.focus_in("editor", "save", true)`
requires an ancestor keyed `editor`. The last argument sets keyboard mode on
success. The last focus request wins, even over `tx.blur()`, and resolves in
the rebuilt view before the next key or at the end of the frame. It survives
`false`, `live_only()` and pointer actions before that rebuild.
A missing target leaves navigation and normal focus recovery in effect.
Without a focus request, `tx.blur()` clears focus. A box with zero width or
height after padding cannot take focus. If it collapses while focused, focus
clears without moving to a neighbor.

If a target moves to another parent, disappears or sets `.focusable(false)`, focus
first looks for a surviving member of its own group, if any. If the lost target
had its own Tab stop, focus then prefers another independent Tab stop over
members of other groups. Otherwise it falls back to any surviving target.
Each search starts in the nearest container and works outwards, trying later
children in the old order, then earlier children, then the container itself.
A sibling or container that just became focusable can inherit focus if its
path existed in the old view. For keyboard focus, paths that return before
their exit finishes also count. They follow live paths, newest departures
first, in their former order within each departure. This is not a saved
selection: returning to a page can focus its first row even if the second
row was selected. Beyond the preceding view, recovery only tracks fully
keyed subtrees that leave as siblings under the same settled parent. It
stops at competing focus branches or duplicate sibling keys in intervening
views. When new targets arrive under different parents or focus keys clash
on buttons, only the preceding view's exits count. A changed subtree cannot
reverse an older panel's fade. Older exits share a limit of 1,024 path
components and node slots, even when no time elapses. A newly inserted path
cannot inherit focus. If no eligible path survives, focus clears.

Use `.focus_group()` on a container to make its members one Tab stop. Tab and
Shift+Tab enter at the first member. If the group is the only stop, Tab keeps
the current member. After bubbling, unmodified Left/Up and Right/Down wrap in
view order. Home and End select the first and last members. Navigation skips
nested groups and the children of focusable members, which have their own Tab
stops. Tab counts each group once, at its focused member or, if unfocused,
its first member.

A focusable group container has its own stop. With focus on the container,
Right, Down and Home enter at the first member. Left, Up and End enter at the
last. If the container is itself a member of an outer group, those keys move
within the outer group instead. Empty groups leave the keys to the app.

The [focus tests](tests/focus.rs) also run against the pinned Rune crate.
This subset excludes portals, implicit focus, deferred `focus_when_shown`,
`Runtime::update` and `update_if`, press handlers taking `Tx`, drawing focus
rings, role-specific groups and Return actions, and opt-in activation on key release.
Window input cannot distinguish a single space committed by an IME from typed Space.

## Limits

Inuit's host starts with four megabytes of working memory. A view that needs
more makes the host take more, up to 64 MiB, and is laid out again. No view
function or handler runs a second time, and a host keeps the room it has taken.
A view that needs more than 64 MiB still fails with Inuit's "the arena is full"
error. The same words are used when Inuit runs out of room while reading the
view.

`Runtime::frame` returns no error, so it panics with that message, as does a
headless `--script` or `--snap` run. A window's frame returns the error
instead and draws nothing. It also does so when Inuit runs out of room while
it measures focus for a new view. Focus is then measured again on the next
frame, and a focus requested in a frame that failed is not applied later, so
ask for it again. Until a newer view is drawn, a press hits the view that was
drawn last, and nothing while the newer view cannot be drawn. That view is hit
where it was drawn, so a resize or a scale change moves none of its controls
before a newer view is drawn. If no view has been drawn yet, a frame that could
not be drawn makes a press hit nothing until a view is drawn, and drops a
press begun in that frame. A release that moved is tracked to the captured
control's bounds in that view too: it fires inside them and is cancelled
outside them. If a queued key rebuilds the view before a release, Rune checks
that the view supplying the current handler can be laid out. If it cannot,
Rune drops that release without replaying it when the view fits again.

The 64 MiB limit applies to layout scratch space. When snapped or moving
boxes differ from their destinations, Inuit builds drawing records again
from the shown boxes. That pass uses a separate buffer capped at 64 MiB
and its own glyph masks. Fonts, the view and its state also take memory.

This is source compatibility for the subset above, not binary or pixel parity.
Centered rows use Inuit's `inuit-center-overflow` class to center the measured
line even when it extends past both edges. Auto-width text uses its natural
width. This adds no extra nodes to the hit or accessibility tree.
The binding embeds [Geist](../../examples/fonts/README.md) instead of Rune's
default font. Distribute its [OFL](../../examples/fonts/OFL.txt) with binaries.
`--tree` writes Inuit JSON. `--script` takes `tap`, `click`, `down`, `up` and
`wheel` with a `key` or `x` and `y` in points. Wheels also take `dy` in points.
Scripts with wheels run in timestamp order (`t` in seconds, default 0),
keeping file order for ties. Events due on the same 60 Hz tick share the last
painted layout. For example, a wheel and tap at 0.1 hit the old layout; a tap
at 0.105 sees the scroll. `tap` and `click` release after `hold` seconds
(default 0.08). Wheel runs expire on the accumulated frame clock. As in Rune,
`t` and `hold` must each be between 0 and 86,400 seconds in wheel scripts.
Scripts without wheels still run settled steps in file order.
The final tree and snapshot use the settled layout.
If the target is missing or fully clipped, the script reports the action and
key on stderr and exits with status 2 before dispatching that step. A key step
takes a `name` of `Enter`,
`Escape`, `Backspace`, `Delete`, `Left`, `Right`, `Up`, `Down`, `Home`, `End`,
`Tab` or one character. `Backspace` and `Delete` reach `on_key` as distinct
keys. The application decides what to remove; the binding edits no text.
Key steps accept boolean `shift`, `alt`, `ctrl`, `logo` and `cmd`. For example,
`{"type":"key","name":"k","cmd":true}` sends `Key::Command('k')` with the
primary modifier and its physical key (Control off Apple, Command on Apple).
Script `ctrl` alone sets only physical Control. Supply the character as typed:
Shift does not change a script's `name`.

`{"type":"key","name":"Down","repeat":true}` queues one held-key repeat,
just like `Runtime::repeat_key`. The callback sees `tx.key_repeat()` as true
only for that event. A handled key can change focus before the next queued
key runs. Repeats of Enter, Escape and Space stop if focus leaves the original
target. Navigation repeats follow the current focus. A fresh key press starts
a new sequence. `Runtime::key` and script steps without a boolean `true`
send ordinary presses, even for consecutive identical keys. Linux windows
report repeats from the Wayland host timer or X11 detectable auto-repeat.
macOS uses AppKit’s `isARepeat` for keys and text committed during key down.
Windows checks the previous key state (bit 30) on key-down and character
messages. For a UTF-16 surrogate pair both halves must indicate a repeat.
IME commits and X11 presses without detectable auto-repeat report false.
The binding does not generate timed repeats. Physical chords, `code`, `base`,
separate modifier steps, key-up and other key options remain unsupported.

Windows forward these keys and nonempty text commits as delivered by the host.
Linux forwards shortcuts for the host's supported US key positions. Control
sets `cmd` and `ctrl` and uses the active layout with Shift and Caps Lock.
ASCII letters fold to lowercase, non-ASCII symbols use the unshifted US
position, and supported dead accents compose with the next text key without
sending a command or repeating. Super sets `logo`.
Use `event.is_command(' ')` for Ctrl+Space:
Rune sends `Text(" ")` natively and `Command(' ')` in scripts. Unknown native
chords are ignored. Shortcuts without Control still use US positions.
This does not implement clipboard edits or native modifiers beyond Shift on other
platforms. There is no IME composition, shared-window support, `Live` value
drawing, debug validation of `live_only()` or other `Tx` effect support.

On macOS, plain Escape quits a standalone window unless the app has an
`on_key` callback or the current view has an `on_key_preview` or `on_key`
handler. Registration reserves the key even without focus or when every
handler returns `false`. After the last handler disappears, a held Escape
can repeat safely. A fresh press quits.

`--scale` sets headless scale (default 2). `--theme light` and `--theme dark`
set `Cx::system_dark()` and Inuit's `inuit.appearance` together. As in Rune,
headless runs use dark unless the value is `light`. Windows default to light
because the Inuit window host sends no system appearance events. An embedding
host can call `Runtime::set_system_dark` to update `Runtime::env()` immediately.
A change marks the view dirty without resetting state. The next `frame`
applies it before the first queued key, or at the end if there are no keys.
The view chooses its own colors. Changing appearance does not recolor fixed fills.

The binding has no mobile, web or embedded host. It does not support an
assistive technology bridge, text editing, advanced layout, GPU
effects, additional Rune crates or feature flags. Unsupported builders fail
at compile time. Unknown command options and script actions fail at run time.
