//! Tauri commands, one module per feature (`cmd/<feature>.rs` holds its `pub` commands).

mod settings;
mod shell;

/// The one command list. Each slice adds its `mod <feature>;` above and appends its own commands here.
pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![settings::get_settings, settings::set_settings, shell::to_tray]
}
