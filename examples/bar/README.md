# Rover's command bar

`bar.inui` is the command bar of Rover, drawn by Inuit. It has a search field,
rows under headings with keycaps, an approval, actions and a footer with hints.
The six fixtures next to it are its screens: `empty.json`, `results.json`,
`running.json`, `approval.json`, `answer.json` and `actions.json`. Its pictures
are under `images/`.

```sh
cargo run -p inuit -- render examples/bar/bar.inui --context examples/bar/results.json \
  --font "examples/fonts/Geist[wght].ttf" --width 620 --height 520 --snap bar.png
```
