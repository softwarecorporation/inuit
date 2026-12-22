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

`window` requires macOS. The four card sources use the same native layout and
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

Use lowercase tags with matching end tags, self-closing tags or a void `input`.
`main`, `article`, `aside`, `nav`, `header` and `footer` become `div`. Native
containers, `button`, `input`, `textarea` and text tags such as `p`, `h1`,
`span` and `strong` use Inuit's semantics, not browser defaults. Use quoted
`id`, `class` (Crepus utility classes) and field `placeholder` attributes.
Text supports comments and `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&apos;`.
This is not HTML error recovery or CSS layout. Scripts, stylesheets, inline
styles, executable event attributes, URLs and unknown attributes are refused.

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

## JSX and TSX snapshots

`lower_tsx` and `ReactScreen::parse_tsx` use the JSX component reader. A named
`export default function` receives JSON props. Components can compose children,
spread objects, use fragments, render boolean `&&` children and map arrays
with explicit keys. As in JSX, use `className`, supported style objects and
named `onClick` actions. Call `render` again on the parsed component when the
program changes props. The resulting IR is a snapshot, not a React runtime.

TSX adds annotations on an identifier or destructured props and on the return
type, plus `interface` and `type` declarations. Types are names, dotted names,
object shapes with comma or semicolon separators and optional fields, and `[]`
arrays. They are parsed and erased, not type checked. No imports, generics,
unions, hooks, assignments or arbitrary calls run. The readers bound nesting
at 48 levels. `crates/inuit-crepus/tests/frontends.rs` compares the lowered IR
and covers rejected syntax and changed props.
