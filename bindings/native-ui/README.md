# Native UI views in Inuit

`native_ui.py` converts one XML-compatible `.native` view to the
[Svelte subset Inuit reads](../../docs/design/frontends.md). It uses only
Python 3's standard library. Inuit draws the result without a browser,
Svelte runtime, Native SDK installation or network access.

From the Inuit root, point `NATIVE_SOURCE` at a local checkout of
[vercel-labs/native at 4d47c2c](https://github.com/vercel-labs/native/tree/4d47c2cfcd256e7835a31342058cb321d5c75217/examples/window-policy).
The optional upstream test reads that example directly, without editing it.

```sh
cargo build --locked -j 6 -p inuit --bin inuit
export NATIVE_SOURCE=../native
python3 -B bindings/native-ui/test_native_ui.py -v
python3 bindings/native-ui/native_ui.py "$NATIVE_SOURCE/examples/window-policy/src/app.native" > view.svelte
echo '{"count":17,"closes":3,"lastClose":"Panel close received."}' > model.json
echo '[{"key":"press-3"}]' > tap.json
target/debug/inuit render view.svelte --context model.json --script tap.json \
  --width 720 --height 540 --font examples/fonts/Geist-Regular.ttf --snap view.png --tree tree.json
```

The third button, “Add one”, emits `bump`. Button keys start at `press-1`
in document order. The host supplies JSON display values (decode byte strings
first), handles messages and renders again with the next model. The adapter
does not run `core.ts`, effects, window management or the Native compiler.
Unset `NATIVE_SOURCE` to run only the self-contained tests. Set `INUIT` to
use a different Inuit binary.

## Supported markup

- `column`, `row`, `panel`: nonnegative integer `gap` and `padding` in pixels,
  and `grow="1"` for flex growth.
- `text`: `size="heading"` and `foreground="text_muted"`.
- `button`: a required bare `on-press` message name and optional `primary`
  or `secondary` variant. Both text and button labels accept literal text
  with XML escapes and `{field}` or `{nested.field}` bindings. Leading and
  trailing label whitespace is trimmed.

Styles approximate Native's theme. Size the viewport for the content and
check the tree for layout warnings. Unsupported tags and attributes fail
conversion, including templates, loops, inputs, disabled states and scroll
containers. Message payloads and computed expressions are unsupported.
