# The controls of a screen, and the next control to take the focus

The smallest screen that has what the two guest queries need: a row with two
buttons, one of which cannot be used, and an input under the row. Space asked
for a fixture with two controls that can be used, one that cannot, and a row
that can move.

| File | Holds |
| --- | --- |
| `controls.v7.json` | The screen as View IR version 7, written by hand. A guest reads it. |

## What a caller should see

The screen is 320 by 200 points. At scale 1, `inuit_controls` gives three
records, in the order a person reads the screen:

| Record | ID | Role | Path | Key | Name | Flags | Rectangle |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 3 | button | `screen/row/open` | `open` | `Open file` | visible | 0, 0, 100, 32 |
| 1 | 4 | button | `screen/row/locked` | `locked` | `Locked` | disabled, visible | 100, 0, 100, 32 |
| 2 | 2 | input | `screen/search` | `search` | `Search` | visible | 0, 40, 160, 32 |

The first button has no label, so its name is the text inside it, ` Open` and
`file`, trimmed and joined with one space. Its action is `open`. The second
button is disabled, so it has no action. The input takes its placeholder as its
name. A rectangle is in device pixels, after the clips of the ancestors of the
control.

An ID is the position of the control in the list of the nodes of the screen,
and it stays the same while the screen keeps its shape. When the row is 60
points tall instead of 40, the input lies lower on the screen and still has
the ID 2.

`inuit_focus_next` gives the ID of the next control that can be used and is on
the screen, or reports that nothing was handled:

| From | Direction | Scope | Gives |
| --- | --- | --- | --- |
| no control | forward | the screen | 3 |
| 3 | forward | the screen | 2, because 4 cannot be used |
| 2 | forward | the screen | nothing handled |
| no control | backward | the screen | 2 |
| 2 | backward | the screen | 3 |
| 3 | backward | the screen | nothing handled |
| 3 | forward | the row, 1 | nothing handled |

The last line stays inside the row: the input lies outside it, and the walk
does not wrap around.

## Draw it

```sh
cargo run -p inuit -- render examples/controls/controls.v7.json \
  --width 320 --height 200 --scale 1 --font examples/fonts/Geist-Regular.ttf \
  --snap controls.png
```

With Geist of regular weight the scene has 24 drawing records and no
warnings.

The tests `crates/inuit-abi/tests/controls.rs` call both queries through the
C interface with this screen, at scale 2. They check that each record holds
the path, the key, the name and the action written above, that the input keeps
its ID when the row moves, that the focus skips the button that cannot be used,
stays inside its scope and does not wrap around, that a control cut off by its
ancestors or by the edge of the screen is not visible and is skipped, and
that a short working memory and wrong arguments are reported.
