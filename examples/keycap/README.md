
## Files

| File | Holds |
| --- | --- |
| `keycap.inui` | `ui/shared/keycap.crepus` from Space at `6e5ef065`, unchanged |
| `keycap.v7.json` | The View IR that `crepus` 0.16.5 writes for it, the build Space's CI pins. It was taken from Space at `8f38488e`. Its SHA-256 is `ebb167ffe9f9009568cc6aa915c2078edd8376ffa7a21479f3a1098d3c661c8a`. |

The screen is 64 by 24 points. With `selected` true it is filled with `#e4e4e7`
and its title is `#18181b`; with `selected` false it is `#414147` and `#ededf0`.
The corners have a radius of 4 and the title is centred.

```sh
cargo run -p inuit -- render examples/keycap/keycap.v7.json \
  --context examples/keycap/selected.json --width 64 --height 24 --scale 1 \
  --snap keycap.png
```
