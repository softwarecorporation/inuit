# A field that takes typing

The command bar of Rover in its simplest form: a field to search with, and the
rows a search finds. Inuit draws it, and a script types into the field.

## Files

| File | Holds |
| --- | --- |
| `Search.inui` | The screen, in the Crepus format. The field is bound to `query`, and it is named `search` so that a script can find it by that key. |
| `context.json` | What the screen is bound to: an empty `query`, which makes the field show its placeholder, and three `results`. |
| `type-files.json` | A script for `inuit render --script` that types into the field, selects a character, removes it, pastes one, selects everything and types over it. |

## Draw it

```sh
cargo run -p inuit -- render examples/field/Search.inui \
  --context examples/field/context.json --snap search.png --tree search.json
cargo run -p inuit -- render examples/field/Search.inui \
  --context examples/field/context.json --script examples/field/type-files.json \
  --after search-after.png --after-tree search-after.json
```

The first command draws the bar with its placeholder. The second replays the
script: each change of the field's text prints one line, and the screen drawn
afterwards shows the text `find` with its caret. The element tree of that screen
says where the caret and the selection are.

The same screen in a window on macOS takes typing:

```sh
cargo run -p inuit -- window examples/field/Search.inui --context examples/field/context.json
```

A click on the field gives it the focus. What is typed shows in it, with a
caret. Backspace, delete, the arrows, Command with the arrows, Command-A and
Command-V work, and an input method that composes text from several strokes
shows what it is composing underlined until it is confirmed.

## The line a change prints

```json
{"change":"find","id":"A47C886A-B12A-4463-8ABB-B4456BE8CD80","key":"search","path":"screen/#0/search","type":"change"}
```

It has the shape of the line a tap prints: `type` names what happened, a field
of the same name holds what it carries, and `key` and `path` name the node. It
also has what the README of Rover's iOS companion asks of a message: one JSON
object on one line, with its keys sorted and a new `id` for each message.
