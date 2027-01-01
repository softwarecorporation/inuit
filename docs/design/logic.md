# Screen logic belongs to the program

Proposal: write the elements in `.inui` and the state and functions in the
program's language. Inauguration generates the `.in` bridge between them.
Only the bridge needs to know how Inuit encodes a frame or reports a tap.

## A component reads like an element

Write `SwitchRow` once as a button with a label, track and knob. Use it in
General like any other element. These are proposed equivalent spellings:

```html
<SwitchRow checked={launch_at_login} @click="toggle('launch_at_login')" />
```

```text
SwitchRow checked={launch_at_login} @click="toggle('launch_at_login')"
```

Inuit calls `parse_template` (`crates/inuit-crepus/src/inuit.rs:47–51`).
The pinned Crepus parser (`Cargo.toml:17`, paths below relative to
`crepuscularity-core-0.6.1/src`) already selects JSX or indentation, defines
named components and accepts `include components.crepus#Card title="Hello"`
(`parser/mod.rs:144–193,414–420`). An include carries a path, attributes
evaluated in the caller's scope and children for a slot (`ast.rs:161–175`).

The parser keeps `SwitchRow` as an element and `include` as a directive.
Inuit's file reader resolves both to a neighbouring component before lowering.
The [component tests](../../crates/inuit-crepus/tests/components.rs) compare
the [two spellings](../../examples/template-components) and check how props
and event arguments reach the button. Resolving a component does not by
itself connect that button to a program function.

For a built-in button, use `@click="save"` for a fixed action and
`@click="{save}"` for the value of `save` in the model. Keep the quotes:
the pinned parser reads `@click={save}` as a fixed action in JSX and a
model reference in indentation. The [live test](../../crates/inuit/tests/live.rs)
presses both quoted forms of the model binding, replaces the action before
release and checks that only a fresh tap delivers the new action.

The [View IR reader](../../crates/inuit-core/src/lower.rs) borrows a
whole action string from the model. [Inauguration](../../inaug/data/binding.in)
finds the first `{` and the next `}`. Consecutive rows using the same
handler bytes reuse up to three expression ranges within one read. Each
row resolves its own values. For up to three substitutions, such as
`open:{item.id}/{item.slug}`, [Inauguration](../../inaug/data/address.in)
joins the prefixes, values and final suffix in one allocation. A fourth
substitution moves the pieces into a growing buffer without reading the model
again. Braces inside the value stay literal in all cases.

When one link spans several text styles, the reader resolves its repeated
handler once per label. Two links with the same action still have separate
paths. A new row resolves the action again against its own model values.

The reader borrows a literal button label or the text of a single resolved
part. For longer labels and actions, it appends each part in one copy and
skips intermediate buffer sizes. Inline ranges count UTF-8 bytes after
substitution, including when the only part is a link.

A component places its caller's children at `slot` or `<slot />`. They keep
the caller's file and bindings even when another component forwards them or
uses the same loop variable. With no supplied children, the slot's own
children use the component's bindings. A component without a slot rejects
supplied children. Only an unnamed slot without attributes is supported.

## A frame reads the model once

General tests `{launch_at_login}` and repeats `positions` using
`{choice.selected}` (`examples/settings/general.inui:38–50,76–84`). Today
Inuit resolves paths against one JSON object (`docs/design/architecture.md:319–333`).
Generate getters for the referenced fields of the program's object. Before
drawing, read the Boolean and list into one snapshot. Keep the host's `inuit`
subtree separate from application fields: `focusPath`, `pressPath`, `scroll`,
`hover`, `pressed`, `disabled` and `fields` carry interaction state
(`docs/design/architecture.md:123–157,338–344`).

The bridge combines both parts, encodes the object as UTF-8 JSON and lends
the bytes as `context` to `inuit_host_render`. Reuse the snapshot when sizing
and filling the PNG and tree buffers. The 64-bit Mac call retains no pointers
(`docs/design/hosted.md:3–23,40–50`). Leave the guest's separate View IR and
context inputs unchanged (`docs/design/abi.md:39–44`).

## A tap calls a declared function

The [standalone General program](../../examples/settings/native/main.in)
owns its `Settings` model in Inauguration. It passes a fresh snapshot to
`inuit_action_at`, matches the whole borrowed action before reusing scratch,
then changes one switch or selects a position. At EOF it uses the shared
[frame writer](../../bindings/inauguration/guest/frame.in) to render and encode the PNG.
The [check](../../examples/settings/native/check.sh) compares the
result with all six reference frames and a sequence that returns to default.
This is synchronous, handwritten dispatch. It needs no pending ticket and
does not generate bindings or register login items.

The public Rust host accepts [declarations](../../crates/inuit/src/handlers.rs)
on the same `ScreenFrames` used for native windows and headless replay.
For a button with `@click="save:7"`, publish the next snapshot with the
current `ScreenHandle` supplied to the callback:

```rust
use inuit::{Handler, HandlerBinding, Handlers};
let program = Handlers::new(&[
    HandlerBinding { event: "save:7", export: "save", argument: None },
], vec![("save", Handler::Action(Box::new(|handle| {
    handle.set_data(br#"{"label":"Saved"}"#).unwrap();
})))])?;
let screen = screen.with_handlers(program);
```

`Handler::Text` takes one declared string, including an empty string.
`ScreenFrames::new_with_handlers(host, template, data, program)` checks the
initial resolved events while compiling the screen. Attaching a program with
`with_handlers` defers the check to layout. Each layout checks again, including
new rows and changed names. Errors identify the element path, event and name.

For a field with `@input="preview:{id}"` and `@change="save"`, declare the
whole resolved names, for example `preview:7` and `save`. As for clicks, only
the declared literal determines whether the export takes an argument. The
editor confirms the bound value once, then calls each named handler once in
input, change order. A selection or unconfirmed composition alone calls neither.
Declared edits, buttons and links use native targets instead of JSON. Unnamed
edits still go to `on_event`. Without a program every event follows the original
path. The [replay test](../../crates/inuit/tests/edit_handlers.rs) compares a
direct edit with a guest `inuit_edit` result applied as a replacement. The host
owns callbacks on both paths. Neither C interface changes.

For deferred work, call `program.defer` with a function that queues the
opaque ticket. Each action in one batch has its own single-use ticket.
For edits inside `show`, the final layout issues tickets only for a matching
control identity, field path, model binding and resolved event. Two fields can
share a path and binding without sharing callbacks. A hint inserted before the field
can move it without losing its callbacks. Before the next keystroke, the editor
follows that control or loses focus if it disappeared, even within one batch.
Changing the field's accessible name retires saved reader actions. The editor
and its deferred callbacks still follow the same template and list item.
The editor keeps focus across a resize, a data update or a temporarily empty
event name. A data update retires focus in unkeyed rows because the same
position can now hold a different item.
For a plain input outside a list with no edit events, the host uses its unique
path and binding to keep the caret on the field when an edit moves it.
In a script, `cmd+a` selects the focused input's text whether Tab or a step
that names the input gave it focus.

Two inputs with the same path and binding can keep focus through Tab and caret
movement. If a caret move or composition reveals a twin at the selected node
index, the editor adopts its single-line or multiline mode. The editable
input at that slot keeps the preview if its path and binding match and the
same input batch has no confirmed change. Cancelling removes the preview.
Confirming keeps the text and drops focus if both inputs remain. A change
of width or a data update requires a unique target again, so ambiguous
twins lose focus and any unconfirmed text.

If focus moves both twins off the selected slot, a script drops focus.
The live editor can still accept text, but its old slot leaves it without
a visible focus style or caret. For a published editor or one selected by
autofocus, Tab or a direct tap in the same frame, the host keeps confirmed
text and drops focus if the pair existed before or after the edit. A queued
activation or a later edit in an editor without visible focus can bypass
that check. The host also drops focus if correcting `inuit.focusNode` once
moves the input again.
Input that leaves text, composition and selection unchanged needs no additional
layout pass. Edits between frames issue tickets as soon as the editor confirms them.
Call `screen.dispatch(ticket)` before the next layout, including an internal
relayout. A failed layout or cached redraw also retires the previous ticket.
Use immediate dispatch in a native window.

`replace_ir` validates the new document's events before committing a change.
On success it keeps the registered handlers, retires pending tickets and
detaches the old handle and reader actions. On failure the current document,
ticket and queued input stay usable.

Inauguration checks every nonempty event against an immutable declaration
table before publishing a call. It maps the whole `toggle:launch_at_login`
to `toggle` with a declared string `launch_at_login`. It never splits IDs or
executes data. [The native adapter](../../crates/inuit-inaug/tests/handler.rs)
supplies code addresses and callbacks returning integers without unwinding.
The Rust host uses `inuit-handler-take` to consume the same checked ticket
before calling a typed closure. It never sends closure addresses to `.in`.

`inuit-handler-bind` accepts declarations in any order and preserves the
caller's offsets. The Rust host sorts its bindings and export rows once,
by name length in bytes and then by unsigned bytes. Each export row keeps
the original one-based callback index for dispatch. `inuit-handler-bind-sorted`
searches both tables by binary search. Both paths check events in screen
order and reject duplicates only on use.

Before hit testing, the binder replaces each borrowed event span
with a numeric binding and export offset. The caller can release the event
text at that point. It keeps the rows and declaration table unchanged until
dispatch. A ticket must match the program, frame generation and binding ID.
Generations stop at `isize::MAX`. Dispatch locates the literal four native
words into its binding row, so the offset follows the caller's pointer width.
A wrong ID leaves the correct ticket usable. Dispatch consumes that ticket
before `invoke-native1` or `invoke-native2`, even if the callback fails.

Hosted builds include [handler.in](../../inaug/input/handler.in) when the
compiler supports it. On unsupported targets or with the compiler off,
`Handlers::new` fails closed: no callback runs and no declared action is
silently rerouted to JSON. Legacy clients can still omit the program.
The freestanding payload omits it. Run the [public host cases](../../crates/inuit/tests/live.rs)
with `INUIT_INAUGURATION=required cargo test -p inuit --test live` and the native
adapter with `INUIT_INAUGURATION=required cargo test -p inuit-inaug --features rust-way --test handler`.

The [native Inauguration binding](../../bindings/inauguration/#declare-actions)
copies the app's declarations into `Handlers::from_owned` and attaches the
program with `ScreenFrames::with_handlers`. The [trail list](../../examples/trails/declared.in)
shares one state between a text action and a state-only action. The host
checks the declared arity, but the compiler still accepts arbitrary `Int`
values in callback positions. Only pass functions of the documented type.
Generated bindings and field arguments remain proposals.

## What Inauguration can bind

At [b77db352](https://github.com/softwarecorporation/inauguration/commit/b77db3523999a707ef60cc65be30e2a63f40c7c6),
paths here refer to Inauguration. `in inuit` runs the CLI and the plugin
renders files (`in-cli/src/main/inuit.rs:123–161`, `plugins/registry/inuit.sh:35–69`).
The opt-in Mac and Linux JIT library binds five **guest ABI** functions,
not `inuit_host_render` (`shared/inuit/README.md:9–10,34–44`,
`shared/inuit/inuit.in:10–25`, `shared/inuit/host/lib.rs:2–3`).

`.in` has packages, imports and `extern rust` and `extern c` declarations
(`docs/in-language.md:115–125,251–256`). Foreign staging combines sources in
one JIT unit. Rust, JavaScript, TypeScript and Python list scalar JIT support
(`docs/languages.md:3,10,19–20,26,60`). That does not establish arbitrary
object access, callbacks or phone support. For each supported language,
Inauguration must bind getters and calls and expose native system services
to handlers. For example, the desktop handler requests login registration
and updates the switch on success. Reject unavailable services on a phone.
I could not verify those system bindings or a working screen bridge.

## Steps and checks

1. In Inuit, expand explicit includes, then declared tags. Compare both forms
   with an inline row in both syntaxes. Reject cycles and unknown props.
2. In Inauguration, bind the hosted render call and generate model reads.
   Compare General's PNG and tree with the CLI using identical inputs.
3. In Inuit, expose headless tap handling through a separate hosted call.
   Compare its event with CLI replay. Check that a disabled row emits nothing.
4. In Inauguration, generate dispatch. Reject a misspelled handler or wrong
   argument type before drawing, as in Native's model checks
   (`docs/research/vercel-native.md:141–142,163–167`).
5. Run General with a Rust model and handler through Inauguration, then repeat
   with TypeScript. Give the app no context file, JSON codec or event parser.
   Tap `#launch-at-login` once. Assert one call with `launch_at_login`, a
   change from false to true and a frame matching `launch-at-login-on.json`
   rendered by the reference CLI. Tap again and compare with `default.json`.
   Only the reference run reads fixtures (`examples/settings/README.md:3–12`).
