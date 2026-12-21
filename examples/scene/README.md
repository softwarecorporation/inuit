# A scene a device can read

The smallest screen that has one of each thing Inuit draws: a rounded box
with a border that cuts off a wider child, a line of text, and a picture with
rounded corners.

| File | Holds |
| --- | --- |
| `scene.inui` | The screen, in the Crepus format. It is here for people to read. |
| `scene.v7.json` | The View IR that Inuit's own lowering writes for the screen. This is what a guest reads. |
| `context.json` | The bindings of the screen: the picture, as four pixels of red, green, blue and alpha. |

The View IR was written on 2026-12-21 with
`inuit ir scene.inui --for-inuit`. To write it again after the screen changes,
run that command from the root of the repository.

## What a caller should see

The screen is 160 by 140 points. With a font of regular weight, at scale 1:

- 9 drawing records: one for the screen, one for the box with its border, one
  for the child of the box, five for the glyphs of "Hello", and one for the
  picture.
- Four pages of glyph masks, one for each kind of glyph in "Hello": the two
  `l` share a page. One page for the picture.
- 34,152 bytes of working memory, from the start of the memory to its farthest
  byte, with Arial as the font. Another font gives another number: Geist
  Regular needs 34,472. The number is what `inuit_export_scene` writes to
  `used`.

These pixels are in blue, green, red and the unused byte:

| At | Is | Because |
| --- | --- | --- |
| 4, 4 | `f5 f4 f4 ff` | The background is `#f4f4f5`. |
| 17, 17 | `f5 f4 f4 ff` | The corner of the box is outside its rounding. |
| 40, 17 | `33 33 cc ff` | The border of the box is `#cc3333`. |
| 16, 32 | `33 33 cc ff` | The border of the box. |
| 40, 32 | `00 cc ff ff` | The child of the box is `#ffcc00`. |
| 63, 32 | `00 cc ff ff` | The last pixel the box leaves of its child. |
| 64, 32 | `f5 f4 f4 ff` | The child is cut off at the edge of the box. |
| 24, 94 | `00 00 ff ff` | The top left pixel of the picture is red. |
| 16, 86 | `f5 f4 f4 ff` | The circle of the picture leaves its corner out. |

The test `crates/inuit-abi/tests/scene.rs` draws the screen through
`inuit_render`, checks these pixels, exports the scene with
`inuit_export_scene`, and paints the exported records with `inuit_paint` into
the same pixels.
