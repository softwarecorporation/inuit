# Clay studio

On x86-64 GNU/Linux, follow the [compiler setup](../../bindings/inauguration/#check-the-native-apps):
put the engine compiler (`f65ca486`) first on `PATH` and set `IN_BIN` to the
application compiler (`1a7ec686`). From the Inuit root, run:

```sh
CARGO_BUILD_JOBS=6 INUIT_INAUGURATION=required "$IN_BIN" build --path examples/studio/main.in --out ./studio-demo
./studio-demo
```

For the Rust engine fallback, replace `required` with `off`.
Click **Reserve a place** and then **Cancel booking**. `studio.inui` names the
event `réservation`. `booking.in` updates the local reservation and supplies the
two labels. No reservation leaves the process.

To render both states without a display, build `examples/studio/snapshot.in`
instead and run it from the root. It writes `open.png` and `booked.png`.
