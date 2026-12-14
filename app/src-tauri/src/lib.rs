//! Tauri shell for the NIIMBOT label editor.

/// Print a label document.
///
/// No printer transport exists in this workspace yet, so the command validates
/// the document and reports that nothing is connected. The frontend keeps its
/// Print button disabled until a transport is implemented.
#[tauri::command]
fn print_label(json: String) -> String {
    if serde_json::from_str::<serde_json::Value>(&json).is_err() {
        return "invalid label JSON".to_string();
    }
    "not connected".to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![print_label])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
