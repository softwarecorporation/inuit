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

The gap is resolution. In these two parser paths, `SwitchRow` is an element
tag, not a lookup of a definition (`parser/jsx/tags.rs:122–147`,
`parser/indent/element.rs:24`, `parser/indent/control_flow.rs:83–98`).
Inuit even rejects explicit includes (`crates/inuit-crepus/src/inuit.rs:93`).
Resolve declared names and includes to the same component body before lowering.
Bind its attributes locally and forward its click to the caller's handler.
This comparison covers those parser paths only. It establishes neither full
web parity nor what other Crepus front ends can resolve.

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

Crepus stores handler text and Inuit copies it to `onClick` (core `ast.rs:36–42`,
`crates/inuit-crepus/src/inuit.rs:270–272`). The CLI prints a JSON line with
the event, key and path (`crates/inuit/src/main.rs:312`, `crates/inuit/src/lib.rs:361`).
The hosted render call has no input dispatch (`crates/inuit-host/include/inuit_host.h:26–58`).

For unchanged General, generate an exact mapping from `toggle:launch_at_login`
to `toggle('launch_at_login')` from the program's declared binding. For new
screens, check the call in `@click` against the exported signature. Allow
literals and field paths as arguments. Capture each row's values when drawing
and use an opaque event ID to find the call for that frame. This avoids
splitting IDs on `:` or executing data as code. Both whole-field events and
interpolated IDs exist (`examples/bar/bar.inui:43`,
`examples/companion/CompanionScreen.inui:18–20`).

After input returns, the bridge dispatches once, then reads the changed model
and draws again. Reject stale IDs. Keep the raw CLI and `on_event` callback
for callers that want strings (`README.md:288–290`).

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
