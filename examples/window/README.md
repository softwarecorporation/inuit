# Native window from Inauguration

On x86-64 GNU/Linux, follow the [compiler setup](../../bindings/inauguration/#check-the-native-apps):
put the engine compiler (`f65ca486`) first on `PATH` and set `IN_BIN` to the
application compiler (`1a7ec686`). From the Inuit root, run:

```sh
CARGO_BUILD_JOBS=6 INUIT_INAUGURATION=required "$IN_BIN" build --path examples/window/main.in --out ./window-demo
./window-demo
```

For the Rust engine fallback, replace `required` with `off`.
Click **Add seven** twice. The count changes from 10 to 17 to 24.
`counter.in` handles `add-seven` and binds the result as `state`. `snapshot.in`
uses the same view to write `counter.png` without opening a display. Both use
the [shared package](../../bindings/inauguration/).
