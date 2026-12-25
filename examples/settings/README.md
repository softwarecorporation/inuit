# Desktop shelf settings

`general.inui` shows three on/off controls and a choice of shelf alignment.
Each row is a single tap target except for the alignment buttons, which
report separate events. Compare `default.json` with the other five fixtures
to see each setting change in isolation.

```sh
cargo run -p inuit -- render examples/settings/general.inui --context examples/settings/default.json \
  --font "examples/fonts/Geist[wght].ttf" --width 460 --height 420 --snap general.png
```

## Run General from Inauguration

[The program](native/main.in) binds its settings to the flags and choices in
`general.inui` and handles named actions. The [guest library](../../bindings/inauguration/guest/guest.in)
packs the bindings into a 512-byte JSON buffer, resolves taps against the
current model and writes the final PNG. The [package](native/inauguration.package)
imports `inuit-abi` and enables `guest-string` in `inuit-inaug` to borrow
UTF-8 bytes from native strings. The [JSON writer](../../bindings/inauguration/guest/json.in)
escapes quotes, backslashes and control bytes. The 512-byte limit includes
escapes and punctuation. Overflow returns 16 before layout or PNG output.
It never reads the fixtures or runs the CLI. Changes affect only the demo
model, not your desktop settings.

On Apple Silicon and x86-64 GNU/Linux use the [snapshot compiler setup](../companion/README.md#encode-a-snapshot-directly-in-inauguration).
From the root:

```sh
cargo build --locked -p inuit --bin inuit
sh examples/settings/native/check.sh
```

The check first round-trips a Unicode choice in a guarded 512-byte model
and checks that one byte less room fails without overwriting either guard.
It then passes View IR on descriptor 3 and the variable Geist font on 5.
Standard input carries pairs of little-endian `f32` coordinates in the
460 × 420 image. EOF draws the frame. A miss leaves the model unchanged;
a partial pair or unknown action fails before writing any PNG. Only the
reference CLI reads the six JSON fixtures.

General packs the view and font at the start of a 1,216 KiB block and the
460 × 420 frame at the end. The space between them is available for hit
testing, drawing and then PNG encoding. If the frame leaves
no aligned workspace, General allocates the frame separately. If an operation
runs out of workspace, General lends it 1 MiB and retries that operation
without replaying earlier taps. The check pads the font to leave eight bytes
of workspace and then crosses the separate-frame boundary by one byte.
