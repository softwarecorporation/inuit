# Native screen sources

`inuit ir`, `inuit render` and `inuit window` select a reader by file extension.
`.html`, `.jsx`, `.tsx` and `.svelte` always produce Inuit View IR, with or
without `--for-inuit`. The host reads the source; the renderer receives the
same IR, context and input as for `.inui`. There is no DOM, browser, JavaScript
engine or network loader. The existing `.crepus` and `.inui` paths are unchanged.

Use the same typography classes in all four sources. JSX and TSX `style`
objects also take `fontWeight`, `fontWidth`, `fontSlant`, `fontOpticalSizing`,
`letterSpacing` and `fontStyle` (`normal` or `italic`). These names select
Inuit's native font settings, including signed slant and tracking.

```sh
inuit render examples/frontends/card.tsx --context examples/react/card.json --snap card.png
inuit ir examples/frontends/card.html
inuit window examples/frontends/search.svelte --context examples/field/context.json
```

The four card sources use the same native layout and
text. Run `sh crates/inuit-crepus/tests/cli-frontends.sh /path/to/inuit` to
compare the element trees and PNGs from both source and saved IR, and to type
into the Svelte search field and activate the resulting button.

## HTML and Svelte markup

`inuit_crepus::lower_html` accepts fragments with multiple roots or an explicit
`<html>` and `<body>`. The optional doctype is `<!doctype html>` or
`<!DOCTYPE html>`. An optional `lang` on `html`, a plain `title` and a UTF-8
`meta charset` in `head` are metadata, not screen nodes. A body with `class`
or `id` becomes a container. Otherwise only its children render. Braces in HTML
text are literal.

Use lowercase tags with matching end tags, self-closing tags or void elements
such as `input`, `img`, `br` and `hr`. Use quoted `id` and `class` (Crepus
utility classes). HTML treats `disabled` and `required` as true whenever
present, even in `disabled="false"`. Omit the attribute for false.
Text supports comments and `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&apos;`.
This is not HTML error recovery or CSS layout. Scripts, stylesheets, inline
styles, executable event attributes and unknown attributes are refused.

`inuit_crepus::lower_svelte` reads the same fragment syntax plus:

- `{user.name}` reads the current context. `{#if path}…{:else}…{/if}` selects
  native children, not inline runs within a paragraph. The else arm is optional.
- `bind:value={query}` on an input or textarea writes back through Inuit's
  field handling. `on:click={submit}` on a button emits the action `submit`.
  Neither evaluates a function. See `examples/frontends/search.svelte`.
- An optional leading `<script>` accepts only `export let name;` declarations.
  `<script lang="ts">` also allows type annotations. Declarations document
  context fields; they do not initialize, validate or restrict the context.

Bindings and branches stay in IR, so a new frame can read changed data without
parsing the source again. There are no computed expressions, arbitrary dynamic
attributes, reactive statements, component imports, `each` blocks or raw HTML.

## Shared native elements

`main`, `article`, `aside`, `nav`, `header`, `footer` and `form` retain their
tag in View IR and lay out like `div`. `hr` draws a divider. `br` inserts a
newline. `img src` and `image href` select a local asset or `path:v1:` mask;
`alt` names the image. The renderer never fetches a URL.

An `a` can stand alone or appear inside text. On a host, tapping it or
activating it with a screen reader sends its `href` to the program. A named
click handler takes precedence. `aria-label` changes the spoken name without
changing the drawn text. The guest can query the link with
[`inuit_action_at`](abi.md#tap-actions) and dispatch the returned action itself.

`label for` (`htmlFor` in JSX) refers to the field's `id`. Inputs accept
`text`, `search`, `email`, `password`, `tel`, `url` and `number`. `name`,
`value`, `placeholder`, `min`, `max`, `step`, `required`, `disabled` and
`aria-invalid` describe the field. The program validates and submits it.
Neither `name` nor `value` creates a writable binding. Use `bind:value` in
Svelte or `bind` in Crepus. Give a textarea either literal text or a value.

The [reader tests](../../crates/inuit-crepus/tests/web_hosts.rs) compare all
four inputs to Crepus and check that the readers reject form actions,
link targets and unsupported input types. The [host tests](../../crates/inuit/tests/web_attributes.rs)
check field metadata, tap targets and screen-reader activation.

## JSX and TSX snapshots

`lower_tsx` and `ReactScreen::parse_tsx` use the JSX component reader. A named
`export default function` receives JSON props. Components can compose children,
spread objects, use fragments, render boolean `&&` children and map arrays
with explicit keys. As in JSX, use `className`, supported style objects and
named `onClick` actions on buttons and links. A link's named action takes
precedence over `href`, including inside a mapped row. Call `render` again when the
program changes props. The resulting IR is a snapshot, not a React runtime.

Children and `value`, `min`, `max` and `step` accept JSON number literals
and numeric props. Floating-point values use JavaScript display text: `3.0`
becomes `3`, `-0.0` becomes `0` and `1e-6` becomes `0.000001`. Nonzero
magnitudes below `1e-6` or at least `1e21` use exponent notation. Integer
JSON values and strings keep their exact digits. See the
[JSX and TSX controls](../../crates/inuit-crepus/tests/web_hosts.rs).

The reader converts numeric keys to decimal IDs before checking sibling
uniqueness. It preserves integer JSON values exactly. Floating-point values
must be whole numbers between −9,007,199,254,740,991 and 9,007,199,254,740,991
inclusive. Both signs of zero give `0`. String keys keep their spelling.

TSX adds annotations on an identifier or destructured props and on the return
type, plus `interface` and `type` declarations. Types are names, dotted names,
object shapes with comma or semicolon separators and optional fields, and `[]`
arrays. They are parsed and erased, not type checked. No imports, generics,
unions, hooks, assignments or arbitrary calls run. The readers bound nesting
at 48 levels. `crates/inuit-crepus/tests/frontends.rs` compares the lowered IR
and covers rejected syntax and changed props.
