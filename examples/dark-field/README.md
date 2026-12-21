# A field with no fill on a dark surface

An input whose text is `#f4f4f5` on a surface of `#1e1e2e`, with its
placeholder and then with a query. The input names a transparent background,
so nothing is filled over the surface inside it, and both can be read.

| File | Holds |
| --- | --- |
| `Search.inui` | The screen, in the Crepus format. It is here for people to read. |
| `Search.v7.json` | The View IR that Inuit's own lowering writes for the screen. This is what a guest reads. |
| `placeholder.json` | The bindings with an empty `query`, so the input shows its placeholder. |
| `query.json` | The bindings with `files` as the `query`. |
| `placeholder.png`, `query.png` | The screen drawn with each context. |

The View IR was written on 2026-12-22 with
`inuit ir examples/dark-field/Search.inui --for-inuit`. To write it again
after the screen changes, run that command from the root of the repository.

## Why the input names a background

View IR says nothing about the background of an input whose template names
none, and Inuit fills such an input with `#f4f4f5`, the default fill of an
input. A template that wants no fill gives the input `bg-transparent`.
Crepuscularity's lowering and Inuit's own both write it as
`"backgroundColor":"#00000000"` in View IR. The fill it names has no alpha,
so the pixels under it stay as they are.

Without that class this input would be filled with `#f4f4f5`, which is also
the colour of its text: the placeholder and the query would be invisible.

## What a caller should see

The screen is 300 by 80 points. With a font of regular weight, at scale 2, the
input is 268 points wide and 38 points tall, 16 points from the top left
corner. These pixels are in blue, green, red and the unused byte:

| With | At | Is | Because |
| --- | --- | --- | --- |
| both | 4, 4 | `2e 1e 1e ff` | The surface is `#1e1e2e`. |
| both | 540, 70 | `2e 1e 1e ff` | The input is there and has no fill, so the surface shows through it. |
| `query.json` | the stems of `files` | `f5 f4 f4 ff` | The text of the input is `#f4f4f5`. |
| `placeholder.json` | the stems of `Search` | `5f 53 53 ff` at the lightest | A placeholder is drawn fainter than text. |

With `query.json` the scene has 8 drawing records: the screen, the box, the
input and five glyphs. With `placeholder.json` it has 9, one more for the
sixth glyph.

## Draw it

```sh
cargo run -p inuit -- render examples/dark-field/Search.v7.json \
  --context examples/dark-field/query.json --width 300 --height 80 --scale 2 \
  --font examples/fonts/Geist-Regular.ttf --snap query.png
```

Use `placeholder.json` to draw the placeholder.

The test `crates/inuit-abi/tests/field.rs` draws the View IR through
`inuit_render` with each context. It checks that a pixel of the input where no
glyph is has the colour of the surface, and that the pixels of the text differ
from the surface around them.

![The placeholder, drawn fainter, on the dark surface](placeholder.png)

![The query `files` on the dark surface](query.png)
