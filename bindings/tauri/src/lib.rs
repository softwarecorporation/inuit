//! In-process PNG snapshots for a Tauri 2 command.

/// Render a trusted host template in points at `scale` pixels per point.
/// Keep template selection and any resource paths on the Rust side of IPC.
pub fn snapshot(
    template: &str,
    context: &serde_json::Value,
    font: &[u8],
    width: f32,
    height: f32,
    scale: f32,
) -> Result<Vec<u8>, String> {
    if !inuit::valid_size(width, height, scale) {
        return Err("invalid viewport".into());
    }
    let ir = inuit_crepus::lower_for_inuit(template).map_err(|error| error.to_string())?;
    let data = serde_json::to_vec(context).map_err(|error| error.to_string())?;
    let mut host = inuit::BorrowedHost::from_font(font, 0)?;
    let frame = host
        .frame(ir.as_bytes(), &data, width, height, scale)
        .map_err(|error| error.to_string())?;
    Ok(inuit::png_bytes(
        frame.layout.width as u32,
        frame.layout.height as u32,
        &inuit::software(&frame),
    ))
}

#[test]
fn renders_host_templates_with_data_at_device_size() {
    use serde_json::json;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let title = "div bg-[#162f40]\n  span text-white\n    \"{title}\"\n";
    let tile = "div w-full h-full bg-[#fe7041]\n";
    let data = json!({"title": "Forecast"});
    let text = snapshot(title, &data, font, 180., 50., 1.).unwrap();
    let block = snapshot(tile, &data, font, 48., 24., 2.).unwrap();
    for (png, width, height) in [(&text, 180u32, 50u32), (&block, 96, 48)] {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(png[16..20], width.to_be_bytes());
        assert_eq!(png[20..24], height.to_be_bytes());
    }
    let empty = json!({"title": ""});
    assert_ne!(text, snapshot(title, &empty, font, 180., 50., 1.).unwrap());
    assert_ne!(text, snapshot(tile, &data, font, 180., 50., 1.).unwrap());
}

#[test]
fn rejects_invalid_viewports_before_rendering() {
    for (w, h, scale) in [(0., 40., 1.), (40., 20., f32::NAN), (4097., 4096., 2.)] {
        let result = snapshot("", &serde_json::json!({}), &[], w, h, scale);
        assert_eq!(result.unwrap_err(), "invalid viewport");
    }
}
