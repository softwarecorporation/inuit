# Rover's companion screen

The one screen of Rover's iPhone companion, as Inuit draws it.

## Files

| File | Holds | Where it comes from |
| --- | --- | --- |
| `CompanionScreen.inui` | The screen, in the Crepus format | A byte-for-byte copy of `apps/companion-shared/CompanionScreen.crepus` in Rover, unchanged. Inuit lowers it itself with `inuit-crepus`, through Crepuscularity's parser at `crepuscularity-core` 0.6.1 and `crepuscularity-native` 0.7.0. |
| `rover-screen.jsonl` | What Rover sends: one JSON object a line | A copy of `apps/companion-shared/rover-screen.jsonl` in Rover. |
| `tap-items-1.json` | One tap on the second row | Written for Inuit. It holds the same three facts as the tap in Rover's Rune fixture: one tap, the second row, nothing else. Inuit names that row `items[1]`, because the template gives it no key and it is the second item of `items`. |
| `context.json` | The bindings of the screen with nothing connected: a title, a subtitle, a status line, five rows and one log entry | Written for Inuit. The window and the test that compares Metal with the processor draw the screen with it. |

The two files from Rover were copied on 2026-12-21. The files that Rune produced
for the same screen stay in Rover.

## What `inuit-companion` does

It does what the iOS companion does. It reads the blocks, draws the screen,
and prints the JSON line a tap sends. After a tap the screen shows the line
under "Sent to Rover".

```sh
cargo run -p inuit-companion -- --snap companion.png --tree companion.json \
  --script examples/companion/tap-items-1.json \
  --after companion-after.png --after-tree companion-after.json
```

## What any renderer can check

- The screen has a title, a subtitle, a status line, five rows and a log entry.
- Each row is 350 points wide and starts 20 points from the left edge.
- A tap on the second row sends one line with the keys `action`, `id` and
  `type`, in that order. Every field matches the README of the iOS companion
  except `id`, which is new for each message.
- The element tree has no warnings.
