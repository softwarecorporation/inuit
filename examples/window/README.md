# Native window from Inauguration

On x86-64 GNU/Linux with Rust and Inauguration `1a7ec686` on PATH, run from the repository root:

```sh
CARGO_BUILD_JOBS=6 INUIT_INAUGURATION=off in build --path examples/window/main.in --out ./window-demo
./window-demo
```

Click **Add seven** twice. The count changes from 10 to 17 to 24.
`main.in` supplies the initial state and a nonthrowing `(state, action) -> Int`
callback. The bridge accepts a native path literal and numeric action names,
reads `counter.inui` at startup and binds the callback result as `state`.
`ScreenFrames::on_event` and `ScreenHandle::set_data` update the same window.
The flag keeps the engine in Rust while the app runs as compiled Inauguration.
