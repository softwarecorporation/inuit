# The General section of the Settings of Rover

`general.inui` is the screen of the General section of Rover's Settings, as
Rover designs it for Inuit. It has switches made of a button with two boxes, a
choice of buttons, and a rule between rows. The six fixtures next to it are its
states. The colours of the dark theme of `default.json` are written into the
classes, because a colour that a class takes from the context is lost when
Inuit asks what the class means.

```sh
cargo run -p inuit -- render examples/settings/general.inui --context examples/settings/default.json \
  --font "examples/fonts/Geist[wght].ttf" --width 460 --height 420 --snap general.png
```
