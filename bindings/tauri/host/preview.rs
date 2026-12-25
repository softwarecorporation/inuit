pub struct PreviewFont(pub Vec<u8>);

#[tauri::command]
pub async fn inuit_preview(
    font: tauri::State<'_, PreviewFont>,
    label: String,
) -> Result<tauri::ipc::Response, String> {
    if label.chars().nth(32).is_some() {
        return Err("label exceeds 32 characters".into());
    }
    inuit_tauri::snapshot(
        include_str!("label.inui"),
        &serde_json::json!({"label": label}),
        &font.0,
        320.0,
        80.0,
        1.0,
    )
    .map(tauri::ipc::Response::new)
}
