#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![greet, set_click_through, set_always_on_top])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {name}!")
}

/// Let mouse events pass through the window (click-through mode).
#[tauri::command]
fn set_click_through(window: tauri::Window, enable: bool) -> Result<(), String> {
    window.set_ignore_cursor_events(enable).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_always_on_top(window: tauri::Window, enable: bool) -> Result<(), String> {
    window.set_always_on_top(enable).map_err(|e| e.to_string())
}
