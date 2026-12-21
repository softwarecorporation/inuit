# Trail guide

`bar.inui` shows walking trails grouped by region. The search field and footer
stay put as you tab through the eleven routes in `results.json`. Each button
reports an event; the fixtures supply the data rather than a search service.

Use `empty.json` for the initial field or `actions.json` for three matches and
a menu. `approval.json` asks whether to replace a map, `running.json` shows
progress, and `answer.json` pairs a route description with a list of stops.

```sh
cargo run -p inuit -- render examples/bar/bar.inui --context examples/bar/results.json \
  --font "examples/fonts/Geist[wght].ttf" --width 620 --height 520 --snap bar.png
```
