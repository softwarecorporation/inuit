use inuit::{Host, ScreenFrames};
use inuit_window::{Options, show};

/// # Safety
/// Call on the main thread with a readable UTF-8 path and a nonthrowing
/// native callback valid until the window closes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_window_run(
    path: *const u8, length: usize, width: usize, height: usize,
    mut state: i64, update: extern "C" fn(i64, i64) -> i64,
) -> i64 {
    let result = std::panic::catch_unwind(move || -> Result<(), String> {
        let path = unsafe { std::slice::from_raw_parts(path, length) };
        let path = std::str::from_utf8(path).map_err(|e| e.to_string())?;
        let view = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let font = include_bytes!("../../../fonts/Geist-Regular.ttf");
        let host = Host::new(font.to_vec(), 0)?;
        let data = |value: i64| format!(r#"{{"state":{value}}}"#);
        let screen = ScreenFrames::new(host, &view, data(state).as_bytes())?;
        let handle = screen.handle();
        let screen = screen.on_event(move |line| {
            let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else { return };
            let Some(action) = event["event"].as_str().and_then(|s| s.parse().ok()) else { return };
            state = update(state, action);
            if let Err(error) = handle.set_data(data(state).as_bytes()) {
                eprintln!("{error}");
            }
        });
        let options = Options { size: (width as f32, height as f32), title: path.into() };
        show(options, Box::new(screen))
    });
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => { eprintln!("{error}"); 1 }
        Err(_) => 2,
    }
}
