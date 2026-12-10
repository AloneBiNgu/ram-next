use ram_core::{AppError, AppResult};
use tauri::WebviewWindow;

/// Destroys the window (not hide) so the webview's memory is freed; the tray keeps the app alive.
#[tauri::command]
pub async fn to_tray(window: WebviewWindow) -> AppResult<()> {
    window.destroy().map_err(|e| AppError::new("window", e.to_string()))
}
