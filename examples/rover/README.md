# Rover's templates with components

Templates of Rover that name a component in another file, so that Inuit can
lower them the way Rover writes them: an `include` names a component in a file
beside the template, and a tag that is not one of the tags of the format names
one in a file of the same name beside the template.

## Files

| File | Holds | Where it comes from |
| --- | --- | --- |
| `sections/about.crepus` | The about section, which includes `../components/section-header.crepus title="About"` | A byte-for-byte copy of `assets/sections/about.crepus` in Rover, unchanged. The path of its include still fits: the folder here has the same shape as `assets/` there. |
| `components/section-header.crepus` | The header a section shares, whose text binds `title` | A byte-for-byte copy of `assets/components/section-header.crepus` in Rover, unchanged. |
| `components/kbd-badge.crepus` | A keycap badge, whose text binds `key` | A byte-for-byte copy of `assets/components/kbd-badge.crepus` in Rover, unchanged. |
| `context.json` | The bindings of the about screen: its version, its tagline and what it was built with | Written for Inuit. Rover fills these from its own code. |
| `components/rows.crepus` | One badge a row, with `key={row.key}` passed from the loop | Written for Inuit. It shows a binding read from the row the include stands in. |
| `rows.json` | Three rows, each with the key its badge shows | Written for Inuit. |
| `components/tags.crepus` | One badge written as a tag of its own: `kbd-badge key="⌘K"` | Written for Inuit. |
| `components/outer.crepus` | An include inside an include, with a label passed through | Written for Inuit. The badge.crepus it reaches lives in `inner/` alone, so the test proves an include is found beside its own file. |
| `inner/pane.crepus` | A component that passes its own prop on | Written for Inuit. |
| `inner/badge.crepus` | The badge pane includes, beside pane | Written for Inuit. |
| `components/flag.crepus` | A component whose binding fills the condition of an `if` | Written for Inuit. |
| `components/flags.crepus` | A binding that fills that condition | Written for Inuit. |
| `components/flags-literal.crepus` | A literal where the condition of an `if` needs a binding | Written for Inuit. Inuit refuses it by name. |
| `circle-a.crepus`, `circle-b.crepus` | Two files that include each other | Written for Inuit. Inuit refuses the circle by name, with the path of the circle. |
| `circle-self.crepus` | A file that includes itself | Written for Inuit. |

The three files from Rover were copied on 2026-12-21 from Rover at commit
eb51ee2.

## What any renderer can check

```sh
cargo run -p inuit-crepus --example lower -- examples/rover/sections/about.crepus > screen.json
cargo run -p inuit -- render screen.json --context examples/rover/context.json --snap about.png
```

- The about screen lowers with its include, and the header reads "About",
  which the include gave to `section-header.crepus`.
- Each badge of `rows.crepus` shows the key of its own row.
- A template that includes itself in a circle is refused by name, with the
  path of the circle.
