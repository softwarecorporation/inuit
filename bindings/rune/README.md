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
`Runtime::find` returns the center in points for a unique key. Pointer-down
captures the button. After a drag, releasing inside that button activates it,
even over a nested control or after leaving and returning. Releasing outside
the button or window cancels the press. `frame` runs queued handlers and
rebuilds the view.
Desktop windows present Inuit drawing records. `--snap` paints them with Inuit's
software renderer. Neither path needs the Rune repository at build or run time.

The [signals example](examples/signals.rs) uses the app-level `on_key` pattern
from Rune's `matched` example. `Runtime::key` queues a `KeyEvent` until the next
frame. Return `true` to handle the key and rebuild the view. Returning `false`
keeps state mutations but does not itself refresh the view. A held press follows
a button with a unique explicit key across a handled key event. A resize or
scale change cancels the press. The script applies
channel 2, previews 1, ignores 9, then cancels. The final Enter has no preview
to apply, so the tree reads `Live: 2   Preview: 0`.

### Focused keyboard input

Give each independent keyboard target a unique, nonempty string key and
`.focusable(true)`. Handlers are optional. A press-only control with a
missing, empty or repeated focus key stays pointer-only. A handlerless target
with a repeated nonempty key keeps a Tab stop by sibling position without
displacing an `.on_key(...)` target. For example:

```rust
el().key("left").size(120., 80.).focusable(true)
    .on_key(|count: &mut usize, event, tx| {
        if event.key != Key::Down { return false; }
        if !tx.key_repeat() { *count += 1; }
        true
    })
```

Pointer-down inside the target or its children gives it focus. The target
blocks presses on ancestors, even if it has no press handler. Pressing outside
clears focus. With focus, `.on_key_preview(...)` runs from the outermost
ancestor down to the target, then `.on_key(...)` bubbles from the target back
out. Both take the same callback signature. Setting a second preview replaces
the first. Ancestors need no key or focus flag to listen. A preview adds no
Tab stop. Siblings never receive the event.
In both phases `tx.key_on_focused()` is true only at the target and
`tx.key_repeat()` stays the same along the route. Returning `true` rebuilds
the view and stops all remaining handlers, navigation and activation.

After bubbling, Tab and Shift+Tab cycle in view order. The focused target
consumes unmodified Space (`Text(" ")`) even without a press handler. The
initial key down calls its `.on_press(...)` once. Repeats do not activate it.
Enter and modified Space fall through to the app. With no focus, previews
do not run and the app gets first refusal before Tab enters the first target
or Shift+Tab enters the last. Focus follows a reordered key under the same parents.
Rune identifies each parent by its key or, without one, its sibling position.
Use distinct keys among siblings, including containers. The adapter does not
repair duplicate sibling keys or implement Rune's strict-key diagnostics.

If a target moves to another parent, disappears or sets `.focusable(false)`, focus
first looks for a surviving member of its own group, if any. If the lost target
had its own Tab stop, focus then prefers another independent Tab stop over
members of other groups. Otherwise it falls back to any surviving target.
Each search starts in the nearest container and works outwards, trying later
children in the old order, then earlier children, then the container itself.
If no key survives, focus clears.

Use `.focus_group()` on a container to make its targets one Tab stop. Entering
from either direction selects the first target. If the group is the only stop,
Tab keeps the current target. After bubbling, unmodified Left/Up and Right/Down
wrap within the group in view order. Home and End select its first and last targets.
Outer arrows skip inner groups and the children of focusable members. Those
children have their own Tab stops. Tab counts each group once, at its focused
member or, if unfocused, its first member.

The [focus tests](tests/focus.rs) also run against the pinned Rune crate.
This subset excludes chained handlers, portals, implicit or programmatic focus,
focus rings, role-specific groups and Return actions, and opt-in activation on key release.
Window input cannot distinguish a single space committed by an IME from typed Space.

## Limits

This is source compatibility for the subset above, not binary or pixel parity.
Centered rows use Inuit's `inuit-center-overflow` class to center the measured
line even when it extends past both edges. Auto-width text uses its natural
width. This adds no extra nodes to the hit or accessibility tree.
The binding embeds [Geist](../../examples/fonts/README.md) instead of Rune's
default font. Distribute its [OFL](../../examples/fonts/OFL.txt) with binaries.
`--tree` writes Inuit JSON. `--script` runs keyed taps, clicks and key events in
file order without timing or animation. A key step takes a `name` of `Enter`,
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
platforms. The standalone macOS host reserves Escape for quitting. There is no
IME composition or `Tx` effect support.

`--scale` sets headless scale (default 2). `--theme light` and `--theme dark`
set `Cx::system_dark()` and Inuit's `inuit.appearance` together. As in Rune,
headless runs use dark unless the value is `light`. Windows default to light
because the Inuit window host sends no system appearance events. An embedding
host can call `Runtime::set_system_dark` to update `Runtime::env()` immediately
and rebuild the view on the next frame without resetting state. The view
chooses its own colors; switching appearance does not recolor fixed fills.

The binding has no assistive technology bridge, motion, text editing, scrolling,
advanced layout, GPU effects, additional Rune crates, feature flags or mobile
host. Unsupported builders fail at compile time. Unknown command options and
script actions fail at run time.
