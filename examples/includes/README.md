# Component includes

These synthetic templates show how Inuit resolves component files and passes
values into them. Run the garden example from the repository root:

```sh
cargo run -p inuit-crepus --example lower -- examples/includes/sections/garden.crepus > screen.json
cargo run -p inuit -- render screen.json --context examples/includes/context.json --snap garden.png
```

The sign reads “Seedlings” because `sections/garden.crepus` passes that title
to `../components/plot-sign.crepus`. The tray, crop and day come from `context.json`.

In `components/rows.crepus`, each loop iteration passes `row.key` to
`tray-label.crepus`. With `rows.json`, the labels read A1, B2 and C3.
`components/tags.crepus` uses the same component as a tag with a literal key.

Other fixtures exercise nested relative includes (`components/outer.crepus`),
loop scope and event bindings (`components/items.crepus`), and conditions
(`components/flags.crepus`). Inuit rejects a literal condition in
`components/flags-literal.crepus` and cyclic includes in `circle-*.crepus`.
